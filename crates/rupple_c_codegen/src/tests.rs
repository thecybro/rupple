#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use rupple_frontend::{
        DiagCtx, LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider, checked_crate,
    };

    use crate::CCodegen;

    struct MemorySource {
        path: PathBuf,
        text: String,
    }

    impl SourceProvider for MemorySource {
        fn load(
            &mut self,
            requested_path: &Path,
        ) -> std::result::Result<LoadedSource, SourceLoadError> {
            if requested_path != self.path {
                return Err(SourceLoadError {
                    kind: SourceLoadErrorKind::NotFound,
                    message: format!("unexpected test path: {}", requested_path.display()),
                });
            }

            Ok(LoadedSource {
                path: self.path.clone(),
                text: self.text.clone(),
            })
        }
    }

    #[test]
    fn generates_c_for_all_current_statement_forms() {
        let path = PathBuf::from("codegen_test.rpl");
        let mut source = MemorySource {
            path: path.clone(),
            text: r#"
                fn bump(n: int) -> int {
                    return n + 1;
                }

                fn main() {
                    let mut x: int = 1;
                    x += bump(x);
                    if x >= 2 {
                        x = x - 1;
                    }
                    while x > 0 {
                        x -= 1;
                    }
                    bump(x);
                }
            "#
            .to_owned(),
        };
        let mut diagnostics = DiagCtx::new();
        let typed_crate = checked_crate(&path, &mut source, &mut diagnostics).unwrap();
        let artifacts = CCodegen::generate(&typed_crate).unwrap();
        let c_source = artifacts.application;

        // Assert the generated operations, not the backend's current naming scheme.
        assert!(c_source.contains("int64_t ") && c_source.contains("(int64_t "));
        assert!(c_source.contains("return (") && c_source.contains(" + 1);"));
        assert!(c_source.contains(" += "));
        assert!(c_source.contains("if ((") && c_source.contains(" >= 2)) {"));
        assert!(c_source.contains("while ((") && c_source.contains(" > 0)) {"));
        let callable_symbol = c_source
            .lines()
            .find(|line| line.starts_with("int64_t ") && line.ends_with(");"))
            .and_then(|line| line.split('(').next())
            .and_then(|declaration| declaration.split_whitespace().last())
            .expect("generated C should declare the helper function");
        assert!(
            c_source
                .match_indices(&format!("{callable_symbol}("))
                .count()
                >= 2,
            "the generated helper symbol should appear in its definition and call"
        );
        assert!(c_source.contains("int main(void) {"));
        assert!(c_source.contains("stdint.h"));
        assert!(!c_source.contains("stdbool.h"));
    }

    #[test]
    fn emits_bool_header_only_when_bool_c_syntax_is_used() {
        let path = PathBuf::from("bool_codegen_test.rpl");
        let mut source = MemorySource {
            path: path.clone(),
            text: "fn main() { let enabled: bool = true; if enabled {} }".to_owned(),
        };
        let mut diagnostics = DiagCtx::new();
        let typed_crate = checked_crate(&path, &mut source, &mut diagnostics).unwrap();
        let artifacts = CCodegen::generate(&typed_crate).unwrap();
        let c_source = artifacts.application;

        assert!(c_source.contains("stdbool.h"));
        assert!(!c_source.contains("stdint.h"));
    }
}
