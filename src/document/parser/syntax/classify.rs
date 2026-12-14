//! Classify the text following a `:` (or a bare array-line) into a
//! [`ValueStart`].
//!
//! Under spec 0.5.0 this module handles:
//! - § 5.2 rules 1–5 (structural openers, empty strings)
//! - § 5.2 rules 10–12 (keywords: null / true / false)
//! - § 5.2 rules 13–14 (number inference via § 3.6 grammar)
//! - § 5.2 rule 15 (fallback to String)
//!
//! Rules 6–9 (inline compounds) are deferred to Phase 4.

use memchr::memchr3;

use crate::error::{Error, ErrorKind, Span};
use crate::value::Scalar;
use crate::whitespace::is_ktav_whitespace;

use super::value_start::ValueStart;
use crate::parser::inline;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::document::parser) enum ValueShape {
    Scalar,
    EmptyString,
    OpenObject,
    OpenArray,
    EmptyObject,
    EmptyArray,
    OpenMultilineStripped,
    OpenMultilineVerbatim,
    InlineValue,
}

/// Общая структурная классификация без построения значения.
pub(in crate::document::parser) fn classify_value_shape(text: &str) -> ValueShape {
    let trimmed = text.trim_start_matches(is_ktav_whitespace);
    match trimmed {
        "{" => ValueShape::OpenObject,
        "[" => ValueShape::OpenArray,
        "(" => ValueShape::OpenMultilineStripped,
        "((" => ValueShape::OpenMultilineVerbatim,
        "()" | "(())" => ValueShape::EmptyString,
        _ if trimmed.starts_with('{') => {
            if trimmed.ends_with('}')
                && trimmed[1..trimmed.len() - 1]
                    .trim_matches(is_ktav_whitespace)
                    .is_empty()
            {
                ValueShape::EmptyObject
            } else {
                ValueShape::InlineValue
            }
        }
        _ if trimmed.starts_with('[') => {
            if trimmed.ends_with(']')
                && trimmed[1..trimmed.len() - 1]
                    .trim_matches(is_ktav_whitespace)
                    .is_empty()
            {
                ValueShape::EmptyArray
            } else {
                ValueShape::InlineValue
            }
        }
        _ => ValueShape::Scalar,
    }
}

