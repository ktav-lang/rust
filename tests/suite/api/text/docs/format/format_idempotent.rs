//! Idempotence of `ktav::format_str` over the whole spec conformance
//! corpus (issue rust#13's "Definition of done": `fmt(fmt(x)) ==
//! fmt(x)` across the full corpus, not a handful of examples).
//!
//! Also checks, wherever `format_str` succeeds, that re-parsing its
//! output preserves the document's structure (`Value`) exactly — the
//! formatter must never change what a document means, only how it is
//! spelled.
//!
use std::fs;
use std::path::{Path, PathBuf};

/// Every `.ktav` file anywhere under `root` (canonical fixtures
/// included — they are documents in their own right, already in § 5.9
/// canonical structure, and are a natural idempotence fixture: a
/// canonical file is comment-free and blank-free by construction, so
/// `format_str` on it must reproduce it byte-for-byte, spot-checked
/// separately in `format_canonical_equivalence.rs`).
fn collect_all_ktav_files(root: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).unwrap_or_else(|e| panic!("{}: {e}", root.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_all_ktav_files(&path, out);
        } else if path.extension().and_then(|s| s.to_str()) == Some("ktav") {
            out.push(path);
        }
    }
}

#[test]
fn format_is_idempotent_and_structure_preserving_over_the_corpus() {
    let Some(dir) = crate::regressions::version_dir() else {
        return;
    };
    let root = dir.join("tests");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("manifest.json")).unwrap()).unwrap();
    let categories = manifest["categories"].as_object().unwrap();
    for (bucket, entry) in categories {
        // У этих значений нет исходного текста. Проверки записи — spec/unrepresentable.rs.
        if bucket == "unrepresentable" {
            continue;
        }
        let mut files = Vec::new();
        collect_all_ktav_files(&root.join(bucket), &mut files);
        let mut checked = 0u64;
        let mut canonical = 0u64;
        for path in files {
            let name = path.display();
            let bytes = fs::read(&path).unwrap();
            let text = match std::str::from_utf8(&bytes) {
                Ok(text) => text,
                Err(_) => {
                    assert_eq!(bucket, "invalid", "{name}");
                    let oracle: serde_json::Value =
                        serde_json::from_slice(&fs::read(path.with_extension("json")).unwrap())
                            .unwrap();
                    assert_eq!(oracle["expected_error"], "InvalidUtf8", "{name}");
                    checked += 1;
                    continue;
                }
            };
            let formatted = ktav::format_str(text);
            match bucket.as_str() {
                "invalid" => assert!(formatted.is_err(), "{name}"),
                "parseable-unrepresentable" => {
                    let value = ktav::parse(text).unwrap();
                    let reason = ktav::emit_canonical(&value)
                        .unwrap_err()
                        .reason_code()
                        .unwrap();
                    assert_eq!(formatted.unwrap_err().reason_code(), Some(reason), "{name}");
                }
                "valid" | "strict-lossy" => {
                    let once = formatted.unwrap_or_else(|e| panic!("{name}: {e}"));
                    let value = ktav::parse(text).unwrap();
                    assert_eq!(ktav::format_str(&once).unwrap(), once, "{name}");
                    let reparsed = ktav::parse(&once).unwrap();
                    assert_eq!(value, reparsed, "{name}");
                    assert_eq!(
                        ktav::emit_canonical(&value).unwrap(),
                        ktav::emit_canonical(&reparsed).unwrap(),
                        "{name}"
                    );
                    if bucket == "strict-lossy" {
                        assert!(
                            matches!(
                                ktav::parse_strict(text),
                                Err(ktav::Error::Structured(ktav::ErrorKind::LossyScalar { .. }))
                            ),
                            "{name}"
                        );
                    }
                    if path.to_string_lossy().ends_with(".canonical.ktav") {
                        assert_eq!(once, text, "{name}");
                        canonical += 1;
                        continue;
                    }
                }
                _ => panic!("нет обработчика для {bucket}"),
            }
            checked += 1;
        }
        assert_eq!(checked, entry["count"].as_u64().unwrap(), "{bucket}");
        if bucket == "valid" {
            assert_eq!(canonical, checked);
        }
    }
}
