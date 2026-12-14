//! Inline compound parser (spec 0.5.0 section 5.8).
//!
//! Parses `{ key: value, ... }` into `Value::Object` and
//! `[ v1, v2, ... ]` into `Value::Array`.
//!
//! Escape sequences (section 3.7) are processed inside inline scalar values.

mod compound;
mod escapes;
#[cfg(test)]
pub(crate) mod ix_probe;
mod keys;
mod scan;

pub(crate) use compound::{
    parse_float_value, parse_inline_array, parse_inline_object, MAX_INLINE_DEPTH,
};
pub(crate) use escapes::{process_escapes, process_escapes_at};
pub(crate) use keys::{
    decode_key_segment, decode_key_segment_at, find_unescaped_colon, has_quote_bytes,
    key_is_single_segment, quoted_span_end, scan_unescaped_colon, split_key_path, ColonScan,
};
pub(crate) use scan::split::{
    find_matching_close, find_unescaped_colon_inline, malformed_closer_not_at_end,
    scan_inline_closer, scan_inline_closer_with_bounds, split_top_level, InlineBody, InlineBounds,
    InlineCloserScan,
};

#[cfg(test)]
pub(crate) fn check_uncached_children(
    scan: impl Fn(&str, crate::Span, InlineBounds<'_>) -> Result<(), crate::Error>,
) {
    use crate::{Error, ErrorKind, Span};
    for (body, expected) in [
        ("{x: 1}", None),
        ("[1, 2]", None),
        ("{x: [1]}", None),
        ("[", Some("UnterminatedInlineCompound")),
        ("{a: 1", Some("UnterminatedInlineCompound")),
        (r"{a: 雪\q", Some("BadEscapeSequence")),
        (r"[雪\q", Some("BadEscapeSequence")),
        ("{x: 1}tail", Some("MalformedInlineCompound")),
        ("[1]tail", Some("MalformedInlineCompound")),
    ] {
        let top = format!("前{body}");
        let input = &top["前".len()..];
        let bounds = InlineBounds::over_at(&top, 4, &[]);
        let span = bounds.source_span(input);
        assert_eq!(span.start, 7);
        let result = scan(input, span, bounds);
        match (result, expected) {
            (Ok(_), None) => {}
            (Err(Error::Structured(error)), Some(code)) => {
                assert_eq!(error.code_name(), code, "{body}");
                if let ErrorKind::BadEscapeSequence { span, line, .. } = error {
                    let start = 7 + u32::try_from(body.find('\\').unwrap()).unwrap();
                    assert_eq!(line, 3);
                    assert_eq!(span, Span::new(start, start + 2));
                }
            }
            _ => panic!("unexpected uncached result: {body}"),
        }
    }
}
