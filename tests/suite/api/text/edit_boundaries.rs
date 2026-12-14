//! Границы операций 0.9: точный текст, типы и оба представления пути.
use ktav::edit::{
    edit_value, edit_value_segments, insert_value, insert_value_segments, remove_value,
    remove_value_segments, rename_key, rename_key_segments, EditError,
};
use ktav::{parse, Value};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EditCases {
    insert_true: [[String; 3]; 3],
    raw: [String; 6],
    colon: [String; 5],
    markers: [String; 5],
    promotion: [[String; 2]; 4],
    rename: [String; 3],
    order: [[String; 3]; 2],
    widths: [(usize, bool); 3],
    compact: [String; 4],
    closers: [char; 23],
    reopened: [String; 4],
    multiline: [String; 3],
}

fn edit_cases() -> Option<&'static EditCases> {
    static CASES: std::sync::OnceLock<Option<EditCases>> = std::sync::OnceLock::new();
    CASES
        .get_or_init(|| crate::regressions::load("edit"))
        .as_ref()
}

fn removal(source: &str, path: &str, parts: &[&str], expected: &str) {
    assert_eq!(
        remove_value(source, path).unwrap(),
        expected,
        "{source:?} {path}"
    );
    assert_eq!(
        remove_value_segments(source, parts).unwrap(),
        expected,
        "{source:?} {parts:?}"
    );
    #[cfg(feature = "cabi")]
    {
        let encoded = serde_json::to_vec(parts).unwrap();
        assert_eq!(
            ktav::cabi::remove_value(source.as_bytes(), path.as_bytes()).unwrap(),
            expected.as_bytes()
        );
        assert_eq!(
            ktav::cabi::remove_value_segments(source.as_bytes(), &encoded).unwrap(),
            expected.as_bytes()
        );
    }
}

#[test]
fn implicit_array_last_item_preserves_type_and_trivia() {
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for tail in ["", eol, "## после"] {
                let prefix = format!("{bom}## до{eol}{eol}  ");
                let suffix = if tail.starts_with('#') {
                    format!("{eol}{tail}")
                } else {
                    tail.to_owned()
                };
                for item in ["apple", "42", ":: true", "😀", "null"] {
                    let source = format!("{prefix}{item}{suffix}");
                    let expected = format!("{prefix}[]{suffix}");
                    removal(&source, "00", &["0"], &expected);
                    assert_eq!(parse(&expected).unwrap(), Value::Array(vec![]));
                }
            }
        }
    }
}

#[test]
fn block_items_keep_their_neighbors_and_line_endings() {
    for eol in ["\n", "\r", "\r\n"] {
        for body in [
            "{}",
            "[]",
            "[\n1\n]",
            "(\n text\n)",
            "((\ntext\n))",
            "{\nx: 1\n}",
        ] {
            let source = format!("a: [\n## before\n{body}\n## after\nend\n]\n").replace('\n', eol);
            let expected = "a: [\n## before\n## after\nend\n]\n".replace('\n', eol);
            removal(&source, "a.0", &["a", "0"], &expected);
        }
        for body in ["(\n text\n)", "((\ntext\n))"] {
            let source = format!("## head\n{body}\n## tail").replace('\n', eol);
            let expected = "## head\n[]\n## tail".replace('\n', eol);
            removal(&source, "0", &["0"], &expected);
        }
    }
}

#[test]
fn removal_matches_shared_source_bytes() {
    type Case = (String, String, Vec<String>, String);
    let Some(rows) = crate::regressions::load::<Vec<Case>>("remove") else {
        return;
    };
    assert_eq!(rows.len(), 24);
    for (source, path, parts, expected) in rows {
        let segments: Vec<_> = parts.iter().map(String::as_str).collect();
        removal(&source, &path, &segments, &expected);
    }
}

#[test]
fn mutations_compose_without_changing_unrelated_bytes_or_order() {
    for eol in ["\n", "\r\n", "\r"] {
        let prefix = format!("\u{feff}## до{eol}cfg: [{{first: 1, last: 2");
        let suffix = format!("}}]{eol}## после");
        let source = format!("{prefix}{suffix}");
        let value = Value::Integer("7".into());
        let path = ["cfg", "0", "new"];
        let inserted = insert_value(&source, "cfg.0.new", &value).unwrap();
        assert_eq!(inserted, format!("{prefix}, new: 7{suffix}"));
        assert_eq!(
            insert_value_segments(&source, &path, &value).unwrap(),
            inserted
        );
        let renamed = rename_key(&inserted, "cfg.0.new", "next").unwrap();
        assert_eq!(
            rename_key_segments(&inserted, &path, "next").unwrap(),
            renamed
        );
        assert_eq!(renamed, format!("{prefix}, next: 7{suffix}"));
        assert_eq!(rename_key(&renamed, "cfg.0.next", "new").unwrap(), inserted);
        let changed = edit_value(&renamed, "cfg.0.next", &Value::Bool(true)).unwrap();
        assert_eq!(changed, format!("{prefix}, next: true{suffix}"));
        assert_eq!(
            edit_value_segments(&changed, &["cfg", "0", "next"], &Value::Bool(true)).unwrap(),
            changed
        );
        removal(&changed, "cfg.0.next", &["cfg", "0", "next"], &source);
    }
}

