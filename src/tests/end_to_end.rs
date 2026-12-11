use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rupple_frontend::{
    ArithmeticOp, DiagCtx, FrontendError, LoadedSource, SourceLoadError, SourceLoadErrorKind,
    SourceProvider, Type, TypeError, checked_crate,
};

use crate::{
    CCodegen, Error, Interpreter, Value,
    provider::{BundledStdProvider, InMemorySource},
    run_from_source,
};

struct TestSources(HashMap<PathBuf, String>);

impl SourceProvider for TestSources {
    fn load(&mut self, requested_path: &Path) -> Result<LoadedSource, SourceLoadError> {
        let Some(text) = self.0.get(requested_path).cloned() else {
            return Err(SourceLoadError {
                kind: SourceLoadErrorKind::NotFound,
                message: format!("missing test source {}", requested_path.display()),
            });
        };
        Ok(LoadedSource {
            path: requested_path.to_path_buf(),
            text,
        })
    }
}

#[test]
fn runs_source_through_frontend_and_interpreter_and_returns_main_value() {
    let source = r#"
        fn main() -> int {
            let mut result = add(2, 3);
            result += 4;
            if result > 5 {
                result = result - 1;
            }
            return result;
        }

        fn add(a: int, b: int) -> int {
            return a + b;
        }
    "#;

    assert_eq!(run_from_source("sample.rpl", source), Ok(Value::Integer(8)));
}

#[test]
fn qualified_call_resolves_module_and_executes_function() {
    let root = PathBuf::from("app/main.rpl");
    let mut sources = TestSources(HashMap::from([
        (
            root.clone(),
            "mod math; fn main() -> int { return math::add(2, 3); }".to_string(),
        ),
        (
            PathBuf::from("app/math.rpl"),
            "pub fn add(a: int, b: int) -> int { return a + b; }".to_string(),
        ),
    ]));
    let mut diag_ctx = DiagCtx::new();
    let typed = checked_crate(&root, &mut sources, &mut diag_ctx)
        .expect("qualified module call should type check");

    assert_eq!(Interpreter::new().evaluate(&typed), Ok(Value::Integer(5)));
}

#[test]
fn std_print_emits_separate_application_and_standard_library_artifacts() {
    let root = PathBuf::from("main.rpl");
    let project_source = InMemorySource::new(
        root.clone(),
        "mod std; fn main() { std::io::print(42); }".to_string(),
    );
    let mut sources = BundledStdProvider::new(project_source, &root);
    let mut diag_ctx = DiagCtx::new();
    let typed = checked_crate(&root, &mut sources, &mut diag_ctx)
        .expect("std print program should load bundled std and type check");
    let artifacts = CCodegen::generate(&typed).expect("std print should generate C");

    assert!(artifacts.application.contains("#include \"rupple_std.h\""));

    let std_c = artifacts.standard_library.expect("std C output");
    let std_header = artifacts.standard_header.expect("std API header");
    let public_symbol = std_header
        .lines()
        .find(|line| line.trim_end().ends_with(";") && line.contains('('))
        .and_then(|line| line.split('(').next())
        .and_then(|declaration| declaration.split_whitespace().last())
        .expect("header should declare the public std function");

    // The test checks that codegen uses the same generated symbol across units,
    // not the details of the mangling scheme.
    assert!(
        artifacts
            .application
            .contains(&format!("{public_symbol}(42)"))
    );
    assert!(std_c.contains("#include \"rupple_runtime.h\""));
    assert!(std_c.contains("rpl_rt_v1_print_i64"));
    assert!(std_c.contains(public_symbol));
    assert!(CCodegen::has_runtime_in_std(&typed));
}

#[test]
fn missing_module_load_emits_diagnostic_at_module_declaration() {
    let root = PathBuf::from("app/main.rpl");
    let mut sources = TestSources(HashMap::from([(
        root.clone(),
        "mod missing; fn main() {}".to_string(),
    )]));
    let mut diag_ctx = DiagCtx::new();

    let error = checked_crate(&root, &mut sources, &mut diag_ctx)
        .expect_err("missing child module should fail loading");
    assert!(matches!(error, FrontendError::ModuleLoad(_)));

    let [diagnostic] = diag_ctx.diagnostics() else {
        panic!("expected exactly one emitted diagnostic");
    };
    assert!(diagnostic.message.contains("app/missing.rpl"));
    let label = &diagnostic.labels[0];
    let source = diag_ctx
        .source_map()
        .file(label.span.source)
        .expect("declaration span should resolve to the parent source");
    assert_eq!(&source.text()[label.span.start..label.span.end], "missing");
    assert!(
        diagnostic
            .render(diag_ctx.source_map())
            .contains("app/main.rpl:1:")
    );
}

#[test]
fn frontend_error_retains_a_precise_source_span() {
    let source = "fn main() -> int { return false + 2; }";

    let error = run_from_source("bad.rpl", source).expect_err("bool + int must be rejected");
    let Error::Frontend(FrontendError::TypeCheck(diagnostic)) = error else {
        panic!("expected a type-check diagnostic, got {error:?}");
    };

    assert_eq!(
        diagnostic.node,
        TypeError::InvalidArithmeticOperation {
            left: Type::Bool,
            operator: ArithmeticOp::Add,
            right: Type::Int,
        }
    );
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        "false + 2"
    );
}

#[test]
fn checked_crate_emits_diagnostic_into_the_shared_context() {
    let root = PathBuf::from("app/main.rpl");
    let source = "fn main() -> int { return false + 2; }";
    let mut sources = TestSources(HashMap::from([(root.clone(), source.to_string())]));
    let mut diag_ctx = DiagCtx::new();

    let error = checked_crate(&root, &mut sources, &mut diag_ctx)
        .expect_err("invalid arithmetic should fail type checking");
    assert!(matches!(error, FrontendError::TypeCheck(_)));

    let [diagnostic] = diag_ctx.diagnostics() else {
        panic!("expected exactly one emitted diagnostic");
    };
    assert!(diagnostic.message.contains("cannot be applied"));
    let label = &diagnostic.labels[0];
    let file = diag_ctx
        .source_map()
        .file(label.span.source)
        .expect("diagnostic span should resolve to loaded source");
    assert_eq!(&file.text()[label.span.start..label.span.end], "false + 2");
    assert!(
        diagnostic
            .render(diag_ctx.source_map())
            .contains("app/main.rpl:1:")
    );
}
