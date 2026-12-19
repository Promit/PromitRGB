//! JSON Schemas for the files people share or edit by hand, generated from the types
//! that read them so they can't drift. The copies in `docs/schemas/` are what editors
//! use; a test fails when they fall behind the code.
//!
//! To update them after changing a file type:
//!
//! ```text
//! PROMITRGB_UPDATE_SCHEMAS=1 cargo test -p promitrgb-core schemas
//! ```

use serde_json::Value;

use crate::layout_file::LayoutFile;
use crate::preset_file::PresetFile;
use crate::profile_bundle::ProfileBundle;

/// Each schema's file name in `docs/schemas/` and its contents.
pub fn all() -> Vec<(&'static str, Value)> {
    vec![
        (
            "preset.schema.json",
            with_id(
                schemars::schema_for!(PresetFile).to_value(),
                "preset.schema.json",
                "PromitRGB preset file",
            ),
        ),
        (
            "profile-bundle.schema.json",
            with_id(
                schemars::schema_for!(ProfileBundle).to_value(),
                "profile-bundle.schema.json",
                "PromitRGB profile file",
            ),
        ),
        (
            "layout.schema.json",
            with_id(
                schemars::schema_for!(LayoutFile).to_value(),
                "layout.schema.json",
                "PromitRGB layout file",
            ),
        ),
    ]
}

fn with_id(mut schema: Value, file: &str, title: &str) -> Value {
    if let Some(o) = schema.as_object_mut() {
        o.insert("$id".into(), Value::String(file.into()));
        o.insert("title".into(), Value::String(title.into()));
    }
    schema
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    fn dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/schemas")
    }

    #[test]
    fn schemas_in_docs_are_up_to_date() {
        let update = std::env::var_os("PROMITRGB_UPDATE_SCHEMAS").is_some();
        let mut stale = Vec::new();
        for (name, schema) in super::all() {
            let path = dir().join(name);
            // Compared as JSON, not text: key order depends on serde_json's features,
            // which other crates in the workspace can change.
            let on_disk: Option<serde_json::Value> = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok());
            if on_disk.as_ref() == Some(&schema) {
                continue;
            }
            let text = sorted(&schema) + "\n";
            if update {
                std::fs::create_dir_all(dir()).unwrap();
                std::fs::write(&path, text).unwrap();
            } else {
                stale.push(name);
            }
        }
        assert!(
            stale.is_empty(),
            "out of date in docs/schemas: {stale:?}; run with PROMITRGB_UPDATE_SCHEMAS=1"
        );
    }

    /// Pretty JSON with keys sorted, so the files are the same however they're made.
    fn sorted(v: &serde_json::Value) -> String {
        fn sort(v: &serde_json::Value) -> serde_json::Value {
            match v {
                serde_json::Value::Object(m) => {
                    let mut keys: Vec<&String> = m.keys().collect();
                    keys.sort();
                    serde_json::Value::Object(
                        keys.into_iter().map(|k| (k.clone(), sort(&m[k]))).collect(),
                    )
                }
                serde_json::Value::Array(a) => {
                    serde_json::Value::Array(a.iter().map(sort).collect())
                }
                other => other.clone(),
            }
        }
        serde_json::to_string_pretty(&sort(v)).unwrap()
    }

    #[test]
    fn example_files_match_their_schemas() {
        // Not a full validator: checks that the examples parse as the real types, which
        // is what the schemas are generated from.
        let docs = std::fs::read_to_string(dir().join("../file-formats.md"))
            .unwrap()
            .replace("\r\n", "\n");
        let blocks: Vec<&str> = docs
            .split("```json\n")
            .skip(1)
            .filter_map(|b| b.split("```").next())
            .collect();
        assert!(
            blocks.len() >= 2,
            "expected example files in file-formats.md"
        );
        for b in blocks {
            let v: serde_json::Value = serde_json::from_str(b).expect("example isn't JSON");
            if v.get("format").and_then(|f| f.as_str()) == Some("promitrgb-profile-bundle") {
                let f = crate::profile_bundle::ProfileBundle::parse(b);
                assert!(f.is_ok(), "profile example: {:?}", f.err());
            } else if v.get("format").is_some() {
                let f = crate::preset_file::PresetFile::parse(b);
                assert!(f.is_ok(), "preset example: {:?}", f.err());
            } else {
                let f: Result<crate::layout_file::LayoutFile, _> = serde_json::from_value(v);
                assert!(f.is_ok(), "layout example: {:?}", f.err());
            }
        }
    }
}
