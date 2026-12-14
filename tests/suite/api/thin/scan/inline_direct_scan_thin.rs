//! Regression tests for the A2 step-2 direct inline-compound scanner
//! (`thin/inline_emit.rs`): keyed inline compounds are scanned straight
//! into a reusable staging `Vec<Event>` before dotted-key
//! reconciliation and path registration, preserving error precedence;
//! child paths then register via `register_inline_child_paths` and the
//! staged events flush after the synthetic prefix events.

use ktav::error::{ConflictKind, ErrorKind};
use ktav::thin::{parse_events, ParseEvent};
use ktav::Error;

#[derive(Debug, PartialEq)]
enum Ev {
    Null,
    Bool(bool),
    Integer(String),
    Float(String),
    Str(String),
    Key(String),
    BeginObject,
    EndObject,
    BeginArray,
    EndArray,
}

fn collect(src: &str) -> Result<Vec<Ev>, Error> {
    let mut out = Vec::new();
    parse_events(src, |e| {
        out.push(match e {
            ParseEvent::Null => Ev::Null,
            ParseEvent::Bool(b) => Ev::Bool(b),
            ParseEvent::Integer(s) => Ev::Integer(s.to_string()),
            ParseEvent::Float(s) => Ev::Float(s.to_string()),
            ParseEvent::Str(s) => Ev::Str(s.to_string()),
            ParseEvent::Key(s) => Ev::Key(s.to_string()),
            ParseEvent::BeginObject => Ev::BeginObject,
            ParseEvent::EndObject => Ev::EndObject,
            ParseEvent::BeginArray => Ev::BeginArray,
            ParseEvent::EndArray => Ev::EndArray,
            _ => unreachable!(),
        });
    })?;
    Ok(out)
}

/// Thin-vs-owned category parity: both parsers must agree on the error
/// category (`code_name`) for `src`.
fn code_name(src: &str, via_thin: &str) {
    let thin = collect(src).unwrap_err();
    let owned = ktav::parse(src).unwrap_err();
    let (tk, ok) = match (&thin, &owned) {
        (Error::Structured(t), Error::Structured(o)) => (t.code_name(), o.code_name()),
        _ => panic!("expected structured errors"),
    };
    assert_eq!(tk, ok, "thin vs owned category mismatch for {src:?}");
    assert_eq!(tk, via_thin);
}

#[test]
fn inline_event_stream_shape() {
    assert_eq!(
        collect("a: {x: 1, y: [2, 3], z:: w}\n").unwrap(),
        vec![
            Ev::BeginObject,
            Ev::Key("a".into()),
            Ev::BeginObject,
            Ev::Key("x".into()),
            Ev::Integer("1".into()),
            Ev::Key("y".into()),
            Ev::BeginArray,
            Ev::Integer("2".into()),
            Ev::Integer("3".into()),
            Ev::EndArray,
            Ev::Key("z".into()),
            Ev::Str("w".into()),
            Ev::EndObject,
            Ev::EndObject,
        ]
    );
}

#[test]
fn inline_dotted_keys_merge_into_one_subtree() {
    assert_eq!(
        collect("a: {b.c: 1, b.d: 2}\n").unwrap(),
        vec![
            Ev::BeginObject,
            Ev::Key("a".into()),
            Ev::BeginObject,
            Ev::Key("b".into()),
            Ev::BeginObject,
            Ev::Key("c".into()),
            Ev::Integer("1".into()),
            Ev::Key("d".into()),
            Ev::Integer("2".into()),
            Ev::EndObject,
            Ev::EndObject,
            Ev::EndObject,
        ]
    );
}

#[test]
fn inline_children_visible_to_dotted_reentry_duplicate() {
    let err = collect("a: {x: 1}\na.x: 2\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::DuplicateKey { line, key, .. }) => {
            assert_eq!(line, 2);
            assert_eq!(key, "a.x");
        }
        other => panic!("expected DuplicateKey, got {other:?}"),
    }
    code_name("a: {x: 1}\na.x: 2\n", "DuplicateKey");
}

