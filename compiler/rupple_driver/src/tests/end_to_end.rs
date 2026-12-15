use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rupple_frontend::{
    ArithmeticOp, CrateIdentity, CrateInterface, DiagCtx, FrontendError, InterfaceFunction,
    LoadedSource, SourceLoadError, SourceLoadErrorKind, SourceProvider, Type, TypeError,
    checked_crate, checked_crate_with_dependencies, checked_crate_with_dependency_resolver,
};

use super::support::run_from_source;
use crate::Error;
use crate::{
    library::{
        LibraryDependency, build_library, decode_c_linkage, decode_interface, encode_interface,
    },
    source::FileSystemSource,
};
use rupple_c_codegen::CCodegen;
use rupple_interpreter::{Interpreter, Value};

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
fn dependency_interface_typechecks_and_codegen_uses_the_library_symbol() {
    let library_root = PathBuf::from("numbers/lib.rpl");
    let mut library_sources = TestSources(HashMap::from([(
        library_root.clone(),
        "pub fn add(left: int, right: int) -> int { return left + right; }".to_owned(),
    )]));
    let mut library_diagnostics = DiagCtx::new();
    let library = checked_crate(
        &library_root,
        &mut library_sources,
        &mut library_diagnostics,
    )
    .expect("library source should type check without a main function");
    let identity = CrateIdentity::new("numbers", "numbers-package-v1").unwrap();
    let library_artifacts = CCodegen::generate_library(&library, &identity)
        .expect("library should produce C artifacts and an interface");
    let metadata =
        encode_interface(&library_artifacts.interface).expect("library interface should serialize");
    let imported_interface =
        decode_interface(&metadata).expect("serialized library interface should load");
    assert!(imported_interface.function(&["add".to_owned()]).is_some());
    let exported_link_name = library_artifacts.c_linkage.functions[0].symbol.clone();
    assert!(library_artifacts.header.contains(&exported_link_name));

    let application_root = PathBuf::from("app/main.rpl");
    let mut application_sources = TestSources(HashMap::from([(
        application_root.clone(),
        "fn main() { numbers::add(2, 3); }".to_owned(),
    )]));
    let mut application_diagnostics = DiagCtx::new();
    let application = checked_crate_with_dependencies(
        &application_root,
        &mut application_sources,
        &mut application_diagnostics,
        &[imported_interface.clone()],
    )
    .expect("qualified dependency call should type check from its interface");

    let application_c = CCodegen::generate_application_with_dependencies(
        &application,
        std::slice::from_ref(&library_artifacts.c_linkage),
    )
    .expect("dependency calls should lower without re-resolving names");
    assert!(application_c.contains(&exported_link_name));
    assert!(application_c.contains("extern rupple_int"));

    let mut invalid_sources = TestSources(HashMap::from([(
        application_root.clone(),
        "fn main() { numbers::add(true, 3); }".to_owned(),
    )]));
    let mut invalid_diagnostics = DiagCtx::new();
    let error = checked_crate_with_dependencies(
        &application_root,
        &mut invalid_sources,
        &mut invalid_diagnostics,
        &[imported_interface],
    )
    .expect_err("dependency signatures must be checked before typed AST creation");
    assert!(matches!(
        error,
        FrontendError::TypeCheck(diagnostic)
            if diagnostic.node == TypeError::InvalidArgumentType {
                parameter: 0,
                expected: Type::Int,
                found: Type::Bool,
            }
    ));
}

