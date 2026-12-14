//! Границы операций 0.9: точный текст, типы и оба представления пути.
use ktav::edit::{
    edit_value, edit_value_segments, insert_value, insert_value_segments, remove_value,
    remove_value_segments, rename_key, rename_key_segments, EditError,
};
use ktav::{parse, Value};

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
    removal("apple", "0", &["0"], "[]");
    removal("apple\npear", "0", &["0"], "pear");
    removal("[\n  apple\n]\n", "0", &["0"], "[\n]\n");
    removal("[apple]", "0", &["0"], "[]");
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
fn dotted_inline_removal_uses_physical_owner() {
    for (source, expected) in [
        ("cfg: {a.b: 1, other: 2}", "cfg: {a: {}, other: 2}"),
        ("cfg: {a.b: 1, a.c: 2}", "cfg: {a.c: 2}"),
        ("cfg: {a.c: 2, a.b: 1,}", "cfg: {a.c: 2,}"),
        ("cfg: { a.b: 1, }", "cfg: { a: {}, }"),
        (
            "cfg: {x: 3, a.b: [1, 2], z: true}",
            "cfg: {x: 3, a: {}, z: true}",
        ),
        ("cfg: {a: {b: 1}, a.c: 2}", "cfg: {a: {}, a.c: 2}"),
        ("cfg: {a: {c: 2}, a.b: 1}", "cfg: {a: {c: 2}}"),
        ("cfg: {a.b: 1}\ncfg.other: 2", "cfg: {a: {}}\ncfg.other: 2"),
    ] {
        removal(source, "cfg.a.b", &["cfg", "a", "b"], expected);
    }
    removal("{a.b.c: 1}", "a.b.c", &["a", "b", "c"], "{a.b: {}}");
    removal(
        r#"{"a.b".c: 1}"#,
        r"a\.b.c",
        &["a.b", "c"],
        r#"{"a.b": {}}"#,
    );
    removal(r"{a\.b.c: 1}", r"a\.b.c", &["a.b", "c"], r"{a\.b: {}}");
    removal(
        "\u{feff}## до\r\ns: [{имя.x.y: 1, k: 2}]\r\n",
        "s.0.имя.x.y",
        &["s", "0", "имя", "x", "y"],
        "\u{feff}## до\r\ns: [{имя.x: {}, k: 2}]\r\n",
    );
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
    removal(
        "a: {\n  b: {\n    x.y: 1\n  }\n}\na.b.z: 2",
        "a.b.x.y",
        &["a", "b", "x", "y"],
        "a: {\n  b: {\n    x: {}\n  }\n}\na.b.z: 2",
    );
    removal(
        "a: {\n  x: 1\n}\na.b.c: 2",
        "a.b.c",
        &["a", "b", "c"],
        "a: {\n  x: 1\n}\na.b: {}",
    );
    removal(
        "\u{feff}\"a.b\".c: 1",
        r"a\.b.c",
        &["a.b", "c"],
        "\u{feff}\"a.b\": {}",
    );
    removal(
        "a: {\n  \"雪.果\".x:: 42\n}\na.d: 2",
        r"a.雪\.果.x",
        &["a", "雪.果", "x"],
        "a: {\n  \"雪.果\": {}\n}\na.d: 2",
    );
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
fn leading_bom_in_first_key_is_data() {
    insertion("", "\u{feff}name", "\"\u{feff}name\": true");
    insertion("", "\u{feff}", "\"\u{feff}\": true");
    insertion("\u{feff}", "\u{feff}name", "\u{feff}\n\u{feff}name: true");
}

#[test]
fn removing_first_item_rechecks_root_dispatch() {
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for tail in ["", eol] {
                for (next, promoted) in [
                    ("a: b", ":: a: b"),
                    ("a:: b", ":: a:: b"),
                    (":: a: b", ":: a: b"),
                    ("http://example", "http://example"),
                ] {
                    let src = format!("{bom}apple{eol}## keep{eol}  {next}{tail}");
                    let out = format!("{bom}## keep{eol}  {promoted}{tail}");
                    removal(&src, "00", &["0"], &out);
                }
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
    removal("apple\n\u{feff}name", "0", &["0"], ":: \u{feff}name");
    removal("apple\n[1]", "0", &["0"], "[\n[1]\n]");
    removal("apple\n{\nx: 1\n}", "0", &["0"], "[\n{\nx: 1\n}\n]");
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
    let values = [
        ("null", "null", Value::Null),
        ("true", "true", Value::Bool(true)),
        ("-7", r#"{"$i":"-7"}"#, Value::Integer("-7".into())),
        ("1.25", r#"{"$f":"1.25"}"#, Value::Float("1.25".into())),
        ("雪", r#""雪""#, Value::String("雪".into())),
        ("[true]", "[true]", Value::Array(vec![Value::Bool(true)])),
        ("{x: false}", r#"{"x":false}"#, parse("x: false").unwrap()),
    ];
    for (before, path, after) in [
        ("k: ", "k", "\nkeep: ok"),
        ("{\n  k: ", "k", "\n  keep: ok\n}"),
        ("{k: ", "k", ", keep: ok}"),
        ("[", "0", ", ok]"),
        ("[\n  ", "0", "\n  ok\n]"),
        ("start\n", "1", "\nok"),
        ("cfg: [", "cfg.0", ", ok]"),
        ("cfg: {k: ", "cfg.k", ", keep: ok}"),
        ("cfg.k: ", "cfg.k", "\ncfg.keep: ok"),
        ("cfg: {\n  k: ", "cfg.k", "\n}\ncfg.keep: ok"),
    ] {
        for (old, _, _) in &values {
            let src = format!("{before}{old}{after}");
            for (new, wire, value) in &values {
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
    for item in ["a:b", "a: b", "a:: b", "x:", ":: a:b"] {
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
    removal(
        "cfg: [{a.x: 1, b: 2, a.y: 3}]",
        "cfg.0.a.x",
        &["cfg", "0", "a", "x"],
        "cfg: [{a: {}, b: 2, a.y: 3}]",
    );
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
    for eol in ["\n", "\r", "\r\n"] {
        for bom in ["", "\u{feff}"] {
            for tail in ["", eol] {
                for ws in ["", " ", "\t", "\u{3000}"] {
                    let prefix = format!("{bom}## keep{eol}  k");
                    let src = format!("{prefix}::{ws}{tail}");
                    for text in ["hello", "true", "42", "雪", ":start", ""] {
                        let wire = serde_json::to_string(text).unwrap();
                        let out = replacement(&src, "k", &Value::String(text.into()), &wire);
                        let gap = if text.is_empty() { "" } else { " " };
                        assert_eq!(out, format!("{prefix}::{gap}{text}{ws}{tail}"));
                    }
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
    let object = parse("b: 2\na: 1").unwrap();
    let wire = r#"{"b":2,"a":1}"#;
    for (src, path) in [
        ("cfg: {a: 1, b: 2}", "cfg"),
        ("cfg: [{a: 1, b: 2}, ok]", "cfg.0"),
    ] {
        let out = replacement(src, path, &object, wire);
        assert_eq!(out, src.replace("a: 1, b: 2", "b: 2, a: 1"));
        assert_eq!(replacement(&out, path, &object, wire), out);
    }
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
    for sep in [":", "::"] {
        for gap in ["", " ", "\t", "\u{a0}"] {
            for text in [":", "::", ":start", "::雪", ""] {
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
    for quote in ['"', '\'', '`'] {
        for prev in [
            format!("foo.{quote}bar"),
            format!("雪[{quote}bar"),
            format!("x{{{quote}bar"),
        ] {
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
    for eol in ["\n", "\r", "\r\n"] {
        for gap in ["", " ", "\t", "\u{3000}"] {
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
    let spaces = "\t\u{b}\u{c} \u{85}\u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}";
    for c in spaces.chars() {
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
    let out = replacement(
        "a: [old]",
        "a.0",
        &Value::String("x\n\u{200b}))\ny".into()),
        r#""x\n\u200b))\ny""#,
    );
    assert_eq!(out, "a: [\n    ((\nx\n\u{200b}))\ny\n    ))\n]");
}

#[test]
fn reopened_outer_range_only_owns_edits_inside_it() {
    for eol in ["\n", "\r", "\r\n"] {
        let src =
            "\u{feff}cfg: {a:{k: old}, keep: 1}\n## note\ncfg.extra: {x: old}".replace('\n', eol);
        let value = Value::String("first\nsecond".into());
        let expected = "\u{feff}cfg: {\n    a: {\n        k: ((\nfirst\nsecond\n        ))\n    }\n    keep: 1\n}\n## note\ncfg.extra: {x: old}".replace('\n',eol);
        assert_eq!(
            replacement(&src, "cfg.a.k", &value, r#""first\nsecond""#),
            expected
        );
        check_string_insert(
            &src,
            "cfg.a.new",
            "first\nsecond",
            &expected.replace("k: ((", &format!("k: old{eol}        new: ((")),
        );
        let external = replacement(&src, "cfg.extra.x", &value, r#""first\nsecond""#);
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
    for width in [99, 100, 101] {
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
        assert_eq!(out.contains("cfg: {\n"), width > 100);
        if width <= 100 {
            assert_eq!(out, src.replace("old", &text));
        }
    }
}

#[test]
fn rendered_data_does_not_change_multiline_mode() {
    let value = parse(
        r#"{text: first((\nsecond, raw: ((, items: [key: ((, x\ny], "a:b": \u0020padded\nz, end: ok}"#,
    )
    .unwrap();
    let wire = r#"{"text":"first((\nsecond","raw":"((","items":["key: ((","x\ny"],"a:b":" padded\nz","end":"ok"}"#;
    for eol in ["\n", "\r", "\r\n"] {
        let src = format!("cfg: old{eol}");
        let out = replacement(&src, "cfg", &value, wire);
        let expected = "cfg: {\n    text: (\n        first((\n        second\n    )\n    raw:: ((\n    items: [\n        key: ((\n        (\n            x\n            y\n        )\n    ]\n    \"a:b\": ((\n padded\nz\n    ))\n    end: ok\n}\n".replace('\n',eol);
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