#[test]
fn inline_children_block_deeper_dotted_descent() {
    let err = collect("a: {x: 1}\na.x.y: 2\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::KeyPathConflict { path, kind, .. }) => {
            assert_eq!(kind, ConflictKind::BlockedByValue);
            assert_eq!(path, "a.x.y");
        }
        other => panic!("expected KeyPathConflict, got {other:?}"),
    }
    code_name("a: {x: 1}\na.x.y: 2\n", "KeyPathConflict");
}

#[test]
fn inline_registered_object_insert_dotted_parity() {
    let err = collect("a: {b.c: 1}\na.b: 2\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::DuplicateKey { key, .. }) => {
            assert_eq!(key, "a.b");
        }
        other => panic!("expected DuplicateKey, got {other:?}"),
    }
    code_name("a: {b.c: 1}\na.b: 2\n", "DuplicateKey");
}

#[test]
fn array_leaf_blocks_descent() {
    // Arrays are leaves: inline array items register no interior paths,
    // so descending into `l` from outside is BlockedByValue.
    let err = collect("l: [{x: 1}]\nl.x: 2\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::KeyPathConflict { path, kind, .. }) => {
            assert_eq!(kind, ConflictKind::BlockedByValue);
            assert_eq!(path, "l.x");
        }
        other => panic!("expected KeyPathConflict, got {other:?}"),
    }
    code_name("l: [{x: 1}]\nl.x: 2\n", "KeyPathConflict");
}

#[test]
fn inline_internal_duplicate_beats_outer_conflict() {
    // The outer key `a` conflicts (Object-onto-Leaf) AND the inline body
    // has an internal duplicate — the INLINE-INTERNAL duplicate wins
    // because the scan completes before registration.
    let err = collect("a: 1\na: {x: 1, x: 2}\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::DuplicateKey { key, .. }) => {
            assert_eq!(key, "x");
        }
        other => panic!("expected DuplicateKey, got {other:?}"),
    }
    code_name("a: 1\na: {x: 1, x: 2}\n", "DuplicateKey");
}

#[test]
fn inline_internal_duplicate_beats_reconcile_empty_key() {
    // Inline-internal precedence over the dotted-key `a..b` EmptyKey
    // that reconciliation would raise.
    let err = collect("a..b: {x: 1, x: 2}\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::DuplicateKey { key, .. }) => {
            assert_eq!(key, "x");
        }
        other => panic!("expected DuplicateKey, got {other:?}"),
    }
    code_name("a..b: {x: 1, x: 2}\n", "DuplicateKey");
}

#[test]
fn reconcile_empty_key_after_valid_inline() {
    let err = collect("a..b: {x: 1}\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::EmptyKey { .. }) => {}
        other => panic!("expected EmptyKey, got {other:?}"),
    }
    code_name("a..b: {x: 1}\n", "EmptyKey");
}