#[test]
fn array_index_boundaries_are_not_object_key_rules() {
    let source = "arr: [1, 2]\nobj: {01: kept, 1: other}";
    for index in ["+1", "-1", "２", "2", "18446744073709551616"] {
        assert!(matches!(
            remove_value_segments(source, &["arr", index]),
            Err(EditError::NotFound)
        ));
        assert!(matches!(
            edit_value(source, &format!("arr.{index}"), &Value::Null),
            Err(EditError::NotFound)
        ));
    }
    removal(
        source,
        "arr.01",
        &["arr", "01"],
        "arr: [1]\nobj: {01: kept, 1: other}",
    );
    removal(
        source,
        "obj.01",
        &["obj", "01"],
        "arr: [1, 2]\nobj: {1: other}",
    );
}

#[test]
fn reopened_blocks_materialize_the_physical_prefix() {
    for eol in ["\n", "\r\n", "\r"] {
        for bom in ["", "\u{feff}"] {
            for tail in ["", eol] {
                for body in [
                    "1",
                    "[1, 2]",
                    "{x: 1}",
                    "{\n    x: 1\n  }",
                    "[\n    1\n  ]",
                    "(\ntext\n  )",
                ] {
                    let prefix = format!("{bom}a: {{\n  ## до\n  b");
                    let suffix = "\n  ## после\n}\na.d: 2";
                    let src = format!("{prefix}.c: {body}{suffix}").replace('\n', eol) + tail;
                    let expected = format!("{prefix}: {{}}{suffix}").replace('\n', eol) + tail;
                    removal(&src, "a.b.c", &["a", "b", "c"], &expected);
                    assert_eq!(
                        parse(&expected).unwrap(),
                        parse("a: {b: {}, d: 2}").unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn reopened_leaf_mutations_preserve_neighbors() {
    for eol in ["\n", "\r", "\r\n"] {
        let src = "a: {\n  b.c: 1\n  ## keep\n}\na.d: 2".replace('\n', eol);
        let renamed = rename_key_segments(&src, &["a", "b", "c"], "雪").unwrap();
        assert_eq!(renamed, src.replace("b.c", "b.雪"));
        let changed = edit_value(&renamed, "a.b.雪", &Value::Bool(false)).unwrap();
        assert_eq!(changed, renamed.replace(": 1", ": false"));
        removal(
            &changed,
            "a.b.雪",
            &["a", "b", "雪"],
            &src.replace("b.c: 1", "b: {}"),
        );
        assert!(matches!(
            remove_value(&src, "a"),
            Err(EditError::Unsupported { .. })
        ));
        assert!(matches!(
            rename_key(&src, "a.b.c", ""),
            Err(EditError::Unsupported { .. })
        ));
        assert!(matches!(
            rename_key(&src, "a.b.c.x", "z"),
            Err(EditError::NotFound)
        ));
        assert!(matches!(
            rename_key(&src, "a.b", "d"),
            Err(EditError::AlreadyExists)
        ));
    }
}

fn insertion(source: &str, key: &str, expected: &str) {
    let value = Value::Bool(true);
    assert_eq!(
        insert_value(source, key, &value).unwrap(),
        expected,
        "{source:?}"
    );
    assert_eq!(
        insert_value_segments(source, &[key], &value).unwrap(),
        expected
    );
    assert_eq!(
        parse(expected).unwrap().as_object().unwrap().get(key),
        Some(&value)
    );
    #[cfg(feature = "cabi")]
    {
        let path = serde_json::to_vec(&[key]).unwrap();
        assert_eq!(
            ktav::cabi::insert_value(source.as_bytes(), key.as_bytes(), b"true").unwrap(),
            expected.as_bytes()
        );
        assert_eq!(
            ktav::cabi::insert_value_segments(source.as_bytes(), &path, b"true").unwrap(),
            expected.as_bytes()
        );
    }
}

#[test]
fn explicit_root_unicode_at_eof_and_reversible_edits() {
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for (member, indent) in [(String::new(), "    "), (format!("  x: 1{eol}"), "  ")] {
                for tail in ["a", "ц", "雪", "😀"] {
                    let prefix = format!("{bom}{{{eol}{member}");
                    let suffix = format!("}}{eol}## }} {tail}");
                    let src = format!("{prefix}{suffix}");
                    let out = format!("{prefix}{indent}雪: true{eol}{suffix}");
                    insertion(&src, "雪", &out);
                    let renamed = rename_key(&out, "雪", "😀").unwrap();
                    assert_eq!(renamed, format!("{prefix}{indent}😀: true{eol}{suffix}"));
                    assert_eq!(rename_key_segments(&renamed, &["😀"], "雪").unwrap(), out);
                    assert_eq!(edit_value(&out, "雪", &Value::Bool(true)).unwrap(), out);
                    removal(&out, "雪", &["雪"], &src);
                }
            }
        }
    }
    insertion(
        "{\r\n  x: 1\n}\r## 雪",
        "y",
        "{\r\n  x: 1\n  y: true\r}\r## 雪",
    );
}

#[test]
fn root_closer_accepts_all_spec_whitespace() {
    for cp in (9..=13)
        .chain([32, 0x85, 0xa0, 0x1680])
        .chain(0x2000..=0x200a)
        .chain([0x2028, 0x2029, 0x202f, 0x205f, 0x3000])
    {
        let ws = char::from_u32(cp).unwrap();
        let eol = if ws == '\r' { "\r" } else { "\n" };
        insertion(
            &format!("{{{eol}}}{ws}"),
            "k",
            &format!("{{{eol}    k: true{eol}}}{ws}"),
        );
    }
}

#[test]
fn empty_block_inherits_indent_after_bom() {
    let Some(cases) = crate::format_edit() else {
        return;
    };
    for [src, path, expected] in cases.indent {
        assert_eq!(
            insert_value(&src, &path, &Value::Bool(true)).unwrap(),
            expected
        );
        assert_eq!(
            insert_value_segments(&src, &["cfg", "k"], &Value::Bool(true)).unwrap(),
            expected
        );
        #[cfg(feature = "cabi")]
        assert_eq!(
            ktav::cabi::insert_value(src.as_bytes(), path.as_bytes(), b"true").unwrap(),
            expected.as_bytes()
        );
    }
}

#[test]
fn sibling_indent_survives_a_full_edit_sequence() {
    let Some(cases) = edit_cases() else { return };
    for ws in cases.closers {
        for eol in ["\n", "\r", "\r\n"] {
            let src = format!("\u{feff}cfg: {{{eol}\t{ws}a: 1{eol}\t{ws}## keep{eol}}}");
            let inserted = insert_value(&src, "cfg.k", &Value::Bool(true)).unwrap();
            assert_eq!(
                inserted,
                format!("{}\t{ws}k: true{eol}}}", src.strip_suffix('}').unwrap())
            );
            let renamed = rename_key_segments(&inserted, &["cfg", "k"], "雪").unwrap();
            let edited = edit_value(&renamed, "cfg.雪", &Value::Integer("2".into())).unwrap();
            assert_eq!(edited, inserted.replace("k: true", "雪: 2"));
            removal(&edited, "cfg.雪", &["cfg", "雪"], &src);
        }
    }
}

#[test]
fn leading_bom_in_first_key_is_data() {
    let Some(cases) = edit_cases() else { return };
    for [src, key, expected] in &cases.insert_true {
        insertion(src, key, expected);
    }
}

#[test]
fn removing_first_item_rechecks_root_dispatch() {
    let Some(cases) = edit_cases() else { return };
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for tail in ["", eol] {
                for [next, promoted] in &cases.promotion {
                    let src = format!("{bom}apple{eol}## keep{eol}  {next}{tail}");
                    let out = format!("{bom}## keep{eol}  {promoted}{tail}");
                    removal(&src, "00", &["0"], &out);
                }
            }
        }
    }
}

#[test]
fn removed_first_item_promotes_container() {
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for tail in ["", eol] {
                for next in ["{}", "[]", "{a: 1}", "[1, 2]", "{\na: 1\n}", "[\n1\n]"] {
                    let next = next.replace('\n', eol);
                    let src =
                        format!("{bom}apple{eol}## keep{eol}{next}{eol}end{eol}## tail{tail}");
                    let out =
                        format!("{bom}[{eol}## keep{eol}{next}{eol}end{eol}]{eol}## tail{tail}");
                    removal(&src, "0", &["0"], &out);
                }
            }
        }
    }
}

