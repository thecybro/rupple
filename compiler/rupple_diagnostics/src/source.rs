#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SourceId(pub usize);

/// To store the location of the characters in the source code
/// and later to use it to display debug info
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub source: SourceId,
    /// UTF-8 byte offsets; end is exculsive
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spanned<T> {
    pub node: T,
    pub span: Span,
}

/// Information about the line and column
/// Column here counts utf-8 characters
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceLocation {
    /// One-based(starting from 1) line and column
    pub line: usize,
    pub column: usize,
}

/// Manages the text of the source file; allowing you to get the exact line & column
/// of the source text; which makes it much easier for diagnostics/error reporting
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    name: String,
    text: String,
    // The offset from which newline starts
    line_starts: Box<[usize]>,
}

/// `SourceMap` owns all the files for one whole program/compilation
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceFile {
    /// Creates a new instance of the `SourceFile` struct
    ///
    /// Since this handles the line counts and stores the filename too;
    /// You can later use this struct instance to get the line/column of
    /// the sourcefile text you had passed when creating the instance
    #[must_use]
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let mut line_starts = vec![0];

        // line = ending with '\n'
        for (offset, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                line_starts.push(offset + 1);
            }
        }

        Self {
            name: name.into(),
            text,
            line_starts: line_starts.into_boxed_slice(),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// This returns the `SourceLocation` struct instance which has information like
    /// the line of the byte offset from the text you had passed to `new()` method of
    /// `SourceFile` earlier
    ///
    /// Note that the '\n' also has its byte offset
    /// ## Example
    /// "
    /// line1\n
    /// line2
    /// "
    ///
    /// Here, byte offset of '1' is 4 and '\n' is 5, so this would return
    /// (`SourceFile` { line: 1, column: 5 }) for '1'\
    /// And (`SourceFile` { line: 1, column: 6 }) for '\n'  
    ///
    /// The reason it's 1 based is to make easier for humans to reason about the position
    #[must_use]
    pub fn location(&self, byte_offset: usize) -> Option<SourceLocation> {
        // If the offset is out of the length of the text we have; we can't return
        // its location
        if byte_offset > self.text.len() || !self.text.is_char_boundary(byte_offset) {
            return None;
        }

        // Get the index of the byte offset
        let line_index = self
            .line_starts
            // Here .partition_point() gives us the index of the next element from
            // the list which satisfies the criteria (eg: line_start <= byte_offset)
            .partition_point(|&line_start| line_start <= byte_offset)
            // Since we have index of the element next to the one that fulfills our criteria
            // we do -1 to get the index of the last element that satiffies our criteria
            // 
            // And since we are looking at lines and not columns, the index we get would
            // be the index of the nearest line
            -1;

        let line_start = self.line_starts[line_index];
        let column = self.text[line_start..byte_offset].chars().count() + 1;

        Some(SourceLocation {
            line: line_index + 1,
            column,
        })
    }
}

impl SourceMap {
    /// Add a newfile to the source; here, a file is represented by its id
    pub fn add_file(&mut self, name: impl Into<String>, text: impl Into<String>) -> SourceId {
        let id = SourceId(self.files.len());
        self.files.push(SourceFile::new(name, text));
        id
    }

    /// Returns the info about the file (see [`SourceFile`]) from its id
    #[must_use]
    pub fn file(&self, id: SourceId) -> Option<&SourceFile> {
        self.files.get(id.0)
    }

    /// Returns the exact location (see [`SourceLocation`]) of the start of
    /// the span
    #[must_use]
    pub fn location(&self, span: Span) -> Option<SourceLocation> {
        self.file(span.source)?.location(span.start)
    }
}