/// `text` MUST already have trailing whitespace removed (guaranteed by
/// `handle_line`'s `raw.trim_matches(is_ktav_whitespace)` at the top of
/// the pipeline). Only leading whitespace — between `:` and the value — needs to be stripped here.
///
/// `trimmed_span` covers the trimmed source line; it is used as the
/// `Span` payload for any structured error emitted here.
pub(in crate::document::parser) fn classify_value_start(
    text: &str,
    line_num: usize,
    trimmed_span: Span,
    strict: bool,
) -> Result<ValueStart, Error> {
    // § 3.3 fixed class, never the host primitive. Same pre-split line
    // as `handle_line` (LF/CR cannot occur); full class for exact trim
    // parity.
    let trimmed = text.trim_start_matches(is_ktav_whitespace);

    match classify_value_shape(trimmed) {
        ValueShape::OpenObject => return Ok(ValueStart::OpenObject),
        ValueShape::OpenArray => return Ok(ValueStart::OpenArray),
        ValueShape::EmptyObject => return Ok(ValueStart::EmptyObject),
        ValueShape::EmptyArray => return Ok(ValueStart::EmptyArray),
        ValueShape::OpenMultilineStripped => return Ok(ValueStart::OpenMultilineStripped),
        ValueShape::OpenMultilineVerbatim => return Ok(ValueStart::OpenMultilineVerbatim),
        ValueShape::EmptyString => return Ok(ValueStart::Scalar(Scalar::new(""))),
        ValueShape::InlineValue => {
            let (open, close) = if trimmed.starts_with('{') {
                (b'{', b'}')
            } else {
                (b'[', b']')
            };
            return dispatch_inline_compound(trimmed, open, close, line_num, trimmed_span, strict);
        }
        ValueShape::Scalar => {}
    }

    // Spec 0.7 § 5.2: only the bare tokens `(` / `((` (followed by
    // line-end) open multi-line strings — anything else starting with `(`
    // is an ordinary inline scalar and falls through to classification
    // below (fixture `inline/paren_scalar_is_string`: `d: (tail` inline
    // and, by the same § 5.2 value grammar, on its own line).

    // § 5.2 rules 10–12: JSON keywords
    match trimmed {
        "null" => return Ok(ValueStart::Null),
        "true" => return Ok(ValueStart::Bool(true)),
        "false" => return Ok(ValueStart::Bool(false)),
        _ => {}
    }

    // § 5.2 rules 13–14 exception: a redundant leading zero is never a
    // number. Checked before both rules because the same digit run leads
    // an integer body and a float's integer part, and checked before the
    // `strict` comparisons below because nothing is lost here — `01234`
    // simply IS the String the author wrote, in both entry points.
    if has_redundant_leading_zero(trimmed) {
        return Ok(ValueStart::Scalar(trimmed.into()));
    }

    // § 5.2 rule 13: integer literal (§ 3.6)
    // Fast path: plain ASCII decimal (most common in configs — ports,
    // counters, etc.). No sign, underscore, or base prefix. The input
    // is already canonical, so skip itoa formatting entirely.
    if let Some(_val) = fast_plain_decimal_i64(trimmed) {
        return Ok(ValueStart::Integer(trimmed.into()));
    }
    // General path: prefixed, signed, or underscored literals.
    if let Some(val) = try_parse_integer(trimmed) {
        let mut buf = itoa::Buffer::new();
        let canonical = buf.format(val);
        if strict && canonical != trimmed {
            return Err(lossy_scalar(trimmed, canonical, line_num, trimmed_span));
        }
        return Ok(ValueStart::Integer(canonical.into()));
    }

    // § 5.2 rule 14: float literal (§ 3.6)
    if is_float_literal(trimmed) {
        if let Some(val) = parse_float_value(trimmed) {
            let mut buf = ryu::Buffer::new();
            let canonical = buf.format(val);
            if strict {
                let rendered = crate::render::canonical::canonical_float(canonical);
                if rendered != trimmed {
                    return Err(lossy_scalar(trimmed, &rendered, line_num, trimmed_span));
                }
                // Strict acceptance still stores the same Ryu form as lax parse().
                return Ok(ValueStart::Float(canonical.into()));
            }
            // If ryu reproduces the input, the original slice is already
            // canonical — skip the Scalar heap allocation.
            if canonical == trimmed {
                return Ok(ValueStart::Float(trimmed.into()));
            }
            return Ok(ValueStart::Float(canonical.into()));
        }
    }

    // § 5.2 rule 15: String
    Ok(ValueStart::Scalar(trimmed.into()))
}

/// § 5.2 rules 6–9 for a non-empty `{`/`[`-prefixed body: one shared
/// closer scan decides between the closed shape (rule 6/7 — parse per
/// § 5.8), a closer followed by content or an internal defect (rule 8 —
/// `MalformedInlineCompound`), and no closer at all (rule 9 —
/// `UnterminatedInlineCompound`), with `BadEscapeSequence` taking
/// precedence per the rules-6–9 preamble.
fn dispatch_inline_compound(
    trimmed: &str,
    open: u8,
    close: u8,
    line_num: usize,
    span: Span,
    strict: bool,
) -> Result<ValueStart, Error> {
    let mut bounds_pairs = Vec::new();
    let source_start = span.end.saturating_sub(trimmed.len() as u32);
    match inline::scan_inline_closer_with_bounds(
        trimmed,
        open,
        close,
        line_num,
        span,
        &mut bounds_pairs,
    ) {
        inline::InlineCloserScan::BadEscape(err) => Err(err),
        inline::InlineCloserScan::NotFound => {
            Err(Error::Structured(ErrorKind::UnterminatedInlineCompound {
                line: line_num as u32,
                span,
            }))
        }
        inline::InlineCloserScan::Found(idx) if idx == trimmed.len() - 1 => {
            let bounds = inline::InlineBounds::over_at(trimmed, source_start, &bounds_pairs);
            let value = if open == b'{' {
                inline::parse_inline_object(trimmed, line_num, span, strict, bounds)?
            } else {
                inline::parse_inline_array(trimmed, line_num, span, strict, bounds)?
            };
            Ok(ValueStart::InlineValue(value))
        }
        inline::InlineCloserScan::Found(_) => {
            Err(inline::malformed_closer_not_at_end(line_num, span))
        }
    }
}