fn replacement(source: &str, path: &str, value: &Value, wire: &str) -> String {
    let parts: Vec<_> = path.split('.').collect();
    let out = edit_value(source, path, value)
        .unwrap_or_else(|err| panic!("{source:?} {path} -> {value:?}: {err:?}"));
    assert_eq!(edit_value_segments(source, &parts, value).unwrap(), out);
    #[cfg(feature = "cabi")]
    {
        let src = source.as_bytes();
        let json = wire.as_bytes();
        let segments = serde_json::to_vec(&parts).unwrap();
        assert_eq!(
            ktav::cabi::edit_value(src, path.as_bytes(), json).unwrap(),
            out.as_bytes()
        );
        assert_eq!(
            ktav::cabi::edit_value_segments(src, &segments, json).unwrap(),
            out.as_bytes()
        );
    }
    #[cfg(not(feature = "cabi"))]
    let _ = wire;
    out
}

#[test]
fn edit_type_transitions_in_ten_contexts() {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Matrix {
        contexts: [[String; 3]; 10],
        values: [[String; 2]; 7],
    }
    let Some(matrix) = crate::regressions::load::<Matrix>("transitions") else {
        return;
    };
    let values = [
        Value::Null,
        Value::Bool(true),
        Value::Integer("-7".into()),
        Value::Float("1.25".into()),
        Value::String("雪".into()),
        Value::Array(vec![Value::Bool(true)]),
        parse("x: false").unwrap(),
    ];
    for [before, path, after] in &matrix.contexts {
        for [old, _] in &matrix.values {
            let src = format!("{before}{old}{after}");
            for ([new, wire], value) in matrix.values.iter().zip(&values) {
                let out = replacement(&src, path, value, wire);
                let expected = format!("{before}{new}{after}");
                assert_eq!(
                    parse(&out).unwrap(),
                    parse(&expected).unwrap(),
                    "{src:?} -> {out:?}"
                );
                assert!(out.starts_with(before) && out.ends_with(after), "{out:?}");
                if old == new {
                    assert_eq!(out, src);
                }
            }
        }
    }
}

