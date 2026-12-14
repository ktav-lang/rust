use std::path::{Path, PathBuf};

pub fn load<T: ::serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = match std::env::var_os("KTAV_SPEC_DIR") {
        Some(path) => Some(PathBuf::from(path).join("versions/0.9")),
        None => [root.join("spec"), root.join("../spec")]
            .into_iter()
            .map(|p| p.join("versions/0.9"))
            .find(|p| p.is_dir()),
    };
    let Some(dir) = dir else {
        assert!(
            std::env::var_os("KTAV_REQUIRE_SPEC").is_none(),
            "required spec 0.9 is missing"
        );
        eprintln!("skipping {name}: no spec 0.9 checkout");
        return None;
    };
    let path = dir.join("regressions").join(format!("{name}.json"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Some(serde_json::from_slice(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}
