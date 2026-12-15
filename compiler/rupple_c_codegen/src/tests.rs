#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use rupple_frontend::{
        DiagCtx, LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider, checked_crate,
    };

    use crate::{CCodegen, CrateIdentity};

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
        let c_source = CCodegen::generate_application(&typed_crate).unwrap();

        // Assert the generated operations, not the backend's current naming scheme.
        assert!(c_source.contains("rupple_int ") && c_source.contains("(rupple_int "));
        assert!(c_source.contains("return (") && c_source.contains(" + 1);"));
        assert!(c_source.contains(" += "));
        assert!(c_source.contains("if ((") && c_source.contains(" >= 2)) {"));
        assert!(c_source.contains("while ((") && c_source.contains(" > 0)) {"));
        let callable_symbol = c_source
            .lines()
            .find(|line| line.starts_with("rupple_int ") && line.ends_with(");"))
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
        assert!(c_source.contains("#include <ruppletype.h>"));
        assert!(!c_source.contains("#include <rupple_std.h>"));
        assert!(!c_source.contains("stdint.h"));
        assert!(!c_source.contains("stdbool.h"));
    }

    #[test]
    fn generates_a_generic_library_without_main_and_exports_only_public_functions() {
        let path = PathBuf::from("library_codegen_test.rpl");
        let mut source = MemorySource {
            path: path.clone(),
            text: r#"
                pub fn add(left: int, right: int) -> int {
                    return left + right;
                }

                fn private_helper() -> int {
                    return 7;
                }
            "#
            .to_owned(),
        };
        let mut diagnostics = DiagCtx::new();
        let typed_crate = checked_crate(&path, &mut source, &mut diagnostics).unwrap();

        let identity = CrateIdentity::new("test_library", "test-instance").unwrap();
        let artifacts = CCodegen::generate_library(&typed_crate, &identity).unwrap();

        assert!(artifacts.implementation.contains("return ("));
        // Ordinary user functions use ID-derived C symbols rather than source names.
        assert!(artifacts.implementation.matches("rupple_int ").count() >= 4);
        assert!(!artifacts.implementation.contains("int main(void)"));
        assert!(artifacts.header.contains("#include <ruppletype.h>"));
        assert_eq!(
            artifacts
                .header
                .lines()
                .filter(|line| line.ends_with(");"))
                .count(),
            1,
            "the public header should expose only the one public function"
        );
    }

    #[test]
    fn library_symbols_are_crate_namespaced_and_public_symbols_ignore_item_order() {
        fn compile_header(source_text: &str, identity: &CrateIdentity) -> String {
            let path = PathBuf::from("independent_library.rpl");
            let mut source = MemorySource {
                path: path.clone(),
                text: source_text.to_owned(),
            };
            let mut diagnostics = DiagCtx::new();
            let typed_crate = checked_crate(&path, &mut source, &mut diagnostics).unwrap();
            CCodegen::generate_library(&typed_crate, identity)
                .unwrap()
                .header
        }

        fn symbol_for_one_int_parameter(header: &str) -> String {
            header
                .lines()
                .find(|line| line.contains("(rupple_int "))
                .and_then(|line| line.split_whitespace().nth(1))
                .expect("header should declare the one-int-parameter function")
                .to_owned()
        }

        let identity = CrateIdentity::new("sample", "package-a-v1").unwrap();
        let same_name_other_instance = CrateIdentity::new("sample", "package-a-v2").unwrap();
        let first_order = compile_header(
            "pub fn stable(value: int) -> int { return value; }\npub fn before() {}",
            &identity,
        );
        let reordered = compile_header(
            "pub fn before() {}\npub fn stable(value: int) -> int { return value; }",
            &identity,
        );
        let other_instance = compile_header(
            "pub fn stable(value: int) -> int { return value; }",
            &same_name_other_instance,
        );

        let stable_symbol = symbol_for_one_int_parameter(&first_order);
        assert_eq!(stable_symbol, symbol_for_one_int_parameter(&reordered));
        assert_ne!(stable_symbol, symbol_for_one_int_parameter(&other_instance));
    }

    #[test]
    fn generated_c_uses_the_rupple_bool_abi_type_without_system_headers() {
        let path = PathBuf::from("bool_codegen_test.rpl");
        let mut source = MemorySource {
            path: path.clone(),
            text: "fn main() { let enabled: bool = true; if enabled {} }".to_owned(),
        };
        let mut diagnostics = DiagCtx::new();
        let typed_crate = checked_crate(&path, &mut source, &mut diagnostics).unwrap();
        let c_source = CCodegen::generate_application(&typed_crate).unwrap();

        assert!(c_source.contains("rupple_bool"));
        assert!(c_source.contains("#include <ruppletype.h>"));
        assert!(!c_source.contains("stdbool.h"));
        assert!(!c_source.contains("stdint.h"));
    }
}
