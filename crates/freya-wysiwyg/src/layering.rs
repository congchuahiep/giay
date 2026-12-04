//! Tests that keep the three layers pointing one way: `ui` -> `editing` -> `model`.
//!
//! The direction is a convention, not something the compiler checks for a binary
//! crate, so it is checked here. The view may read the inert types of the model
//! (`Block`, `BlockKind`, `Run`, `Marks`) and the unit conversions it needs to
//! draw, but the document container belongs to `DocumentEditor`, and nothing
//! below `ui` may name the layer above it.

use std::fs;
use std::path::{Path, PathBuf};

fn sources(layer: &str) -> Vec<(PathBuf, String)> {
    fn collect(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        let entries =
            fs::read_dir(dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display()));
        for entry in entries {
            let path = entry.expect("directory entry").path();
            if path.is_dir() {
                collect(&path, out);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let text = fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                out.push((path, text));
            }
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join(layer);
    let mut files = Vec::new();
    collect(&root, &mut files);
    files
}

fn naming(layer: &str, needle: &str) -> Vec<String> {
    sources(layer)
        .into_iter()
        .filter(|(_, text)| text.contains(needle))
        .map(|(path, _)| path.display().to_string())
        .collect()
}

/// Whether the text names the bare word `Document`, but not `DocumentEditor`.
fn names_document(text: &str) -> bool {
    text.split(|character: char| !character.is_alphanumeric() && character != '_')
        .any(|word| word == "Document")
}

#[test]
fn the_model_never_reaches_up() {
    for needle in ["crate::editing", "crate::ui"] {
        let files = naming("model", needle);
        assert!(
            files.is_empty(),
            "model is the bottom layer and must not name `{needle}`: {files:?}"
        );
    }
}

#[test]
fn the_editing_layer_never_reaches_the_view() {
    let files = naming("editing", "crate::ui");
    assert!(
        files.is_empty(),
        "editing must not name `crate::ui`: {files:?}"
    );
}

#[test]
fn the_view_never_names_the_document_container() {
    let files = sources("ui")
        .into_iter()
        .filter(|(_, text)| names_document(text))
        .map(|(path, _)| path.display().to_string())
        .collect::<Vec<_>>();
    assert!(
        files.is_empty(),
        "ui goes through DocumentEditor, never through Document: {files:?}"
    );
}