#[test]
fn inline_internal_outcome_table() {
    // Descending through leaf `b` inside the inline object.
    let err = collect("a: {b: 1, b.c: 2}\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::KeyPathConflict { kind, path, .. }) => {
            assert_eq!(kind, ConflictKind::BlockedByValue);
            assert_eq!(path, "b.c");
        }
        other => panic!("expected KeyPathConflict, got {other:?}"),
    }
    code_name("a: {b: 1, b.c: 2}\n", "KeyPathConflict");

    let err = collect("a: {b.c: 1, b: 2}\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::KeyPathConflict { kind, path, .. }) => {
            assert_eq!(
                kind,
                ConflictKind::Overwrite {
                    existing: "object",
                    new_kind: "integer",
                }
            );
            assert_eq!(path, "b");
        }
        other => panic!("expected KeyPathConflict, got {other:?}"),
    }
    code_name("a: {b.c: 1, b: 2}\n", "KeyPathConflict");

    let err = collect("a: {b: {c: 1}, b: 2}\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::KeyPathConflict { kind, path, .. }) => {
            assert_eq!(
                kind,
                ConflictKind::Overwrite {
                    existing: "object",
                    new_kind: "integer",
                }
            );
            assert_eq!(path, "b");
        }
        other => panic!("expected KeyPathConflict, got {other:?}"),
    }
    code_name("a: {b: {c: 1}, b: 2}\n", "KeyPathConflict");

    // Object onto object is the DuplicateKey arm.
    let err = collect("a: {b: {c: 1}, b: {d: 2}}\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::DuplicateKey { key, .. }) => {
            assert_eq!(key, "b");
        }
        other => panic!("expected DuplicateKey, got {other:?}"),
    }
    code_name("a: {b: {c: 1}, b: {d: 2}}\n", "DuplicateKey");

    let evs = collect("a: {b: {c: 1}, b.d: 2}\n").unwrap();
    assert!(evs.windows(6).any(|w| w
        == [
            Ev::Key("b".into()),
            Ev::BeginObject,
            Ev::Key("c".into()),
            Ev::Integer("1".into()),
            Ev::Key("d".into()),
            Ev::Integer("2".into()),
        ]));
}

#[test]
fn inline_root_stream_and_orphan() {
    assert_eq!(
        collect("{x: 1}\n").unwrap(),
        vec![
            Ev::BeginObject,
            Ev::Key("x".into()),
            Ev::Integer("1".into()),
            Ev::EndObject,
        ]
    );
    let err = collect("{x: 1}\ny: 2\n").unwrap_err();
    match err {
        Error::Structured(ErrorKind::OrphanLineAfterTopLevelInline { .. }) => {}
        other => panic!("expected OrphanLineAfterTopLevelInline, got {other:?}"),
    }
    code_name("{x: 1}\ny: 2\n", "OrphanLineAfterTopLevelInline");
}

#[test]
fn quoted_separators_and_escaped_commas_survive_nested_scans() {
    let Some(cases) = crate::edges() else { return };
    for [source, key] in cases.quoted {
        let expected = ktav::parse("\"a,b\": [x\\,y, z]\nkeep: true").unwrap();
        let actual = ktav::parse_strict(&source).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(
            actual.as_object().unwrap()[key.as_str()],
            ktav::Value::Array(vec![
                ktav::Value::String("x,y".into()),
                ktav::Value::String("z".into())
            ])
        );
        collect(&source).unwrap();
        assert_eq!(
            ktav::parse(&ktav::format_str(&source).unwrap()).unwrap(),
            expected
        );
    }
}

#[test]
fn depth_limit_counts_containers_not_scalar_leaves() {
    for shape in ["object", "array", "mixed"] {
        for depth in [0, 1, 2, 127, 128, 129] {
            let mut body = String::from("1");
            let mut path = vec!["k"];
            for level in (0..depth).rev() {
                let object = shape == "object" || (shape == "mixed" && level % 2 == 0);
                body = if object {
                    format!("{{a: {body}}}")
                } else {
                    format!("[{body}]")
                };
                path.insert(1, if object { "a" } else { "0" });
            }
            let src = format!("k: {body}");
            if depth <= 128 {
                let value = ktav::parse(&src).unwrap();
                assert_eq!(ktav::parse_strict(&src).unwrap(), value);
                collect(&src).unwrap();
                let formatted = ktav::format_str(&src).unwrap();
                assert_eq!(ktav::parse(&formatted).unwrap(), value);
                let edited =
                    ktav::edit::edit_value_segments(&src, &path, &ktav::Value::Integer("2".into()))
                        .unwrap();
                assert_eq!(edited, src.replace('1', "2"));
            } else {
                for error in [
                    ktav::parse(&src).unwrap_err(),
                    ktav::parse_strict(&src).unwrap_err(),
                    collect(&src).unwrap_err(),
                    ktav::format_str(&src).unwrap_err(),
                ] {
                    assert!(
                        matches!(error, Error::Structured(ErrorKind::MalformedInlineCompound { ref detail, .. }) if detail == "nesting depth exceeds limit (128)"),
                        "{shape} {depth}: {error:?}"
                    );
                }
                assert!(matches!(
                    ktav::edit::edit_value_segments(&src, &path, &ktav::Value::Null),
                    Err(ktav::edit::EditError::Unsupported { .. })
                ));
            }
        }
    }
}