#[test]
fn array_marker_requires_both_colons() {
    let Some(cases) = edit_cases() else { return };
    for item in &cases.markers {
        let src = format!("[\n  {item}\n  keep\n]");
        let out = replacement(&src, "0", &Value::Bool(true), "true");
        let gap = if item.starts_with("::") { " " } else { "" };
        assert_eq!(out, format!("[\n  {gap}true\n  keep\n]"));
    }
}

#[test]
fn first_implicit_item_can_become_a_container() {
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for (body, value) in [
                ("{}", Value::Object(Default::default())),
                ("[]", Value::Array(vec![])),
            ] {
                for tail in [
                    String::new(),
                    format!("{eol}## keep{eol}pear"),
                    format!("{eol}[1]{eol}## tail{eol}"),
                ] {
                    let prefix = format!("{bom}## до{eol}");
                    let src = format!("{prefix}  apple{tail}");
                    let out = replacement(&src, "00", &value, body);
                    let (items, suffix) =
                        tail.split_at(tail.find(&format!("{eol}## tail")).unwrap_or(tail.len()));
                    assert_eq!(out, format!("{prefix}[{eol}  {body}{items}{eol}]{suffix}"));
                }
            }
        }
    }
    for item in [
        "apple",
        ":: true",
        "42",
        "null",
        "false",
        "1.5",
        "(\n text\n)",
    ] {
        for body in ["{x: 1}", "[1, 2]"] {
            let value = parse(body).unwrap();
            let src = format!("{item}\npear");
            let out = edit_value(&src, "0", &value).unwrap();
            assert_eq!(
                parse(&out).unwrap(),
                Value::Array(vec![value, Value::String("pear".into())])
            );
        }
    }
}

#[test]
fn removal_preserves_promoted_object_keys_and_order() {
    for eol in ["\n", "\r", "\r\n"] {
        for tail in ["", eol] {
            for key in ["name", "雪.x", r"a\.b", "\u{feff}name"] {
                let src = format!("a: 1{eol}\u{feff}{key}: 2{tail}");
                let expected = format!(r"\uFEFF{key}: 2{tail}");
                removal(&src, "a", &["a"], &expected);
                for prefix in ["\u{feff}".to_string(), format!("## keep{eol}")] {
                    removal(
                        &format!("{prefix}{src}"),
                        "a",
                        &["a"],
                        &format!("{prefix}\u{feff}{key}: 2{tail}"),
                    );
                }
            }
            let src = format!("a.x: 1{eol}b: 2{eol}a.y: 3{tail}");
            let expected = src.replace("a.x: 1", "a: {}");
            removal(&src, "a.x", &["a", "x"], &expected);
            let tree = parse(&expected).unwrap();
            assert_eq!(
                tree.as_object()
                    .unwrap()
                    .keys()
                    .map(|k| k.as_str())
                    .collect::<Vec<_>>(),
                ["a", "b"]
            );
        }
    }
}

