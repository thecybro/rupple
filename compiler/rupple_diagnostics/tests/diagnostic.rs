use rupple_diagnostics::*;

#[test]
fn correctly_creates_error_diagnostic() {
    let source_id = SourceMap::default().add_file("sample.rpl", "let x: int = true;");

    let diag = Diagnostic::error("mismatched types")
        .with_code("E0308")
        .primary_label(
            Span {
                source: source_id,
                start: 13,
                end: 17,
            },
            "expected `int`, found `bool`!",
        );

    assert_eq!(
        diag,
        Diagnostic {
            severity: Severity::Error,
            code: Some("E0308".to_string()),
            message: "mismatched types".to_string(),
            labels: vec![Label {
                span: Span {
                    source: source_id,
                    start: 13,
                    end: 17
                },
                message: "expected `int`, found `bool`!".to_string(),
                style: LabelStyle::Primary
            }],
            notes: vec![],
            helps: vec![]
        }
    );

    let diag2 = diag
        .secondary_label(
            Span {
                source: source_id,
                start: 7,
                end: 10,
            },
            "binding is declared as `int` here!",
        )
        .help("use a number instead of `true`!");

    assert_eq!(
        diag2,
        Diagnostic {
            severity: Severity::Error,
            code: Some("E0308".to_string()),
            message: "mismatched types".to_string(),
            labels: vec![
                Label {
                    span: Span {
                        source: source_id,
                        start: 13,
                        end: 17
                    },
                    message: "expected `int`, found `bool`!".to_string(),
                    style: LabelStyle::Primary
                },
                Label {
                    span: Span {
                        source: source_id,
                        start: 7,
                        end: 10
                    },
                    message: "binding is declared as `int` here!".to_string(),
                    style: LabelStyle::Secondary
                }
            ],
            notes: vec![],
            helps: vec!["use a number instead of `true`!".to_string()]
        }
    );
}

#[test]
fn renders_diagnostic_with_source_location_and_excerpt() {
    let source_text = "fn main() {\n    nope\n}\n";
    let mut sources = SourceMap::default();
    let source_id = sources.add_file("sample.rpl", source_text);
    let start = source_text.find("nope").unwrap();
    let diagnostic = Diagnostic::error("unknown name").primary_label(
        Span {
            source: source_id,
            start,
            end: start + "nope".len(),
        },
        "not found in this scope",
    );

    let rendered = diagnostic.render(&sources);
    assert!(rendered.contains("error: unknown name"));
    assert!(rendered.contains("sample.rpl:2:5"));
    assert!(rendered.contains("    nope"));
    assert!(rendered.contains("^^^^ not found in this scope"));
}