/// Build the strict-mode error for a scalar whose lexical form differs
/// from the canonical form of the inferred number.
pub(crate) fn lossy_scalar(body: &str, canonical: &str, line_num: usize, span: Span) -> Error {
    Error::Structured(ErrorKind::LossyScalar {
        line: line_num as u32,
        body: body.to_string(),
        canonical: canonical.to_string(),
        span,
    })
}

// ---------------------------------------------------------------------------
// § 3.6 Integer Literal Grammar
//
// integer  ::= sign? ( hex | oct | bin | dec )
// sign     ::= "+" | "-"
// hex      ::= "0x" hex_digit (("_")? hex_digit)*
// oct      ::= "0o" oct_digit (("_")? oct_digit)*
// bin      ::= "0b" bin_digit (("_")? bin_digit)*
// dec      ::= dec_digit (("_")? dec_digit)*
//
// Underscore rules: allowed between two consecutive digits only.
// No leading `_`, no trailing `_`, no double `__`, no `_` right
// after the base prefix.
// ---------------------------------------------------------------------------

/// § 5.2 rules 13–14: does `s` carry a **redundant leading zero** — a
/// base-10 digit run whose first digit is `0` while at least one further
/// digit follows, with or without a sign and ignoring underscore
/// separators (`01234`, `-045`, `00`, `0_7`)?
///
/// Such a body is never Integer and never Float; § 5.2 routes it to
/// rule 15 so the digits survive exactly as written. Inferring `1234`
/// from `01234` would destroy the difference between the identifier and
/// the quantity, and nothing downstream can restore it.
///
/// NOT redundant, and deliberately so:
/// * `0x1A` / `0o755` / `0b1010` — the `0` belongs to the base prefix.
/// * `0` — no further digit follows.
/// * `0.5` / `0e3` — the integer part is exactly `0`; the next byte is
///   `.` or `e`, not another digit.
///
/// This is a § 5.2 classification rule, not a § 3.6 grammar rule: the
/// grammar still MATCHES `01234` as an integer literal, which is why
/// `matches_integer_grammar` is left alone and the canonical writer
/// keeps forcing `::` on such a String.
pub(crate) fn has_redundant_leading_zero(s: &str) -> bool {
    let bytes = s.as_bytes();
    let start = match bytes.first() {
        Some(&b'+') | Some(&b'-') => 1,
        Some(_) => 0,
        None => return false,
    };
    if bytes.get(start) != Some(&b'0') {
        return false;
    }
    matches!(bytes.get(start + 1), Some(&b) if b.is_ascii_digit() || b == b'_')
}

/// Try to parse `s` as a § 3.6 integer literal. Returns `Some(i64)` on
/// success, `None` if the grammar doesn't match or the value overflows i64.
pub(crate) fn try_parse_integer(s: &str) -> Option<i64> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut i = 0;
    let negative = if bytes[i] == b'-' {
        i += 1;
        true
    } else if bytes[i] == b'+' {
        i += 1;
        false
    } else {
        false
    };
    if i >= bytes.len() {
        return None; // sign only
    }

    // Check for base prefix. § 3.6 spells the prefixes lowercase only
    // and § 5.2 rule 13 matches numeric literals case-sensitively, so
    // `0X1A` / `0O17` / `0B101` must fall through to the decimal scan
    // (which rejects them) and on to String.
    if bytes[i] == b'0' && i + 1 < bytes.len() {
        match bytes[i + 1] {
            b'x' => return parse_prefixed_int(&bytes[i + 2..], 16, negative),
            b'o' => return parse_prefixed_int(&bytes[i + 2..], 8, negative),
            b'b' => return parse_prefixed_int(&bytes[i + 2..], 2, negative),
            _ => {}
        }
    }

    // Decimal
    parse_decimal_int(&bytes[i..], negative)
}