#[test]
fn escaped_inline_values_survive_edit_format_and_removal() {
    for quote in ['"', '\'', '`'] {
        for slash_count in 0..=5 {
            for token in [
                ",", "[", "]", "{", "}", "雪", "true", "001", "()", "##", "\u{feff}", "\u{3000}",
            ] {
                let src = format!("cfg: {{{quote}a.b{quote}: old, keep: ok}}");
                let text = format!("{}{token}", "\\".repeat(slash_count));
                let value = Value::String(text.as_str().into());
                let out = edit_value_segments(&src, &["cfg", "a.b"], &value).unwrap();
                let tree = parse(&out).unwrap();
                let cfg = tree.as_object().unwrap()["cfg"].as_object().unwrap();
                assert_eq!(cfg["a.b"], value);
                assert_eq!(parse(&ktav::format_str(&out).unwrap()).unwrap(), tree);
                let restored = edit_value(&out, r"cfg.a\.b", &Value::String("old".into())).unwrap();
                assert_eq!(parse(&restored).unwrap(), parse(&src).unwrap());
                if out.contains('\n') {
                    removal(
                        &out,
                        r"cfg.a\.b",
                        &["cfg", "a.b"],
                        "cfg: {\n    keep: ok\n}",
                    );
                } else {
                    assert_eq!(restored, src);
                    removal(&out, r"cfg.a\.b", &["cfg", "a.b"], "cfg: {keep: ok}");
                }
            }
        }
    }
}

#[test]
fn empty_raw_pair_gains_a_separator_only_when_needed() {
    let Some(cases) = edit_cases() else { return };
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for tail in ["", eol] {
                for ws in ["", " ", "\t", "\u{3000}"] {
                    let prefix = format!("{bom}## keep{eol}  k");
                    let src = format!("{prefix}::{ws}{tail}");
                    for text in cases.raw.iter().map(String::as_str) {
                        let wire = serde_json::to_string(text).unwrap();
                        let out = replacement(&src, "k", &Value::String(text.into()), &wire);
                        let gap = if text.is_empty() { "" } else { " " };
                        assert_eq!(out, format!("{prefix}::{gap}{text}{ws}{tail}"));
                    }
                }
            }
        }
    }
}

