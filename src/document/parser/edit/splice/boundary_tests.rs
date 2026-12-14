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
