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
        let c_source = CCodegen::generate(&typed_crate).unwrap();

        assert!(c_source.contains("int64_t rpl_fn_m0_f0(int64_t rpl_local_m0_f0_b0);"));
        assert!(c_source.contains("return (rpl_local_m0_f0_b0 + 1);"));
        assert!(c_source.contains("rpl_local_m0_f1_b0 += rpl_fn_m0_f0(rpl_local_m0_f1_b0);"));
        assert!(c_source.contains("if ((rpl_local_m0_f1_b0 >= 2)) {"));
        assert!(c_source.contains("while ((rpl_local_m0_f1_b0 > 0)) {"));
        assert!(c_source.contains("rpl_fn_m0_f0(rpl_local_m0_f1_b0);"));
        assert!(c_source.contains("int main(void) {"));
        assert!(c_source.contains("#include <stdint.h>"));
        assert!(!c_source.contains("#include <stdbool.h>"));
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
        let c_source = CCodegen::generate(&typed_crate).unwrap();

        assert!(c_source.contains("#include <stdbool.h>"));
        assert!(!c_source.contains("#include <stdint.h>"));
    }
}