/// Parse digits after the base prefix (e.g. after `0x`). Returns None if
/// the digit sequence is invalid or the value overflows i64.
fn parse_prefixed_int(digits: &[u8], radix: u32, negative: bool) -> Option<i64> {
    if digits.is_empty() {
        return None; // e.g. just "0x"
    }
    // First byte must be a valid digit (not underscore)
    if !is_digit_for_radix(digits[0], radix) {
        return None;
    }

    let mut val: u64 = 0;
    let mut prev_was_underscore = false;
    for &b in digits {
        if b == b'_' {
            if prev_was_underscore {
                return None; // double underscore
            }
            prev_was_underscore = true;
            continue;
        }
        prev_was_underscore = false;
        let d = digit_value(b, radix)?;
        val = val.checked_mul(radix as u64)?.checked_add(d as u64)?;
    }
    // Trailing underscore
    if prev_was_underscore {
        return None;
    }

    if negative {
        // -val must fit in i64; i64::MIN has magnitude (i64::MAX as u64) + 1
        let min_mag = (i64::MAX as u64) + 1;
        if val > min_mag {
            return None;
        }
        if val == 0 {
            Some(0) // -0 → 0
        } else if val == min_mag {
            Some(i64::MIN)
        } else {
            Some(-(val as i64))
        }
    } else {
        if val > i64::MAX as u64 {
            return None;
        }
        Some(val as i64)
    }
}

fn parse_decimal_int(digits: &[u8], negative: bool) -> Option<i64> {
    if digits.is_empty() {
        return None;
    }
    // First byte must be a digit
    if !digits[0].is_ascii_digit() {
        return None;
    }

    let mut val: u64 = 0;
    let mut prev_was_underscore = false;
    let mut count = 0;
    for &b in digits {
        if b == b'_' {
            if prev_was_underscore || count == 0 {
                return None;
            }
            prev_was_underscore = true;
            continue;
        }
        if !b.is_ascii_digit() {
            return None; // non-digit, non-underscore → not a match
        }
        prev_was_underscore = false;
        let d = (b - b'0') as u64;
        val = val.checked_mul(10)?.checked_add(d)?;
        count += 1;
    }
    if prev_was_underscore || count == 0 {
        return None;
    }

    if negative {
        // i64::MIN magnitude is (i64::MAX as u64) + 1
        let min_mag = (i64::MAX as u64) + 1;
        if val > min_mag {
            return None;
        }
        if val == 0 {
            Some(0)
        } else if val == min_mag {
            Some(i64::MIN)
        } else {
            Some(-(val as i64))
        }
    } else {
        if val > i64::MAX as u64 {
            return None;
        }
        Some(val as i64)
    }
}

fn is_digit_for_radix(b: u8, radix: u32) -> bool {
    digit_value(b, radix).is_some()
}