#[test]
fn separately_built_library_archive_and_metadata_are_consumable_by_an_application() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    let directory =
        std::env::temp_dir().join(format!("rupple-library-test-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let library_source_path = directory.join("math.rpl");
    let library_archive = directory.join("libmath.a");
    let mut library_sources = TestSources(HashMap::from([(
        library_source_path.clone(),
        "pub fn add(left: int, right: int) -> int { return left + right; }".to_owned(),
    )]));
    let mut library_diagnostics = DiagCtx::new();
    let identity = CrateIdentity::new("numbers", "numbers-test-v1").unwrap();
    let abi_include = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../library/runtime/c");
    let built = build_library(
        &library_source_path,
        &mut library_sources,
        &mut library_diagnostics,
        &identity,
        &[],
        &library_archive,
        &abi_include,
    )
    .expect("the generic library API should emit and archive a separately compiled crate");

    let interface = decode_interface(&std::fs::read(&built.interface_metadata).unwrap()).unwrap();
    let c_linkage = decode_c_linkage(&std::fs::read(&built.c_linkage_metadata).unwrap()).unwrap();
    let dependency = LibraryDependency {
        interface,
        c_linkage,
        archive: built.archive.clone(),
        required_crates: built.required_crates.clone(),
    };

    let application_path = directory.join("main.rpl");
    let mut application_sources = TestSources(HashMap::from([(
        application_path.clone(),
        "fn main() { numbers::add(20, 22); }".to_owned(),
    )]));
    let mut application_diagnostics = DiagCtx::new();
    let typed = checked_crate_with_dependencies(
        &application_path,
        &mut application_sources,
        &mut application_diagnostics,
        std::slice::from_ref(&dependency.interface),
    )
    .unwrap();
    let application_c = CCodegen::generate_application_with_dependencies(
        &typed,
        std::slice::from_ref(&dependency.c_linkage),
    )
    .unwrap();

    let executable = directory.join("app");
    let mut compiler = Command::new("cc");
    compiler
        .arg("-I")
        .arg(&abi_include)
        .arg("-x")
        .arg("c")
        .arg("-")
        .arg("-x")
        .arg("none")
        .arg(&dependency.archive)
        .arg("-o")
        .arg(&executable)
        .stdin(Stdio::piped());
    let mut child = compiler
        .spawn()
        .expect("a host C compiler must be installed for this test");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(application_c.as_bytes())
        .unwrap();
    let status = child.wait().unwrap();
    assert!(
        status.success(),
        "separately built dependency should link into the consumer"
    );
    assert!(Command::new(executable).status().unwrap().success());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn std_is_checked_and_emitted_as_an_ordinary_library_dependency() {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let std_root = workspace.join("library/std/mod.rpl");
    let mut dependency_build = crate::dependency::DependencyBuild::new(
        &[],
        [],
        [workspace.join("library")],
        workspace.join("library/runtime/c"),
    )
    .expect("dependency build session should initialize");
    let mut std_provider = FileSystemSource;
    let mut std_diagnostics = DiagCtx::new();
    let (std_crate, dependencies) = crate::dependency::check_with_resolver(
        &std_root,
        &mut std_provider,
        &mut std_diagnostics,
        &mut dependency_build,
    )
    .expect("std source should resolve and type-check its core dependency");
    assert_eq!(dependencies.len(), 1);
    assert_eq!(dependencies[0].interface.identity().name(), "core");

    let std_identity = CrateIdentity::new("std", "rupple-std-v1").unwrap();
    let dependency_linkage = dependencies
        .iter()
        .map(|dependency| dependency.c_linkage.clone())
        .collect::<Vec<_>>();
    let std_artifacts = CCodegen::generate_library_with_dependencies(
        &std_crate,
        &std_identity,
        &dependency_linkage,
    )
    .expect("std should use the ordinary library codegen path with core linkage");
    let std_print_symbol = std_artifacts
        .c_linkage
        .functions
        .iter()
        .find(|function| function.path.as_ref() == ["io", "print"])
        .expect("std's public interface should export io::print");
    let core_max_symbol = dependencies[0]
        .c_linkage
        .functions
        .iter()
        .find(|function| function.path.as_ref() == ["cmp", "max"])
        .expect("core should export cmp::max");
    assert!(std_artifacts.implementation.contains("rpl_v1_rt_print_i64"));
    assert!(
        std_artifacts
            .implementation
            .contains(&core_max_symbol.symbol)
    );
    assert!(
        std_artifacts
            .implementation
            .contains(&std_print_symbol.symbol)
    );
    assert!(std_artifacts.header.contains(&std_print_symbol.symbol));

    let app_root = PathBuf::from("app/main.rpl");
    let mut app_provider = TestSources(HashMap::from([(
        app_root.clone(),
        "fn main() { std::io::print(42); }".to_owned(),
    )]));
    let mut app_diagnostics = DiagCtx::new();
    let app = checked_crate_with_dependencies(
        &app_root,
        &mut app_provider,
        &mut app_diagnostics,
        std::slice::from_ref(&std_artifacts.interface),
    )
    .expect("the std call should resolve through its ordinary crate interface");
    let app_c = CCodegen::generate_application_with_dependencies(
        &app,
        std::slice::from_ref(&std_artifacts.c_linkage),
    )
    .expect("application codegen should use the dependency linkage artifact");
    assert!(app_c.contains("#include <ruppletype.h>"));
    assert!(!app_c.contains("#include <rupple_std.h>"));
    assert!(app_c.contains(&std_print_symbol.symbol));
    assert!(!app_c.contains("rpl_v1_rt_print_i64"));
}

#[test]
fn dependency_resolution_requests_std_only_when_a_qualified_call_uses_it() {
    let std_root = PathBuf::from("app/uses_std.rpl");
    let mut std_provider = TestSources(HashMap::from([(
        std_root.clone(),
        "fn main() { if true { std::io::print(1); } }".to_owned(),
    )]));
    let std_interface = CrateInterface::new(
        CrateIdentity::new("std", "test-toolchain").unwrap(),
        vec![InterfaceFunction::new(
            vec!["io".to_owned(), "print".to_owned()],
            vec![Type::Int],
            Type::Unit,
        )],
    )
    .unwrap();
    let mut requested = Vec::new();
    let mut std_diagnostics = DiagCtx::new();
    let typed = checked_crate_with_dependency_resolver(
        &std_root,
        &mut std_provider,
        &mut std_diagnostics,
        |roots| {
            requested = roots.to_vec();
            vec![std_interface]
        },
    )
    .expect("a used std dependency should be passed to the checker");
    assert_eq!(requested, ["std"]);
    assert_eq!(typed.dependencies.len(), 1);

    let plain_root = PathBuf::from("app/standalone.rpl");
    let mut plain_provider = TestSources(HashMap::from([(
        plain_root.clone(),
        "fn main() { let answer: int = 42; }".to_owned(),
    )]));
    let mut requested = Vec::new();
    let mut plain_diagnostics = DiagCtx::new();
    let typed = checked_crate_with_dependency_resolver(
        &plain_root,
        &mut plain_provider,
        &mut plain_diagnostics,
        |roots| {
            requested = roots.to_vec();
            Vec::new()
        },
    )
    .expect("a crate that does not reference dependencies should check alone");
    assert!(requested.is_empty());
    assert!(typed.dependencies.is_empty());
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