#[test]
fn deep_inline_matches_owned_error_exactly() {
    let src = format!("k: {}1{}", "{a: ".repeat(129), "}".repeat(129));
    let thin = collect(&src).unwrap_err();
    let owned = ktav::parse(&src).unwrap_err();
    let (t, o) = match (&thin, &owned) {
        (Error::Structured(t), Error::Structured(o)) => (t, o),
        _ => panic!("expected structured errors"),
    };
    assert_eq!(format!("{t:?}"), format!("{o:?}"));
    match t {
        ErrorKind::MalformedInlineCompound { detail, .. } => {
            assert_eq!(detail, "nesting depth exceeds limit (128)");
        }
        other => panic!("expected MalformedInlineCompound, got {other:?}"),
    }
}

#[test]
fn escaped_and_canonical_scalars_borrow_or_alloc_identically() {
    assert_eq!(
        collect("a: {s: \\{x\\}, i: 0x1F, f: 1.50, n: null}\n").unwrap(),
        vec![
            Ev::BeginObject,
            Ev::Key("a".into()),
            Ev::BeginObject,
            Ev::Key("s".into()),
            Ev::Str("{x}".into()),
            Ev::Key("i".into()),
            Ev::Integer("31".into()),
            Ev::Key("f".into()),
            Ev::Float("1.5".into()),
            Ev::Key("n".into()),
            Ev::Null,
            Ev::EndObject,
            Ev::EndObject,
        ]
    );
}

#[test]
fn reopened_inline_key_merges_in_from_str() {
    assert!(collect("a: {x: 1}\na.y: 2\n").is_ok());
    let v: serde_json::Value = ktav::from_str("a: {x: 1}\na.y: 2\n").unwrap();
    assert_eq!(v, serde_json::json!({"a": {"x": 1, "y": 2}}));
}

#[test]
fn quoted_structural_keys_and_escaped_delimiters_agree() {
    for quote in ['"', '\'', '`'] {
        for n in 0..=8 {
            for token in [",", "[", "]", "{", "}"] {
                let key = format!("雪.{token}:😀");
                let slashes = "\\".repeat(n);
                let encoded = format!("{slashes}{}tail", if n % 2 == 1 { token } else { "" });
                let decoded = format!(
                    "{}{}tail",
                    "\\".repeat(n / 2),
                    if n % 2 == 1 { token } else { "" }
                );
                let src = format!("cfg: [{{{quote}{key}{quote}:: {encoded}, keep: true}}]");
                let tree = ktav::parse(&src).unwrap();
                assert_eq!(ktav::parse_strict(&src).unwrap(), tree);
                assert_eq!(ktav::parse(&ktav::format_str(&src).unwrap()).unwrap(), tree);
                assert_eq!(
                    collect(&src).unwrap(),
                    vec![
                        Ev::BeginObject,
                        Ev::Key("cfg".into()),
                        Ev::BeginArray,
                        Ev::BeginObject,
                        Ev::Key(key.clone()),
                        Ev::Str(decoded.clone()),
                        Ev::Key("keep".into()),
                        Ev::Bool(true),
                        Ev::EndObject,
                        Ev::EndArray,
                        Ev::EndObject
                    ]
                );
                let json: serde_json::Value = ktav::from_str(&src).unwrap();
                assert_eq!(json["cfg"][0][&key], decoded);
                let out =
                    ktav::edit::edit_value(&src, "cfg.0.keep", &ktav::Value::Bool(false)).unwrap();
                assert_eq!(out, src.replace("keep: true", "keep: false"));
            }
        }
    }
}