fn digit_value(b: u8, radix: u32) -> Option<u32> {
    let v = match b {
        b'0'..=b'9' => (b - b'0') as u32,
        b'a'..=b'f' => (b - b'a') as u32 + 10,
        b'A'..=b'F' => (b - b'A') as u32 + 10,
        _ => return None,
    };
    if v < radix {
        Some(v)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// § 3.6 Float Literal Grammar
//
// float      ::= sign? dec_part "." dec_part exponent?
//              | sign? dec_part exponent
// dec_part   ::= dec_digit (("_")? dec_digit)*
// exponent   ::= ("e" | "E") sign? dec_part
//
// The first alternative requires a decimal point with digits on both sides.
// The second requires an exponent (no decimal point).
// Pure digits with no `.` and no exponent → integer, not float.
// ---------------------------------------------------------------------------

/// Check if `s` matches the § 3.6 float literal grammar.
pub(crate) fn is_float_literal(s: &str) -> bool {
    let bytes = s.as_bytes();
    // Fast reject: a float literal MUST start with a digit, '+', or '-'.
    // Strings like "host.example" skip the full grammar scan.
    if bytes.is_empty() {
        return false;
    }
    let first = bytes[0];
    if !first.is_ascii_digit() && first != b'+' && first != b'-' {
        return false;
    }
    // Fast reject: a float literal MUST contain `.` or `e`/`E`.
    // Plain digit strings are integers, not floats. memchr3 collapses
    // three separate `contains` scans into one SIMD pass.
    if memchr3(b'.', b'e', b'E', bytes).is_none() {
        return false;
    }
    let mut i = 0;
    if i >= bytes.len() {
        return false;
    }
    // Optional sign
    if bytes[i] == b'+' || bytes[i] == b'-' {
        i += 1;
    }
    // Integer part: at least one digit
    let (new_i, ok) = scan_dec_part(bytes, i);
    if !ok {
        return false;
    }
    i = new_i;

    if i < bytes.len() && bytes[i] == b'.' {
        // First alternative: decimal point required, digits on both sides
        i += 1;
        let (new_i, ok) = scan_dec_part(bytes, i);
        if !ok {
            return false; // no digits after dot
        }
        i = new_i;
        // Optional exponent
        if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
            let (new_i, ok) = scan_exponent(bytes, i);
            if !ok {
                return false;
            }
            i = new_i;
        }
        return i == bytes.len();
    }

    // Second alternative: exponent required (no decimal point)
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let (new_i, ok) = scan_exponent(bytes, i);
        if !ok {
            return false;
        }
        i = new_i;
        return i == bytes.len();
    }

    // No dot, no exponent → not a float
    false
}

/// Scan a `dec_part`: one-or-more decimal digits with optional underscore
/// separators between consecutive digits.
fn scan_dec_part(bytes: &[u8], mut i: usize) -> (usize, bool) {
    if i >= bytes.len() || !bytes[i].is_ascii_digit() {
        return (i, false);
    }
    i += 1;
    let mut prev_was_underscore = false;
    while i < bytes.len() {
        if bytes[i] == b'_' {
            if prev_was_underscore {
                return (i, false); // double underscore
            }
            prev_was_underscore = true;
            i += 1;
            continue;
        }
        if bytes[i].is_ascii_digit() {
            prev_was_underscore = false;
            i += 1;
            continue;
        }
        break;
    }
    if prev_was_underscore {
        return (i, false); // trailing underscore
    }
    (i, true)
}

/// Scan an exponent: `[eE] sign? dec_part`.
fn scan_exponent(bytes: &[u8], mut i: usize) -> (usize, bool) {
    if i >= bytes.len() || (bytes[i] != b'e' && bytes[i] != b'E') {
        return (i, false);
    }
    i += 1; // skip 'e'/'E'
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    scan_dec_part(bytes, i)
}

/// Fast-path check: plain ASCII decimal integer (no sign, underscore, or
/// base prefix) that fits in i64. Returns `Some(val)` if `s` is a canonical
/// decimal integer, `None` otherwise. The caller can use the original `s`
/// directly as the canonical string, avoiding itoa formatting.
#[inline]
pub(in crate::document::parser) fn fast_plain_decimal_i64(s: &str) -> Option<i64> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let first = bytes[0];
    // Leading zero is only valid for "0" itself.
    if first == b'0' {
        return if bytes.len() == 1 { Some(0) } else { None };
    }
    if !(b'1'..=b'9').contains(&first) {
        return None;
    }
    let mut acc: i64 = (first - b'0') as i64;
    for &b in &bytes[1..] {
        let d = b.wrapping_sub(b'0');
        if d > 9 {
            return None;
        }
        acc = acc.checked_mul(10)?.checked_add(d as i64)?;
    }
    Some(acc)
}

