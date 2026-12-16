use rupple_diagnostics::*;

#[test]
fn maps_byte_offsets_to_one_based_locations() {
    let source = SourceFile::new("main.rpl", "first_line\nsecond");

    assert_eq!(
        source.location(5),
        Some(SourceLocation { line: 1, column: 6 })
    );

    assert_eq!(
        source.location(10),
        Some(SourceLocation {
            line: 1,
            column: 11
        })
    );

    assert_eq!(
        source.location(16),
        Some(SourceLocation { line: 2, column: 6 })
    );

    assert_eq!(
        source.location(17),
        Some(SourceLocation { line: 2, column: 7 })
    );

    assert_eq!(source.location(18), None,)
}

#[test]
fn counts_columns_by_characters_not_utf8_bytes() {
    // Here, é takes up 2 bytes but is one character,
    // so it should be treated as a single character
    // despite being of 2 bytes
    let source = SourceFile::new("main.rpl", "a\néx");

    assert_eq!(
        source.location(4),
        Some(SourceLocation { line: 2, column: 2 })
    )
}
