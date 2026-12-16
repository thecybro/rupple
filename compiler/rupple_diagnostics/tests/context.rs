use rupple_diagnostics::{DiagCtx, Diagnostic, Severity, SourceFile};

#[test]
fn source_map_can_retrieve_the_corresponding_source() {
    let source_text = "let x: int = true\n";
    let mut diagnostics = DiagCtx::new();
    let source_id = diagnostics.add_source("sample.rpl", source_text);

    let source = diagnostics.source_map();

    let file = source.file(source_id);

    assert_eq!(file, Some(&SourceFile::new("sample.rpl", source_text)));
}

#[test]
fn adding_source_through_context_gives_distinct_ids() {
    let source_text = "let x: int = false;";
    let mut diagnostics = DiagCtx::new();
    let source_id1 = diagnostics.add_source("main.rpl", source_text);

    let source_id2 = diagnostics.add_source("sample.rpl", source_text);

    assert_ne!(source_id1, source_id2)
}

#[test]
fn emit_stores_diagnostics_in_order() {
    let mut diagnostics = DiagCtx::new();

    let diag1 = Diagnostic {
        severity: Severity::Error,
        code: Some("E101".to_string()),
        message: "expected `bool`, got `int!`".to_string(),
        labels: vec![],
        notes: vec![],
        helps: vec![],
    };

    let diag2 = Diagnostic {
        severity: Severity::Error,
        code: Some("E102".to_string()),
        message: "expected `int`, got `bool!`".to_string(),
        labels: vec![],
        notes: vec![],
        helps: vec![],
    };

    diagnostics.emit(diag1.clone());

    diagnostics.emit(diag2.clone());

    assert_eq!(diagnostics.diagnostics(), vec![diag1, diag2,])

    // fails
    // assert_eq!(
    //     diagnostics.diagnostics(),
    //     vec![
    //         diag2,
    //         diag1,
    //     ]
    // )
}

#[test]
fn has_errors_is_true_only_when_errors_are_present() {
    let mut diagnostics1 = DiagCtx::new();
    let mut diagnostics2 = DiagCtx::new();

    diagnostics1.emit(Diagnostic {
        severity: Severity::Error,
        code: Some("E101".to_string()),
        message: "expected `bool`, got `int!`".to_string(),
        labels: vec![],
        notes: vec![],
        helps: vec![],
    });

    diagnostics2.emit(Diagnostic {
        severity: Severity::Warning,
        code: Some("E101".to_string()),
        message: "expected `bool`, got `int!`".to_string(),
        labels: vec![],
        notes: vec![],
        helps: vec![],
    });

    assert_eq!(diagnostics1.has_errors(), true);

    assert_eq!(diagnostics2.has_errors(), false);
}