/// Parse a float literal that has already been validated by `is_float_literal`
/// into an `f64`. Returns `None` on overflow / NaN / infinity.
fn parse_float_value(s: &str) -> Option<f64> {
    // Skip String allocation when there are no underscores
    if !s.as_bytes().contains(&b'_') {
        let val: f64 = s.parse().ok()?;
        if val.is_nan() || val.is_infinite() {
            return None;
        }
        return Some(val);
    }
    let cleaned: String = s.chars().filter(|&c| c != '_').collect();
    let val: f64 = cleaned.parse().ok()?;
    if val.is_nan() || val.is_infinite() {
        return None; // overflow → falls through to String
    }
    Some(val)
}

// ---------------------------------------------------------------------------
// Public helpers for render/helpers.rs and ser/text_serializer.rs
// ---------------------------------------------------------------------------

/// Check if a string matches the § 3.6 integer literal grammar. Used by
/// the renderer to decide when `::` is needed. This checks the grammar
/// syntactically — the value may overflow i64 and still match.
///
/// This is the syntax scan alone, deliberately. It used to try
/// `try_parse_integer(s).is_some()` first and fall back to the scan, but
/// that branch was dead weight on the writers' hot path: it accumulates
/// the value with `checked_mul`/`checked_add` and then throws it away,
/// and its success already implies the scan would pass. The implication
/// holds by construction — `parse_decimal_int` / `parse_prefixed_int`
/// return `Some` only when the first byte is a digit and every later byte
/// is a digit or a single non-trailing `_`, which is exactly what
/// `check_decimal_digits` / `check_prefixed_digits` require — so the
/// scan is a strict superset (it also admits the overflowing values this
/// predicate is documented to match). Locked by
/// `parse_success_implies_grammar_match` in the parser tests.
pub fn matches_integer_grammar(s: &str) -> bool {
    matches_integer_grammar_syntax(s)
}

/// Check if `s` matches the § 3.6 integer literal grammar syntactically,
/// without requiring the value to fit in i64.
fn matches_integer_grammar_syntax(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return false;
    }
    let mut i = 0;
    if bytes[i] == b'+' || bytes[i] == b'-' {
        i += 1;
    }
    if i >= bytes.len() {
        return false;
    }
    // Check for base prefix — lowercase only, mirroring `try_parse_integer`
    // above: the writer must not force `::` onto a String like `0X1A`,
    // because a bare `0X1A` re-parses as that same String.
    if bytes[i] == b'0' && i + 1 < bytes.len() {
        match bytes[i + 1] {
            b'x' => return check_prefixed_digits(&bytes[i + 2..], 16),
            b'o' => return check_prefixed_digits(&bytes[i + 2..], 8),
            b'b' => return check_prefixed_digits(&bytes[i + 2..], 2),
            _ => {}
        }
    }
    // Decimal
    check_decimal_digits(&bytes[i..])
}

fn check_prefixed_digits(digits: &[u8], radix: u32) -> bool {
    if digits.is_empty() {
        return false;
    }
    if !is_digit_for_radix(digits[0], radix) {
        return false;
    }
    let mut prev_underscore = false;
    for &b in &digits[1..] {
        if b == b'_' {
            if prev_underscore {
                return false;
            }
            prev_underscore = true;
            continue;
        }
        prev_underscore = false;
        if !is_digit_for_radix(b, radix) {
            return false;
        }
    }
    !prev_underscore
}

fn check_decimal_digits(digits: &[u8]) -> bool {
    if digits.is_empty() || !digits[0].is_ascii_digit() {
        return false;
    }
    let mut prev_underscore = false;
    for &b in &digits[1..] {
        if b == b'_' {
            if prev_underscore {
                return false;
            }
            prev_underscore = true;
            continue;
        }
        prev_underscore = false;
        if !b.is_ascii_digit() {
            return false;
        }
    }
    !prev_underscore
}

/// Check if a string matches the § 3.6 float literal grammar. Used by
/// the renderer to decide when `::` is needed.
pub fn matches_float_grammar(s: &str) -> bool {
    is_float_literal(s)
}