#[test]
fn empty_raw_pair_accepts_non_strings_and_blocks() {
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for tail in ["", eol] {
                for ws in ["", " ", "\t", "\u{3000}"] {
                    let prefix = format!("{bom}## keep{eol}  k");
                    let src = format!("{prefix}::{ws}{tail}");
                    for (value, body) in [
                        (Value::Bool(true), "true"),
                        (Value::Integer("42".into()), "42"),
                        (Value::Array(vec![]), "[]"),
                        (Value::Object(Default::default()), "{}"),
                    ] {
                        assert_eq!(
                            replacement(&src, "k", &value, body),
                            format!("{prefix}: {body}{ws}{tail}")
                        );
                    }
                }
            }
        }
    }
    let value = Value::String("雪\n梨".into());
    let out = replacement("k::", "k", &value, r#""雪\n梨""#);
    assert_eq!(parse(&out).unwrap().as_object().unwrap()["k"], value);
    assert_eq!(
        replacement("k::", "k", &Value::String("x".into()), r#""x""#),
        "k:: x"
    );
}

#[test]
fn reordering_is_not_a_no_op_even_in_arrays() {
    let Some(cases) = edit_cases() else { return };
    let object = parse("b: 2\na: 1").unwrap();
    let wire = r#"{"b":2,"a":1}"#;
    for [src, path, expected] in &cases.order {
        let out = replacement(src, path, &object, wire);
        assert_eq!(&out, expected);
        assert_eq!(replacement(&out, path, &object, wire), out);
    }
}

#[test]
fn reordering_requires_a_contiguous_comment_free_target() {
    let object = parse("b: 2\na: 1").unwrap();
    let array = Value::Array(vec![object.clone()]);
    assert_eq!(
        replacement("cfg: [{a: 1, b: 2}]", "cfg", &array, r#"[{"b":2,"a":1}]"#),
        "cfg: [{b: 2, a: 1}]"
    );
    for src in ["cfg: {\n  a: 1\n  ## keep\n  b: 2\n}", "cfg.a: 1\ncfg.b: 2"] {
        assert!(matches!(
            edit_value(src, "cfg", &object),
            Err(EditError::Unsupported { .. })
        ));
        assert_eq!(
            edit_value(src, "cfg", &parse("a: 1\nb: 2").unwrap()).unwrap(),
            src
        );
    }
}

#[test]
fn compact_inline_pair_keeps_leading_colons_as_data() {
    let Some(cases) = edit_cases() else { return };
    for sep in [":", "::"] {
        for gap in ["", " ", "\t", "\u{a0}"] {
            for text in cases.colon.iter().map(String::as_str) {
                let src = format!("cfg: {{k{sep}{gap}old, keep: 1}}\r\n");
                let wire = serde_json::to_string(text).unwrap();
                let out = replacement(&src, "cfg.k", &Value::String(text.into()), &wire);
                let extra = if sep == ":" && gap.is_empty() && text.starts_with(':') {
                    " "
                } else {
                    ""
                };
                assert_eq!(out, src.replace("old", &format!("{extra}{text}")));
                assert_eq!(
                    parse(&out).unwrap(),
                    parse(&format!("cfg: {{k:: {text}, keep: 1}}")).unwrap()
                );
            }
        }
    }
}

#[test]
fn rename_uses_the_physical_pair_not_quotes_in_previous_values() {
    let Some(cases) = edit_cases() else { return };
    for quote in ['"', '\'', '`'] {
        for template in &cases.rename {
            let prev = template.replace("{quote}", &quote.to_string());
            for sep in [":", "::"] {
                let src = format!("\u{feff}cfg: {{a{sep} {prev}, p.  b  : 2, keep: 3}}\r\n");
                let expected = src.replace("  b  ", "  新  ");
                assert_eq!(rename_key(&src, "cfg.p.b", "新").unwrap(), expected);
                assert_eq!(
                    rename_key_segments(&src, &["cfg", "p", "b"], "新").unwrap(),
                    expected
                );
                assert_eq!(rename_key(&expected, "cfg.p.新", "b").unwrap(), src);
                #[cfg(feature = "cabi")]
                {
                    assert_eq!(
                        ktav::cabi::rename_key(src.as_bytes(), b"cfg.p.b", "新".as_bytes())
                            .unwrap(),
                        expected.as_bytes()
                    );
                    assert_eq!(
                        ktav::cabi::rename_key_segments(
                            src.as_bytes(),
                            br#"["cfg","p","b"]"#,
                            "新".as_bytes()
                        )
                        .unwrap(),
                        expected.as_bytes()
                    );
                }
            }
        }
    }
}

fn check_string_insert(src: &str, path: &str, text: &str, expected: &str) {
    let value = Value::String(text.into());
    let segments: Vec<_> = path.split('.').collect();
    assert_eq!(insert_value(src, path, &value).unwrap(), expected);
    assert_eq!(
        insert_value_segments(src, &segments, &value).unwrap(),
        expected
    );
    #[cfg(feature = "cabi")]
    {
        let json = serde_json::to_vec(text).unwrap();
        let encoded = serde_json::to_vec(&segments).unwrap();
        assert_eq!(
            ktav::cabi::insert_value(src.as_bytes(), path.as_bytes(), &json).unwrap(),
            expected.as_bytes()
        );
        assert_eq!(
            ktav::cabi::insert_value_segments(src.as_bytes(), &encoded, &json).unwrap(),
            expected.as_bytes()
        );
    }
}

#[test]
fn promoted_compact_pairs_get_only_the_missing_separator_space() {
    let Some(cases) = edit_cases() else { return };
    for eol in ["\n", "\r", "\r\n"] {
        for gap in cases.compact.iter().map(String::as_str) {
            let ws = if gap.is_empty() { " " } else { gap };
            for end in ["", eol] {
                let prefix = format!("\u{feff}## до{eol}cfg: ");
                let suffix = format!("{eol}    keep: 1{eol}}}{end}");
                let block = format!("(({eol}one{eol}two{eol}        ))");
                for (child, path, expanded) in [
                    (
                        "{k: old}",
                        "cfg.a.k",
                        format!("{{{eol}        k: {block}{eol}    }}"),
                    ),
                    (
                        "[old]",
                        "cfg.a.0",
                        format!("[{eol}        {block}{eol}    ]"),
                    ),
                ] {
                    let src = format!("{prefix}{{a:{gap}{child}, keep: 1}}{end}");
                    let expected = format!("{prefix}{{{eol}    a:{ws}{expanded}{suffix}");
                    let out = replacement(
                        &src,
                        path,
                        &Value::String("one\ntwo".into()),
                        r#""one\ntwo""#,
                    );
                    assert_eq!(out, expected);
                }
                let src = format!("{prefix}{{a:{gap}{{x: 0}}, keep: 1}}{end}");
                let expected = format!("{prefix}{{{eol}    a:{ws}{{{eol}        x: 0{eol}        k: {block}{eol}    }}{suffix}");
                check_string_insert(&src, "cfg.a.k", "one\ntwo", &expected);
            }
        }
    }
}

#[test]
fn promote_compact_on_width_or_escape_pressure() {
    for text in ["雪".repeat(101), "a,b,c,d,e".to_owned()] {
        let wire = serde_json::to_string(&text).unwrap();
        let out = replacement(
            "cfg: {a:{k: old}}",
            "cfg.a.k",
            &Value::String(text.as_str().into()),
            &wire,
        );
        assert_eq!(
            out,
            format!("cfg: {{\n    a: {{\n        k: {text}\n    }}\n}}")
        );
    }
}

#[test]
fn verbatim_closers_use_all_inline_whitespace() {
    let Some(cases) = edit_cases() else { return };
    for c in &cases.closers {
        for marker in [format!("{c}))"), format!(")){c}"), format!("{c})){c}")] {
            let text = format!("first\n{marker}\nlast");
            let encoded = text.replace('\n', r"\n");
            let wire = serde_json::to_string(&text).unwrap();
            let value = Value::String(text.as_str().into());
            let expected = format!("cfg: {{k: {encoded}}}");
            let out = replacement("cfg: {k: old}", "cfg.k", &value, &wire);
            assert_eq!(out, expected);
            check_string_insert("cfg: {}", "cfg.k", &text, &expected);
            assert!(
                matches!(edit_value("k: old", "k", &value), Err(EditError::Unsupported { reason }) if reason.contains("verbatim"))
            );
        }
    }
}

#[test]
fn zero_width_space_is_not_a_verbatim_closer() {
    let out = replacement(
        "a: [old]",
        "a.0",
        &Value::String("x\n\u{200b}))\ny".into()),
        r#""x\n\u200b))\ny""#,
    );
    assert_eq!(out, "a: [\n    ((\nx\n\u{200b}))\ny\n    ))\n]");
}

#[test]
fn hash_keys_never_become_comments() {
    let Some(cases) = crate::edges() else { return };
    let value = Value::String(cases.text.as_str().into());
    let wire = serde_json::to_string(&cases.text).unwrap();
    for [src, path, expected] in &cases.hash_keys {
        assert_eq!(&replacement(src, path, &value, &wire), expected);
    }
    for [src, path, expected] in &cases.insert {
        check_string_insert(src, path, &cases.text, expected);
    }
}

#[test]
fn hash_keys_keep_inline_width_and_quoted_keys_can_expand() {
    for width in [99, 100, 101] {
        let src = "cfg: {##meta: 1, k: old}";
        let text = "界".repeat(width - src.len() + 3);
        let value = Value::String(text.as_str().into());
        let wire = serde_json::to_string(&text).unwrap();
        assert_eq!(
            replacement(src, "cfg.k", &value, &wire),
            src.replace("old", &text)
        );
        check_string_insert(
            "cfg: {##meta: 1}",
            "cfg.k",
            &text,
            &src.replace("old", &text),
        );
    }
    let src = "cfg: {\"##meta\": 1, k: old}";
    let out = replacement(
        src,
        "cfg.k",
        &Value::String("one\ntwo".into()),
        r#""one\ntwo""#,
    );
    assert!(out.starts_with("cfg: {\n    \"##meta\": 1\n"));
}

#[test]
fn reopened_outer_range_only_owns_edits_inside_it() {
    let Some(cases) = edit_cases() else { return };
    for eol in ["\n", "\r", "\r\n"] {
        let [source, path, text, output] = &cases.reopened;
        let src = source.replace('\n', eol);
        let value = Value::String(text.as_str().into());
        let wire = serde_json::to_string(text).unwrap();
        let expected = output.replace('\n', eol);
        assert_eq!(replacement(&src, path, &value, &wire), expected);
        check_string_insert(
            &src,
            "cfg.a.new",
            text,
            &expected.replace("k: ((", &format!("k: old{eol}        new: ((")),
        );
        let external = replacement(&src, "cfg.extra.x", &value, &wire);
        assert_eq!(
            external,
            src.replace(
                "{x: old}",
                &format!("{{{eol}    x: (({eol}first{eol}second{eol}    )){eol}}}")
            )
        );
    }
}

#[test]
fn reopened_array_width_counts_unicode_scalars() {
    let Some(cases) = edit_cases() else { return };
    for &(width, expanded) in &cases.widths {
        let line = "cfg: {a: [{k: old}]}";
        let text = "界".repeat(width - line.len() + 3);
        let src = format!("{line}\ncfg.more: 2");
        let out = replacement(
            &src,
            "cfg.a.0.k",
            &Value::String(text.as_str().into()),
            &format!("\"{text}\""),
        );
        assert_eq!(
            parse(&out).unwrap(),
            parse(&src.replace("old", &text)).unwrap()
        );
        assert_eq!(out.contains("cfg: {\n"), expanded);
        if !expanded {
            assert_eq!(out, src.replace("old", &text));
        }
    }
}

#[test]
fn rendered_data_does_not_change_multiline_mode() {
    let Some(cases) = edit_cases() else { return };
    let [input, wire, output] = &cases.multiline;
    let value = parse(input).unwrap();
    for eol in ["\n", "\r", "\r\n"] {
        let src = format!("cfg: old{eol}");
        let out = replacement(&src, "cfg", &value, wire);
        let expected = output.replace('\n', eol);
        assert_eq!(out, expected);
        let before = format!("## start{eol}");
        let after = format!("## start{eol}{expected}");
        assert_eq!(insert_value(&before, "cfg", &value).unwrap(), after);
        assert_eq!(
            insert_value_segments(&before, &["cfg"], &value).unwrap(),
            after
        );
        #[cfg(feature = "cabi")]
        {
            assert_eq!(
                ktav::cabi::insert_value(before.as_bytes(), b"cfg", wire.as_bytes()).unwrap(),
                after.as_bytes()
            );
            assert_eq!(
                ktav::cabi::insert_value_segments(
                    before.as_bytes(),
                    br#"["cfg"]"#,
                    wire.as_bytes()
                )
                .unwrap(),
                after.as_bytes()
            );
        }
    }
}

#[test]
fn four_byte_paths_report_source_byte_offsets() {
    let path = r"a\.😀.雪";
    let src = "\"a.😀\".雪: 1";
    let value = Value::Bool(true);
    assert_eq!(edit_value(src, path, &value).unwrap(), "\"a.😀\".雪: true");
    for bad in [format!("{path}."), format!("{path}.\\q")] {
        assert!(
            matches!(edit_value(src,&bad,&value), Err(EditError::InvalidPath {offset}) if offset == path.len()+1)
        );
    }
}

#[test]
fn nested_cr_keeps_inline_insert_lossless() {
    for input in [r"{a: [x\ry]}", r"[{a: x\n))\ny}]"] {
        let value = parse(input).unwrap();
        let out = insert_value("cfg: {}", "cfg.item", &value).unwrap();
        assert!(!out.contains(['\r', '\n']));
        let parsed = parse(&out).unwrap();
        assert_eq!(
            parsed.as_object().unwrap()["cfg"].as_object().unwrap()["item"],
            value
        );
        assert_eq!(remove_value(&out, "cfg.item").unwrap(), "cfg: {}");
    }
}

#[test]
fn escape_overhead_uses_the_actual_first_character_encoding() {
    let Some(cases) = crate::layout_wire() else {
        return;
    };
    for [src, text, expected] in cases.layout {
        let value = Value::String(text.as_str().into());
        let wire = serde_json::to_string(&text).unwrap();
        assert_eq!(
            replacement(&src, "cfg.k", &value, &wire),
            expected,
            "{src}: {text}"
        );
        if src == "cfg: {k: old}" {
            check_string_insert("cfg: {}", "cfg.k", &text, &expected);
            let array = replacement("cfg: [old]", "cfg.0", &value, &wire);
            assert_eq!(array.contains('\n'), expected.contains('\n'), "{array}");
            assert_eq!(
                parse(&array).unwrap().as_object().unwrap()["cfg"],
                Value::Array(vec![value])
            );
        }
    }
}

#[test]
fn nested_escape_budget_is_per_string_and_keeps_fallback() {
    for width in [31, 32, 33] {
        let text = format!("[a,b,c]{}", "雪".repeat(width - 7));
        let value = Value::Array(vec![Value::String(text.as_str().into())]);
        let wire = serde_json::to_string(&[&text]).unwrap();
        let out = replacement("cfg: {k:: old}", "cfg.k", &value, &wire);
        assert_eq!(out.contains('\n'), width <= 32, "{out}");
        let inserted = insert_value("cfg: {}", "cfg.k", &value).unwrap();
        assert_eq!(inserted, out);
    }
    let text = format!("[a,b,c]{}\r", "界".repeat(101));
    let out = replacement(
        "cfg: [old]",
        "cfg.0",
        &Value::String(text.as_str().into()),
        &serde_json::to_string(&text).unwrap(),
    );
    assert!(!out.contains(['\r', '\n']));
    assert_eq!(
        parse(&out).unwrap().as_object().unwrap()["cfg"],
        Value::Array(vec![Value::String(text.as_str().into())])
    );
}

#[test]
fn combined_layout_preserves_siblings_and_line_endings() {
    let Some(cases) = crate::combined() else {
        return;
    };
    for [src, path, text, expected] in cases.edits {
        let value = Value::String(text.as_str().into());
        let wire = serde_json::to_string(&text).unwrap();
        assert_eq!(replacement(&src, &path, &value, &wire), expected, "{src}");
    }
}
