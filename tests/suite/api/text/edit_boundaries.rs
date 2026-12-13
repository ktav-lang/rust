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
