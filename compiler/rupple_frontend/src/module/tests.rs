use std::path::Path;
use std::{collections::HashMap, path::PathBuf};

use super::*;
use crate::{DiagCtx, FrontendError};

struct MemorySources(HashMap<PathBuf, String>);

impl SourceProvider for MemorySources {
    fn load(
        &mut self,
        requested_path: &Path,
    ) -> std::result::Result<LoadedSource, SourceLoadError> {
        let Some(text) = self.0.get(requested_path).cloned() else {
            return Err(SourceLoadError {
                kind: SourceLoadErrorKind::NotFound,
                message: format!("no in-memory source at {}", requested_path.display()),
            });
        };

        Ok(LoadedSource {
            path: requested_path.to_path_buf(),
            text,
        })
    }
}

#[test]
fn directory_module_resolves_its_children_from_its_directory() {
    let sources = HashMap::from([
        (PathBuf::from("app/main.rpl"), "mod math;".to_owned()),
        (PathBuf::from("app/math/mod.rpl"), "mod inner;".to_owned()),
        (
            PathBuf::from("app/math/inner.rpl"),
            "fn value() -> int { return 1; }".to_owned(),
        ),
    ]);
    let mut provider = MemorySources(sources);
    let mut diagnostics = DiagCtx::new();

    let raw_crate =
        crate_loader(&mut provider, Path::new("app/main.rpl"), &mut diagnostics).unwrap();

    assert_eq!(raw_crate.modules.len(), 3);
    assert_eq!(raw_crate.modules[1].name.as_ref().unwrap().node, "math");
    assert_eq!(raw_crate.modules[2].name.as_ref().unwrap().node, "inner");
    assert_eq!(raw_crate.modules[2].parent, Some(raw_crate.modules[1].id));
}

#[test]
fn rejects_both_module_file_layouts_as_ambiguous() {
    let sources = HashMap::from([
        (PathBuf::from("app/main.rpl"), "mod math;".to_owned()),
        (PathBuf::from("app/math.rpl"), String::new()),
        (PathBuf::from("app/math/mod.rpl"), String::new()),
    ]);
    let mut provider = MemorySources(sources);
    let mut diagnostics = DiagCtx::new();

    let error =
        crate_loader(&mut provider, Path::new("app/main.rpl"), &mut diagnostics).unwrap_err();

    assert!(matches!(
        error,
        FrontendError::ModuleLoad(ModuleLoadError::Ambiguous { .. })
    ));
}