/// Check if the trimmed line looks like a pair shape (has a `:` with a
/// non-empty key before it and whitespace/EOL after it, or a `::` raw
/// marker).
///
/// Spec 0.6.0 § 5.3 — the separator is the first UNescaped `:` (§ 4's
/// separator-scanning rule). [`crate::parser::inline::find_unescaped_colon`] returns `None` for
/// an unterminated quoted segment, so a quote-swallowed first line falls
/// through to the Array root per § 5.0.1 rules 6/7 — intended
/// (spec 0.7 § 5.3.3).
///
/// This is the single phase-1 pair-candidate test shared by the two
/// parsers' root-kind detection (§ 5.0.1 rule 6) and — via
/// [`crate::render::helpers::bare_item_is_pair_candidate`] — by the
/// writers' Array-root first-item safeguard (spec 0.7 § 5.9.6).
pub(crate) fn is_pair_shape(trimmed: &str) -> bool {
    use crate::parser::inline::find_unescaped_colon;

    let Some(colon_idx) = find_unescaped_colon(trimmed) else {
        return false;
    };
    // Empty prefix before `:` → array-item shape
    // Pre-split line: LF/CR cannot occur; full class for exact trim
    // parity (see handle_line / classify_value_start above).
    let key_part = trimmed[..colon_idx].trim_end_matches(is_ktav_whitespace);
    if key_part.is_empty() {
        return false;
    }
    let after = &trimmed[colon_idx + 1..];
    // `key::` (raw marker) → pair shape (even glued)
    if after.starts_with(':') {
        return true;
    }
    // Plain `key: ` separator — body must start with whitespace (§ 3.3's
    // full set, per § 4 `<sep-end> ::= 1*ws | &line-end`, not just SPACE/TAB)
    // or be empty. Anything else (e.g. `http://...`) means the `:` is part
    // of a value and there's no real pair.
    after.is_empty() || after.starts_with(is_ktav_whitespace)
}

#[cfg(test)]
mod numeric_boundaries {
    use super::*;

    #[test]
    fn integer_grammar_is_distinct_from_range() {
        for token in [
            "", "+", "-", "_0", "0x", "0b2", "0x0g", "0o78", "0x1__2", "1__2", "9_", "0b1_", "1雪",
        ] {
            assert!(!matches_integer_grammar(token), "{token}");
            assert_eq!(try_parse_integer(token), None, "{token}");
        }
        for (token, expected) in [
            ("-0x0", Some(0)),
            ("-0b0_0", Some(0)),
            ("-0o0", Some(0)),
            ("0x7fff_ffff_ffff_ffff", Some(i64::MAX)),
            ("-0x8000_0000_0000_0000", Some(i64::MIN)),
            ("-0x8000_0000_0000_0001", None),
            ("9223372036854775808", None),
        ] {
            assert!(matches_integer_grammar(token), "{token}");
            assert_eq!(try_parse_integer(token), expected, "{token}");
        }
        assert_eq!(parse_decimal_int(b"", false), None);
        assert!(!check_decimal_digits(b""));
    }

    #[test]
    fn fraction_and_exponent_require_complete_digit_runs() {
        for token in [
            "+.5", "-e2", "1__2.0", "1_.0", "1.0_", "1.0__1", "1.0e", "1.0e-", "1E_3", "2e1_",
            "2e1__0", "2xE3", "1.0x", "1e3.0",
        ] {
            assert!(!is_float_literal(token), "{token}");
        }
        assert_eq!(scan_exponent(b"", 0), (0, false));
        assert_eq!(scan_exponent(b"1x", 1), (1, false));
        for token in ["1E+3", "-1_0.0_1e-0_2", "+1.0E0", "1e400", "1_0e4_00"] {
            assert!(is_float_literal(token), "{token}");
        }
        for token in ["NaN", "1e400", "1_0e4_00", "N_aN", "x.y"] {
            assert!(parse_float_value(token).is_none(), "{token}");
        }
    }
}