#[test]
fn bad_escape_precedes_missing_closer_at_original_byte_offset() {
    for eol in ["\n", "\r", "\r\n"] {
        for quote in ['"', '\'', '`'] {
            for closed in [false, true] {
                let prefix = format!("\u{feff}## до{eol}  cfg: {{{quote}a,b{quote}: [雪😀");
                let end = if closed { "]}" } else { "" };
                let src = format!("{prefix}{}{end}", r"\t");
                let start = prefix.len() as u32;
                for err in [
                    ktav::parse(&src).unwrap_err(),
                    ktav::parse_strict(&src).unwrap_err(),
                    collect(&src).unwrap_err(),
                    ktav::format_str(&src).unwrap_err(),
                    ktav::from_str::<serde_json::Value>(&src).unwrap_err(),
                ] {
                    assert!(
                        matches!(&err, Error::Structured(ErrorKind::BadEscapeSequence {line:2,span,..}) if span.start == start && span.end == start + 2),
                        "{src:?}: {err:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn integer_edges_distinguish_strings_from_lossy_numbers() {
    for token in [
        "-9223372036854775809",
        "-9223372036854775808",
        "-9223372036854775807",
        "9223372036854775806",
        "9223372036854775807",
        "9223372036854775808",
        "-0",
        "+1",
    ] {
        let src = format!("k: [{token}]");
        let expected = match token.parse::<i64>() {
            Ok(i) => Ev::Integer(i.to_string()),
            Err(_) => Ev::Str(token.into()),
        };
        assert_eq!(collect(&src).unwrap()[3], expected);
        let tree = ktav::parse(&src).unwrap();
        if matches!(token, "-0" | "+1") {
            assert!(ktav::parse_strict(&src).is_err());
        } else {
            assert_eq!(ktav::parse_strict(&src).unwrap(), tree);
        }
    }
}

#[test]
fn empty_leaves_do_not_consume_an_extra_inline_level() {
    for depth in 126..=130 {
        for (open, close) in [("[", "]"), ("{a: ", "}")] {
            for leaf in ["[]", "[\u{a0}]", "{}", "{ }", "[1]", "{x: 1}"] {
                let src = format!("k: {}{leaf}{}", open.repeat(depth), close.repeat(depth));
                let levels = depth + usize::from(leaf.contains('1'));
                if levels <= 128 {
                    let tree = ktav::parse(&src).unwrap();
                    assert_eq!(ktav::parse_strict(&src).unwrap(), tree);
                    assert_eq!(ktav::parse(&ktav::format_str(&src).unwrap()).unwrap(), tree);
                    ktav::from_str::<serde::de::IgnoredAny>(&src).unwrap();
                    let events = collect(&src).unwrap();
                    let (begin, end) = if leaf.starts_with('[') {
                        (Ev::BeginArray, Ev::EndArray)
                    } else {
                        (Ev::BeginObject, Ev::EndObject)
                    };
                    let i = 2 + depth * if open == "[" { 1 } else { 2 };
                    assert_eq!(events[i], begin);
                    assert_eq!(events[events.len() - depth - 2], end);
                } else {
                    let err = ktav::parse(&src).unwrap_err();
                    assert!(
                        matches!(&err, Error::Structured(ErrorKind::MalformedInlineCompound {detail,..}) if detail == "nesting depth exceeds limit (128)")
                    );
                    assert_eq!(collect(&src).unwrap_err().to_string(), err.to_string());
                    assert_eq!(
                        ktav::from_str::<serde::de::IgnoredAny>(&src)
                            .unwrap_err()
                            .to_string(),
                        err.to_string()
                    );
                }
            }
        }
    }
}
