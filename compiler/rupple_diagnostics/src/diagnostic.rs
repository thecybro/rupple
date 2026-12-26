use crate::source::Span;

/// Severity of the diagnostic to be created
/// Note that this will later influence how the renderer
/// renders the diagnostic
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

/// Whether or not the current diagnostic is a primary focus
/// This also influences the renderer
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelStyle {
    Primary,
    Secondary,
}

/// Data related to the label itself
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub span: Span,
    pub message: String,
    pub style: LabelStyle,
}

/// The main diagnostic struct
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: Option<String>,
    pub message: String,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub helps: Vec<String>,
}

/// Note that the methods taking `mut self` consume the diagnostic you might have
/// had before and return the modified one
///
/// Here, each method (unless it returns other than Self) returns the whole modified
/// Diagnostic
impl Diagnostic {
    /// Creates a new error diagnostic
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            code: None,
            message: message.into(),
            labels: Vec::new(),
            notes: Vec::new(),
            helps: Vec::new(),
        }
    }

    /// Adds the code to the diagnostic
    #[must_use]
    pub fn with_code(mut self, code: impl Into<String>) -> Self {
        self.code = Some(code.into());
        self
    }

    /// Adds a label as primary to the diagnostic
    #[must_use]
    pub fn primary_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span,
            message: message.into(),
            style: LabelStyle::Primary,
        });
        self
    }

    /// Adds a label as secondary to the diagnostic
    #[must_use]
    pub fn secondary_label(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span,
            message: message.into(),
            style: LabelStyle::Secondary,
        });
        self
    }

    /// Adds note to the diagnostic
    #[must_use]
    pub fn note(mut self, message: impl Into<String>) -> Self {
        self.notes.push(message.into());
        self
    }

    /// Adds help message to the diagnostic
    #[must_use]
    pub fn help(mut self, message: impl Into<String>) -> Self {
        self.helps.push(message.into());
        self
    }

    /// Render this diagnostic with source excerpts from the supplied map.
    /// This is intentionally plain text; terminal color/style is a presentation
    /// concern for the caller.
    pub fn render(&self, sources: &crate::SourceMap) -> String {
        use std::fmt::Write as _;

        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "note",
        };
        let mut output = format!("{severity}: {}", self.message);

        for label in &self.labels {
            let Some(file) = sources.file(label.span.source) else {
                let _ = write!(
                    output,
                    "\n --> <unknown source>:{}..{}",
                    label.span.start, label.span.end
                );
                if !label.message.is_empty() {
                    let _ = write!(output, "\n  = {}", label.message);
                }
                continue;
            };

            let Some(location) = file.location(label.span.start) else {
                let _ = write!(output, "\n --> {}: invalid source span", file.name());
                continue;
            };

            let _ = write!(
                output,
                "\n --> {}:{}:{}",
                file.name(),
                location.line,
                location.column
            );
            let line_text = file.text().lines().nth(location.line - 1).unwrap_or("");
            let line_number = location.line.to_string();
            let gutter_width = line_number.len();
            let _ = write!(output, "\n {0:>1$} |", "", gutter_width);
            let _ = write!(output, "\n {line_number:>gutter_width$} | {line_text}");

            let line_end = label.span.end.min(file.text().len());
            let end_on_same_line = file
                .location(line_end)
                .is_some_and(|end| end.line == location.line);
            let marked_width = if end_on_same_line {
                file.text()
                    .get(label.span.start..line_end)
                    .map(str::chars)
                    .map_or(1, Iterator::count)
                    .max(1)
            } else {
                line_text
                    .chars()
                    .count()
                    .saturating_sub(location.column.saturating_sub(1))
                    .max(1)
            };
            let _ = write!(
                output,
                "\n {0:>1$} | {2}{3}{4}",
                "",
                gutter_width,
                " ".repeat(location.column.saturating_sub(1)),
                "^".repeat(marked_width),
                if label.message.is_empty() {
                    String::new()
                } else {
                    format!(" {}", label.message)
                }
            );
        }

        for note in &self.notes {
            let _ = write!(output, "\n  = note: {note}");
        }
        for help in &self.helps {
            let _ = write!(output, "\n  = help: {help}");
        }
        output
    }
}

/// Helper method to get diagnostic if you are sure u will have the span
#[must_use]
pub fn diagnostic_at(message: String, span: Span, label: &str) -> Diagnostic {
    diagnostic_optional_span(message, Some(span), label)
}

/// Helper method to get diagnostic if you are not sure whether or not u will have the span
#[must_use]
pub fn diagnostic_optional_span(message: String, span: Option<Span>, label: &str) -> Diagnostic {
    let mut diagnostic = Diagnostic::error(message);
    if let Some(span) = span {
        diagnostic = diagnostic.primary_label(span, label);
    }
    diagnostic
}
