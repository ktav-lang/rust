//! Удаление существующего листа/поддерева/элемента массива: диапазон
//! — целые строки цели (inline-сегмент — сегмент с соседней запятой).
//! Пустые предки не чистятся: удаление последнего dotted-листа
//! сохраняет родителя пустым контейнером (семантика `a: {}`).
//! Внутренние комментарии удаляемого контейнера — typed Unsupported.

use super::ops::{line_end_with_eol, line_start, node_at, unsupported, value_at, verify};
use super::tree::{self, Kind, Node, Slot};
use super::{collect_multiline_scalar_ranges, has_comment_line, parse_index};
use crate::edit::EditError;
use crate::error::Span;
use crate::parser::inline::{has_quote_bytes, split_top_level, InlineBody, InlineBounds};
use crate::value::Value;
use crate::whitespace::is_ktav_whitespace;

pub(super) fn apply<S: AsRef<str>>(text: &str, segments: &[S]) -> Result<String, EditError> {
    if text.len() > u32::MAX as usize {
        return Err(unsupported(
            "document exceeds 4 GiB; offsets do not fit u32",
        ));
    }
    if segments.is_empty() {
        return Err(EditError::NotFound);
    }
    let original =
        crate::parse(text).map_err(|e| unsupported(&format!("source text does not parse: {e}")))?;
    // Цель обязана существовать семантически.
    super::lookup_value(&original, segments).ok_or(EditError::NotFound)?;
    let (root, root_explicit) = tree::build_with_meta(text)
        .map_err(|e| unsupported(&format!("source text does not parse: {e}")))?;
    let node = node_at(&root, segments)?;
    let slot = node.slot().ok_or_else(|| unsupported(
        "target is a noncontiguous value (dotted-key/reopen intermediate); no lossless removal range exists",
    ))?;
    let inline = if node.inline {
        Some(inline_range(text, &root, segments, slot)?)
    } else {
        None
    };
    let (from, to) = match &inline {
        Some(range) => (range.cut.start, range.cut.end),
        None => removal_range(text, slot),
    };
    // Комментарии внутри удаляемого диапазона (вне multiline-данных
    // поддерева) терялись бы — typed отказ до сплайса.
    if matches!(node.kind, Kind::Object(_) | Kind::Array(_)) {
        let mut ranges = Vec::new();
        collect_multiline_scalar_ranges(node, &mut ranges);
        if has_comment_line(text, from, to, &mut ranges) {
            return Err(unsupported(
                "target contains comment lines; removal cannot preserve them losslessly",
            ));
        }
    }
    // Ожидаемое дерево: цель удалена у родителя; элемент массива
    // сдвигает хвост естественным Vec::remove. Пустые предки НЕ
    // удаляются (no-prune).
    let mut expected = original;
    let (last, parents) = segments.split_last().ok_or(EditError::NotFound)?;
    let parent = value_at(&mut expected, parents)?;
    let last = last.as_ref();
    match parent {
        Value::Object(o) => {
            if o.shift_remove(last).is_none() {
                return Err(EditError::NotFound);
            }
        }
        Value::Array(a) => {
            let idx = parse_index(last)?;
            if idx >= a.len() {
                return Err(EditError::NotFound);
            }
            a.remove(idx);
        }
        _ => return Err(EditError::NotFound),
    }
    // Пустой документ — Object. Сохраняем тип неявного массива и внешние байты.
    if parents.is_empty()
        && !root_explicit
        && !root.inline
        && matches!(&expected, Value::Array(items) if items.is_empty())
    {
        let (start, end) = match slot {
            Slot::Item { start, body } => (start, body.1),
            Slot::Block { start, end, .. } => (start, end),
            Slot::Pair { .. } => return Err(unsupported("unexpected array slot")),
        };
        let mut result = text.to_owned();
        result.replace_range(start as usize..end as usize, "[]");
        verify(&result, &expected)?;
        return Ok(result);
    }
    // При reopen пустой предок уже может иметь собственное определение.
    let mut result = text.to_owned();
    result.replace_range(from..to, "");
    if matches_expected(&result, &expected) {
        return Ok(result);
    }
    // Новая первая строка может сменить тип корня при повторном разборе.
    if let Kind::Array(items) = &root.kind {
        if parents.is_empty() && !root_explicit && !root.inline && parse_index(last)? == 0 {
            return promote_first_item(text, &items[1..], from, to, result, &expected);
        }
    }
    // Восстанавливаем физический dotted-префикс, даже если reopen снял слот предка.
    let (colon, end) = match slot {
        Slot::Pair { colon, body } => (colon as usize, body.1 as usize),
        Slot::Block {
            anchor: Some(colon),
            end,
            ..
        } => (colon as usize, end as usize),
        _ => return Err(unsupported("cannot preserve array after removal")),
    };
    let (start, end) = match inline {
        Some(range) => (range.part.start, range.part.end),
        None => (
            line_start(text, colon).max(crate::parser::leading_bom_len(text)),
            end,
        ),
    };
    let key = &text[start..colon];
    let parts = crate::parser::inline::split_key_path(key);
    if parts.len() < 2 {
        return Err(unsupported("cannot preserve object after removal"));
    }
    let last = parts[parts.len() - 1];
    let prefix = key[..key.len() - last.len() - 1].trim_end_matches(is_ktav_whitespace);
    result.clear();
    result.push_str(&text[..start + prefix.len()]);
    result.push_str(": {}");
    result.push_str(&text[end..]);
    verify(&result, &expected)?;
    Ok(result)
}

