use super::*;

#[test]
fn expanded_siblings_decode_raw_and_compact_bodies() {
    let value = Value::String("one\ntwo".into());
    for (pair, moved) in [
        (r"raw:: x\,y", "raw:: x,y"),
        (r"raw::x\,y", "raw:: x,y"),
        ("num:1", "num: 1"),
        (r"flag:\u0074rue", "flag:: true"),
    ] {
        let src = format!("cfg: {{{pair}, k: old,}}");
        let out = apply(&src, &["cfg", "k"], &value).unwrap();
        assert_eq!(
            out,
            format!("cfg: {{\n    {moved}\n    k: ((\none\ntwo\n    ))\n}}"),
            "{pair}"
        );
    }
}

#[test]
fn block_item_replacement_respects_root_dispatch() {
    for (text, expected) in [
        ("a: b", ":: a: b"),
        ("\u{feff}x", ":: \u{feff}x"),
        ("plain", "plain"),
        ("true", ":: true"),
    ] {
        let value = Value::String(text.into());
        let src = "((\nold\n))\ntail";
        assert_eq!(
            apply(src, &["0"], &value).unwrap(),
            format!("{expected}\ntail")
        );
        let item = if text == "true" { ":: true" } else { text };
        assert_eq!(
            apply("[\n(\nold\n)\n]", &["0"], &value).unwrap(),
            format!("[\n{item}\n]")
        );
    }
}

#[test]
fn raw_insert_and_edge_whitespace_round_trip() {
    for text in ["true", "1", "null", "((", "[]"] {
        let value = Value::String(text.into());
        assert_eq!(
            insert_apply("", &["k"], &value).unwrap(),
            format!("k:: {text}")
        );
    }
    for text in [" leading", "tail\t", "\u{3000}x"] {
        let value = Value::String(text.into());
        let out = apply("k: old", &["k"], &value).unwrap();
        assert_eq!(out, format!("k: ((\n{text}\n))"));
    }
    assert!(matches!(
        apply("k: old", &["k"], &Value::String("x\ry".into())),
        Err(EditError::Unsupported { .. })
    ));
    assert!(matches!(parse_index(""), Err(EditError::NotFound)));
    assert_eq!(detect_eol("\nkey", 4), "\n");
    assert_eq!(remove_apply("\nkey: 1", &["key"]).unwrap(), "");
}

#[test]
fn nested_replacements_force_layout_or_reject_excess_depth() {
    let nested = crate::parse(r"{a: [first\nsecond, plain, ()]}").unwrap();
    let out = apply("cfg: {k: old}", &["cfg", "k"], &nested).unwrap();
    assert!(out.starts_with("cfg: {\n"), "{out:?}");
    assert_eq!(
        crate::parse(&out).unwrap().as_object().unwrap()["cfg"]
            .as_object()
            .unwrap()["k"],
        nested
    );
    let mut value = Value::Null;
    for _ in 0..crate::parser::inline::MAX_INLINE_DEPTH {
        value = Value::Array(vec![value]);
    }
    assert!(!layout::requires_block_for(&value).unwrap());
    let body = inline_compound_body(&value, 0).unwrap();
    assert_eq!(crate::parse(&body).unwrap(), value);
    let too_deep = Value::Array(vec![value]);
    assert!(matches!(
        layout::requires_block_for(&too_deep),
        Err(EditError::Unsupported { .. })
    ));
    assert!(matches!(
        inline_compound_body(&too_deep, 0),
        Err(EditError::Unsupported { .. })
    ));
}

#[test]
fn invalid_input_and_failed_verification_never_produce_a_patch() {
    let src = "a: 1\na: 2";
    for result in [
        apply(src, &["a"], &Value::Null),
        insert_apply(src, &["b"], &Value::Null),
        remove_apply(src, &["a"]),
        rename_apply(src, &["a"], "b"),
    ] {
        assert!(
            matches!(result, Err(EditError::Unsupported {reason}) if reason.contains("source text does not parse"))
        );
    }
    let expected = crate::parse("a: 1\nb: 2").unwrap();
    assert!(
        matches!(ops::verify(src, &expected), Err(EditError::Unsupported {reason}) if reason.contains("invalid document"))
    );
    assert!(
        matches!(ops::verify("b: 2\na: 1", &expected), Err(EditError::Unsupported {reason}) if reason.contains("semantic mismatch"))
    );
    let invalid = Value::Array(vec![Value::String("a\rb".into())]);
    assert!(
        matches!(apply("k: old", &["k"], &invalid), Err(EditError::Unsupported {reason}) if reason.contains("not representable"))
    );
}

#[test]
fn multiple_data_ranges_do_not_hide_real_comments() {
    let body = "a: {\n    x: ((\n## x\n    ))\n    y: (\n        ## y\n    )\n}";
    let empty = Value::Object(Default::default());
    let out = apply(body, &["a"], &empty).unwrap();
    assert_eq!(crate::parse(&out).unwrap(), crate::parse("a: {}").unwrap());
    for marker in ["    x:", "    y:", "}"] {
        let doc = body.replace(marker, &format!("  ## keep\n{marker}"));
        for result in [apply(&doc, &["a"], &empty), remove_apply(&doc, &["a"])] {
            assert!(
                matches!(result, Err(EditError::Unsupported {reason}) if reason.contains("comment"))
            );
        }
    }
}

#[test]
fn layout_rejects_inconsistent_ranges_before_slicing() {
    let source = "{k: 1}";
    let root = tree::build(source).unwrap();
    for (candidate, splice) in [("{k:", (4, 5, 1)), (source, (4, 5, usize::MAX))] {
        let result = layout::adjust(
            source,
            candidate.to_owned(),
            &root,
            &["k"],
            &Value::Null,
            false,
            splice,
        );
        assert!(
            matches!(result, Err(EditError::Unsupported { reason }) if reason.contains("layout"))
        );
    }
    let doc = "k: 1";
    let scalar = tree::build(doc).unwrap();
    assert!(matches!(
        ops::node_at(&scalar, &["k", "missing"]),
        Err(EditError::NotFound)
    ));
    let mut value = crate::parse(doc).unwrap();
    assert!(matches!(
        ops::value_at(&mut value, &["k", "missing"]),
        Err(EditError::NotFound)
    ));
}
