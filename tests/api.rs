//! The crate's public API exercised end to end: the text format
//! (parsing, keys and quoting, README/formatter surfaces), the
//! zero-copy thin event stream, Value-level semantics and wire
//! representation including the C ABI.

#[path = "fixtures/common/mod.rs"]
mod common;
#[path = "suite/api/text.rs"]
mod text;
#[path = "suite/api/thin.rs"]
mod thin;
#[path = "suite/api/value.rs"]
mod value;

#[path = "fixtures/regressions.rs"]
mod regressions;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Edges {
    hash_keys: [[String; 3]; 5],
    insert: [[String; 3]; 2],
    text: String,
    trivia: [(String, bool); 5],
    #[cfg_attr(not(feature = "cabi"), allow(dead_code))]
    wire_errors: [String; 5],
    quoted: [[String; 2]; 3],
}

#[test]
fn edge_vectors_require_all_fields_and_exact_counts() {
    let Some(mut data) = regressions::load::<serde_json::Value>("edges") else {
        return;
    };
    for key in ["hash_keys", "insert", "trivia", "quoted", "wire_errors"] {
        let original = data[key].take();
        data[key] = serde_json::json!([]);
        assert!(
            serde_json::from_value::<Edges>(data.clone()).is_err(),
            "{key}"
        );
        data[key] = original;
    }
    data.as_object_mut().unwrap().remove("text");
    assert!(serde_json::from_value::<Edges>(data).is_err());
}

fn edges() -> Option<Edges> {
    regressions::load("edges")
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatEdit {
    comments: [[String; 2]; 5],
    indent: [[String; 3]; 4],
    bad_escape: [[String; 2]; 3],
    #[cfg_attr(not(feature = "cabi"), allow(dead_code))]
    duplicates: [String; 3],
}

fn format_edit() -> Option<FormatEdit> {
    regressions::load("format_edit")
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct LayoutWire {
    layout: [[String; 3]; 14],
    #[cfg_attr(not(feature = "cabi"), allow(dead_code))]
    writer_errors: [(String, String, Vec<String>); 4],
}

fn layout_wire() -> Option<LayoutWire> {
    regressions::load("layout_wire")
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(not(feature = "cabi"), allow(dead_code))]
struct Combined {
    edits: [[String; 4]; 5],
    reject_loads: [String; 3],
    duplicates: [String; 2],
    leaves: [[String; 2]; 2],
    writer_errors: [(String, String, Vec<String>); 2],
}

fn combined() -> Option<Combined> {
    regressions::load("combined")
}
