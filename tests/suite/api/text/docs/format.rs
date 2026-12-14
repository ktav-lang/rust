//! The text formatter (`ktav::format_str`) and its CLI.

#[path = "format/format_canonical_equivalence.rs"]
mod format_canonical_equivalence;
#[path = "format/format_cli.rs"]
mod format_cli;
#[path = "format/format_comments_preserved.rs"]
mod format_comments_preserved;
#[path = "format/format_explicit_root_unclosed.rs"]
mod format_explicit_root_unclosed;

#[path = "format/format_idempotent.rs"]
mod format_idempotent;

#[path = "format/format_scalar_prefix_case.rs"]
mod format_scalar_prefix_case;

fn physical_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(text);
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        let (line, tail) = rest.split_at(end);
        rest = tail
            .strip_prefix("\r\n")
            .or_else(|| tail.strip_prefix(['\r', '\n']))
            .unwrap_or(tail);
        Some(line)
    })
}
