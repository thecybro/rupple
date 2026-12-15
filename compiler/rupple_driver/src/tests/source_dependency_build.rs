use std::{
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use rupple_frontend::{CrateIdentity, DiagCtx};

use crate::{
    dependency::{DependencyBuild, check_with_resolver},
    library::write_library_artifacts,
    source::FileSystemSource,
};

#[test]
fn compiled_library_requirements_resolve_source_dependencies_transitively() {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let directory = std::env::temp_dir().join(format!(
        "rupple-source-closure-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source_directory = directory.join("sources");
    let crate_directory = source_directory.join("mathx");
    let wrapper_root = directory.join("wrapper.rpl");
    let wrapper_archive = directory.join("libwrapper.a");
    std::fs::create_dir_all(&crate_directory).unwrap();
    std::fs::write(
        crate_directory.join("rupple-crate.meta"),
        "format=rupple-source-crate-v1\nname=mathx\nid=mathx-test-v1\nroot=mod.rpl\n",
    )
    .unwrap();
    std::fs::write(
        crate_directory.join("mod.rpl"),
        "pub fn answer() -> int { return 42; }",
    )
    .unwrap();
    std::fs::write(
        &wrapper_root,
        "pub fn call() -> int { return mathx::answer(); }",
    )
    .unwrap();

    let mut first_build = DependencyBuild::new(
        &[],
        [],
        [source_directory.clone()],
        workspace.join("library/runtime/c"),
    )
    .unwrap();
    let mut provider = FileSystemSource;
    let mut diagnostics = DiagCtx::new();
    let (typed_wrapper, dependencies) = check_with_resolver(
        &wrapper_root,
        &mut provider,
        &mut diagnostics,
        &mut first_build,
    )
    .unwrap();
    let wrapper = write_library_artifacts(
        &typed_wrapper,
        &CrateIdentity::new("wrapper", "wrapper-test-v1").unwrap(),
        &dependencies,
        &wrapper_archive,
        &workspace.join("library/runtime/c"),
    )
    .unwrap();
    assert_eq!(
        wrapper.required_crates.as_ref(),
        [CrateIdentity::new("mathx", "mathx-test-v1").unwrap()]
    );
    drop(first_build);

    let mut downstream_build = DependencyBuild::new(
        &[wrapper_archive],
        [],
        [source_directory],
        workspace.join("library/runtime/c"),
    )
    .unwrap();
    let resolved = downstream_build.resolve(&["wrapper".to_owned()]).unwrap();
    assert_eq!(resolved.len(), 2);
    assert_eq!(resolved[0].interface.identity().name(), "wrapper");
    assert_eq!(resolved[1].interface.identity().name(), "mathx");
    assert!(resolved[1].archive.is_file());
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn referenced_source_crate_is_compiled_to_a_temporary_library_artifact() {
    let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let include_directory = workspace.join("library/runtime/c");
    let directory = std::env::temp_dir().join(format!(
        "rupple-source-dependency-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source_directory = directory.join("sources");
    let crate_directory = source_directory.join("mathx");
    let app_path = directory.join("main.rpl");
    std::fs::create_dir_all(&crate_directory).unwrap();
    std::fs::write(
        crate_directory.join("rupple-crate.meta"),
        "format=rupple-source-crate-v1\nname=mathx\nid=mathx-test-v1\nroot=mod.rpl\n",
    )
    .unwrap();
    std::fs::write(
        crate_directory.join("mod.rpl"),
        "pub fn answer() -> int { return 42; }",
    )
    .unwrap();
    std::fs::write(&app_path, "fn main() { mathx::answer(); }").unwrap();

    let mut dependency_build =
        DependencyBuild::new(&[], [], [source_directory], include_directory).unwrap();
    let mut provider = FileSystemSource;
    let mut diagnostics = DiagCtx::new();
    let (_, dependencies) = check_with_resolver(
        &app_path,
        &mut provider,
        &mut diagnostics,
        &mut dependency_build,
    )
    .unwrap();

    assert_eq!(dependencies.len(), 1);
    assert_eq!(dependencies[0].interface.identity().name(), "mathx");
    assert!(dependencies[0].archive.is_file());
    assert!(dependency_build.uses_toolchain_sources());
    drop(dependency_build);
    assert!(!dependencies[0].archive.exists());
    std::fs::remove_dir_all(directory).unwrap();
}