fn promote_first_item(
    text: &str,
    items: &[Node],
    from: usize,
    to: usize,
    mut result: String,
    expected: &Value,
) -> Result<String, EditError> {
    // Для строки достаточно raw-маркера перед исходным телом.
    if let Some(first) = items.first() {
        if let (Kind::Scalar, Some(Slot::Item { start, .. })) = (&first.kind, first.slot()) {
            result.insert_str(start as usize - (to - from), ":: ");
            verify(&result, expected)?;
            return Ok(result);
        }
    }
    // Контейнер остаётся элементом, а не становится корнем.
    let end = match items.last().and_then(Node::slot) {
        Some(Slot::Item { body, .. }) => body.1,
        Some(Slot::Block { end, .. }) => end,
        _ => return Err(unsupported("missing final array item")),
    } as usize;
    let end = text[end..]
        .find(['\r', '\n'])
        .map_or(text.len(), |i| end + i);
    let eol = super::detect_eol(text, from);
    result.insert_str(end - (to - from), &format!("{eol}]"));
    result.insert_str(from, &format!("[{eol}"));
    verify(&result, expected)?;
    Ok(result)
}

/// Тихая проверка совпадения с ожидаемым деревом (для выбора варианта
/// сплайса); ошибка разбора трактуется как несовпадение.
fn matches_expected(candidate: &str, expected: &Value) -> bool {
    crate::parse(candidate).is_ok_and(|actual| actual == *expected)
}

/// Диапазон удаления: [from, to) в исходнике.
fn removal_range(text: &str, slot: Slot) -> (usize, usize) {
    let (anchor, end) = match slot {
        Slot::Pair { colon, body } => (colon as usize, body.1 as usize),
        Slot::Item { start, body } => (start as usize, body.1 as usize),
        Slot::Block { start, end, .. } => (start as usize, end as usize),
    };
    let mut from = line_start(text, anchor);
    if from == 0 {
        // BOM — метаданные исходника: не попадает в диапазон удаления.
        from = crate::parser::leading_bom_len(text);
    }
    let to = line_end_with_eol(text, end);
    // Хвост без финального EOL: съедаем и предыдущий терминатор,
    // чтобы отсутствие финального EOL документа сохранилось.
    if to == text.len() && !text[from..to].ends_with(['\n', '\r']) {
        let bytes = text.as_bytes();
        if from > 0 && bytes[from - 1] == b'\n' {
            from -= 1;
            if from > 0 && bytes[from - 1] == b'\r' {
                from -= 1;
            }
        } else if from > 0 && bytes[from - 1] == b'\r' {
            from -= 1;
        }
    }
    (from, to)
}

struct InlineRemoval {
    part: std::ops::Range<usize>,
    cut: std::ops::Range<usize>,
}

/// Диапазон сегмента inline-родителя с соседней запятой; единственный
/// сегмент — всё внутреннее пространство braces.
fn inline_range<S: AsRef<str>>(
    text: &str,
    root: &Node,
    segments: &[S],
    slot: Slot,
) -> Result<InlineRemoval, EditError> {
    let anchor = match slot {
        Slot::Pair { colon, .. } => colon as usize,
        Slot::Item { start, .. } => start as usize,
        Slot::Block { .. } => {
            return Err(unsupported("internal: inline block target"));
        }
    };
    // Синтетические dotted-узлы не имеют скобок. Нужен ближайший
    // физический контейнер, действительно содержащий эту пару.
    let mut parent = root;
    let mut owner = root.inline_range;
    for segment in &segments[..segments.len() - 1] {
        parent = node_at(parent, std::slice::from_ref(segment))?;
        if let Some((start, end)) = parent.inline_range {
            if (start as usize..end as usize).contains(&anchor) {
                owner = Some((start, end));
            }
        }
    }
    let (start, end) = owner.ok_or_else(|| unsupported("missing physical inline parent"))?;
    let (p0, p1) = (start as usize, end as usize);
    let body = text
        .get(p0..p1)
        .ok_or_else(|| unsupported("internal: invalid inline parent range"))?;
    let is_object = body.starts_with('{');
    let inner = &body[1..body.len() - 1];
    let parts = split_top_level(
        inner,
        1,
        Span { start: 0, end: 0 },
        if is_object {
            InlineBody::Object
        } else {
            InlineBody::Array
        },
        InlineBounds::for_input(body),
        has_quote_bytes(body.as_bytes()),
    )
    .map_err(|_| unsupported("cannot split inline parent for removal"))?;
    let mut spans: Vec<(usize, usize)> = Vec::with_capacity(parts.len());
    for part in parts {
        let t = part.trim_matches(is_ktav_whitespace);
        if t.is_empty() {
            continue;
        }
        let base = p0 + 1 + (part.as_ptr() as usize - inner.as_ptr() as usize);
        let t0 = base + (t.as_ptr() as usize - part.as_ptr() as usize);
        spans.push((t0, t0 + t.len()));
    }
    let pos = spans
        .iter()
        .position(|&(s, e)| s <= anchor && anchor < e)
        .ok_or_else(|| unsupported("internal: target segment not found in inline parent"))?;
    let part = spans[pos].0..spans[pos].1;
    let cut = if spans.len() == 1 {
        p0 + 1..p1 - 1
    } else if pos + 1 < spans.len() {
        part.start..spans[pos + 1].0
    } else {
        spans[pos - 1].1..part.end
    };
    Ok(InlineRemoval { part, cut })
}
