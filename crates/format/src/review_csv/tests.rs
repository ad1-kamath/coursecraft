use super::*;

fn sample_row() -> ReviewCommentRow {
    ReviewCommentRow {
        id: "c1".to_owned(),
        reply_to: String::new(),
        slide_id: "s1".to_owned(),
        slide: "Slide 1: Welcome".to_owned(),
        layer: String::new(),
        x: Some(120.5),
        y: Some(40.0),
        time_ms: Some(1500),
        reviewer: "Pat".to_owned(),
        date: "2026-12-21T10:30:00Z".to_owned(),
        comment: "Fix the spelling here".to_owned(),
        status: ReviewStatus::Open,
        course_id: "course-1".to_owned(),
        course_version: "1.2".to_owned(),
    }
}

const HEADER: &str = "comment_id,reply_to,slide_id,slide,layer,x,y,time_ms,reviewer,date,comment,status,course_id,course_version";

#[test]
fn m105_s2_round_trip_through_writer_and_reader() {
    let mut second = sample_row();
    second.id = "c2".to_owned();
    second.reply_to = "c1".to_owned();
    second.x = None;
    second.y = None;
    second.time_ms = None;
    second.status = ReviewStatus::WontFix;
    second.layer = "layer-9".to_owned();
    second.comment = "Thanks, \"quoted\", with a comma\nand a second line".to_owned();
    let rows = vec![sample_row(), second];

    let bytes = write_review_csv(&rows).expect("write");
    assert!(bytes.starts_with(&[0xef, 0xbb, 0xbf]), "UTF-8 BOM first");
    let parsed = parse_review_csv(&bytes).expect("parse");
    assert_eq!(parsed.format_version, REVIEW_CSV_FORMAT_VERSION);
    assert_eq!(parsed.delimiter, ',');
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.rows, rows);
}

#[test]
fn m105_s2_writer_uses_crlf_quoting_and_empty_file_is_header_only() {
    let empty = write_review_csv(&[]).expect("write empty");
    let expected = format!("\u{feff}{HEADER}\r\n");
    assert_eq!(empty, expected.as_bytes());

    let mut row = sample_row();
    row.comment = "Hello, \"world\"".to_owned();
    let bytes = write_review_csv(&[row]).expect("write");
    let text = String::from_utf8(bytes).expect("writer output is UTF-8");
    assert!(
        text.contains("\"Hello, \"\"world\"\"\""),
        "RFC 4180 quoting: {text:?}"
    );
    assert!(text.ends_with("\r\n"), "CRLF endings");
    assert!(
        !text.replace("\r\n", "").contains('\n'),
        "no bare LF: {text:?}"
    );
    assert_eq!(text.matches("\r\n").count(), 2, "header plus one row");
}

#[test]
fn m105_s2_excel_resave_semicolons_bom_quotes_and_trailing_columns() {
    // As Excel re-saves the file in a semicolon locale: BOM, semicolons,
    // quoted fields holding semicolons and decimal commas, extra trailing
    // empty columns, mixed line endings, and a trailing blank line.
    let text = "\u{feff}comment_id;reply_to;slide_id;slide;layer;x;y;time_ms;reviewer;date;comment;status;course_id;course_version;;;\r\n\
         c1;;s1;\"Slide 1: Welcome\";;12,5;40;1500;Pat;2026-12-21T10:30:00Z;\"Fix; this, please\";open;course-1;1.2;;;\n\
         c2;c1;s2;;;;;;Sam;;\"Second comment\";fixed;course-1;1.2;;;\r\n\
         \r\n";
    let parsed = parse_review_csv(text.as_bytes()).expect("parse Excel file");
    assert_eq!(parsed.delimiter, ';');
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.rows.len(), 2);
    assert_eq!(parsed.rows[0].x, Some(12.5));
    assert_eq!(parsed.rows[0].y, Some(40.0));
    assert_eq!(parsed.rows[0].comment, "Fix; this, please");
    assert_eq!(parsed.rows[0].slide, "Slide 1: Welcome");
    assert_eq!(parsed.rows[1].reply_to, "c1");
    assert_eq!(parsed.rows[1].status, ReviewStatus::Fixed);
    assert_eq!(parsed.rows[1].x, None);
    assert_eq!(parsed.rows[1].time_ms, None);
    assert_eq!(parsed.rows[1].reviewer, "Sam");
}

#[test]
fn m105_s2_formula_cells_are_escaped_by_writer_and_unescaped_by_reader() {
    let mut rows = Vec::new();
    for (index, text) in [
        "=SUM(A1:A2)",
        "+2+2",
        "-5 degrees",
        "@mention the team",
        "\ttabbed",
        "\rcarriage first",
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = sample_row();
        row.id = format!("c{index}");
        row.comment = text.to_owned();
        rows.push(row);
    }
    let bytes = write_review_csv(&rows).expect("write");
    let text = String::from_utf8(bytes.clone()).expect("UTF-8");
    for escaped in ["'=SUM", "'+2+2", "'-5 degrees", "'@mention", "'\ttabbed"] {
        assert!(
            text.contains(escaped),
            "missing escape {escaped:?} in {text:?}"
        );
    }
    let parsed = parse_review_csv(&bytes).expect("parse");
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    let comments: Vec<&str> = parsed.rows.iter().map(|r| r.comment.as_str()).collect();
    assert_eq!(
        comments,
        vec![
            "=SUM(A1:A2)",
            "+2+2",
            "-5 degrees",
            "@mention the team",
            "\ttabbed",
            "\rcarriage first"
        ]
    );

    // Hand-written file: the guard is removed only where the writer adds it.
    let hand = format!(
        "{HEADER}\nc1,,s1,,,,,,Pat,, '=not-a-formula and words,,,\nc2,,s1,,,,,,Pat,,'@mention,open,,\nc3,,s1,,,,,,Pat,,plain ' text,open,,\n"
    );
    let parsed = parse_review_csv(hand.as_bytes()).expect("parse hand file");
    assert_eq!(parsed.rows.len(), 3, "errors: {:?}", parsed.errors);
    assert_eq!(parsed.rows[0].comment, " '=not-a-formula and words");
    assert_eq!(parsed.rows[1].comment, "@mention");
    assert_eq!(parsed.rows[2].comment, "plain ' text");
}

#[test]
fn m105_s2_arabic_japanese_and_emoji_text_round_trip() {
    let mut row = sample_row();
    row.reviewer = "ليلى".to_owned();
    row.comment = "مرحبا بالعالم — 日本語のコメントです 🎓✨ Emoji: 🧪 and ñoño.".to_owned();
    row.slide = "Slide 2: 温室効果ガス".to_owned();
    let bytes = write_review_csv(&[row.clone()]).expect("write");
    let parsed = parse_review_csv(&bytes).expect("parse");
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.rows, vec![row]);
}

#[test]
fn m105_s2_utf16_excel_unicode_text_reads_with_and_without_bom() {
    let text = format!(
        "{HEADER}\r\nc1,,s1,Slide 1: Welcome,,10,20,0,Pat,2026-12-21T10:30:00Z,Unicode comment 🎓,open,course-1,1.2\r\n"
    );
    let mut le = vec![0xff, 0xfe];
    for unit in text.encode_utf16() {
        le.extend_from_slice(&unit.to_le_bytes());
    }
    let parsed = parse_review_csv(&le).expect("parse UTF-16LE with BOM");
    assert_eq!(parsed.rows.len(), 1);
    assert_eq!(parsed.rows[0].comment, "Unicode comment 🎓");

    let mut be = vec![0xfe, 0xff];
    for unit in text.encode_utf16() {
        be.extend_from_slice(&unit.to_be_bytes());
    }
    let parsed = parse_review_csv(&be).expect("parse UTF-16BE with BOM");
    assert_eq!(parsed.rows[0].id, "c1");

    let bomless: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let parsed = parse_review_csv(&bomless).expect("parse BOM-less UTF-16LE");
    assert_eq!(parsed.rows[0].comment, "Unicode comment 🎓");

    // Odd trailing byte and lone surrogate are clear errors, never panics.
    let mut odd = le.clone();
    odd.push(0x61);
    assert!(matches!(
        parse_review_csv(&odd),
        Err(ReviewCsvError::InvalidEncoding(_))
    ));
    let lone_surrogate: Vec<u8> = vec![0xff, 0xfe, 0x61, 0x00, 0x00, 0xd8];
    assert!(matches!(
        parse_review_csv(&lone_surrogate),
        Err(ReviewCsvError::InvalidEncoding(_))
    ));
    // Not UTF-8 and not UTF-16.
    assert!(matches!(
        parse_review_csv(&[0x61, 0x80, 0xff, 0x62]),
        Err(ReviewCsvError::InvalidEncoding(_))
    ));
}

#[test]
fn m105_s2_hundred_thousand_rows_under_the_cap() {
    let mut text = String::with_capacity(9_000_000);
    text.push_str(HEADER);
    text.push('\n');
    for index in 0..100_000 {
        text.push_str(&format!(
            "c{index},,s1,Slide 1,,1,2,0,Reviewer,2026-01-01T00:00:00Z,Comment {index},open,course,1\n"
        ));
    }
    let parsed = parse_review_csv(text.as_bytes()).expect("parse 100k rows");
    assert!(
        parsed.errors.is_empty(),
        "first errors: {:?}",
        &parsed.errors[..3.min(parsed.errors.len())]
    );
    assert_eq!(parsed.rows.len(), 100_000);
    assert_eq!(parsed.rows[99_999].id, "c99999");
    assert_eq!(parsed.rows[99_999].comment, "Comment 99999");
}

#[test]
fn m105_s2_broken_quoting_is_a_per_row_error_with_row_number() {
    // Unterminated quote on the last row: earlier rows survive.
    let text =
        format!("{HEADER}\nc1,,s1,,,,,,Pat,,Fine,open,,\nc2,,s1,,,,,,Pat,,\"never closed,open,,\n");
    let parsed = parse_review_csv(text.as_bytes()).expect("parse");
    assert_eq!(parsed.rows.len(), 1);
    assert_eq!(parsed.rows[0].id, "c1");
    assert_eq!(parsed.errors.len(), 1, "errors: {:?}", parsed.errors);
    assert_eq!(parsed.errors[0].row, 3);
    assert!(
        parsed.errors[0].message.contains("never closed"),
        "{:?}",
        parsed.errors[0]
    );

    // Quote inside an unquoted field, then a good row still reads.
    let text = format!(
        "{HEADER}\nc1,,s1,,,,,,Pat,,say \"hi\" there,open,,\nc2,,s1,,,,,,Pat,,All good,open,,\n"
    );
    let parsed = parse_review_csv(text.as_bytes()).expect("parse");
    assert_eq!(parsed.rows.len(), 1);
    assert_eq!(parsed.rows[0].id, "c2");
    assert_eq!(parsed.errors.len(), 1);
    assert_eq!(parsed.errors[0].row, 2);
}

#[test]
fn m105_s2_nul_bytes_are_a_per_row_error_never_a_panic() {
    let mut bytes = format!("{HEADER}\nc1,,s1,,,,,,Pat,,has a NUL inside,open,,\n").into_bytes();
    let position = bytes.iter().position(|b| *b == b'N').expect("find marker");
    bytes[position] = 0;
    bytes.extend_from_slice(b"c2,,s1,,,,,,Pat,,Clean row,open,,\n");
    let parsed = parse_review_csv(&bytes).expect("parse");
    assert_eq!(parsed.rows.len(), 1);
    assert_eq!(parsed.rows[0].id, "c2");
    assert_eq!(parsed.errors.len(), 1);
    assert_eq!(parsed.errors[0].row, 2);
    assert!(
        parsed.errors[0].message.contains("control"),
        "{:?}",
        parsed.errors[0]
    );
}

#[test]
fn m105_s2_size_cap_refuses_before_reading_a_huge_claim() {
    // A stream claiming 1 GiB: the reader takes at most cap + 1 bytes and
    // refuses, instead of reading the claim.
    let claim = std::io::repeat(b'a').take(1024 * 1024 * 1024);
    match parse_review_csv_reader(claim, &ReviewCsvLimits::default()) {
        Err(ReviewCsvError::TooLarge) => {}
        other => panic!("expected TooLarge, got {other:?}"),
    }
    // Same for an in-memory slice just over the cap.
    let over = vec![b'a'; MAX_REVIEW_CSV_BYTES + 1];
    assert!(matches!(
        parse_review_csv(&over),
        Err(ReviewCsvError::TooLarge)
    ));
}

#[test]
fn m105_s2_unknown_columns_ignored_missing_optional_columns_allowed() {
    // Only the required headers plus two optional ones, an unknown column
    // in the middle, and a repeated known header (first one wins).
    let text = "Comment_Id,slide_id,comment,mystery,comment_id,status\n\
                c1,s1,Hello,mystery value,SHOULD NOT WIN,fixed\n\
                c2,s1,Second,,also ignored,WONTFIX\n";
    let parsed = parse_review_csv(text.as_bytes()).expect("parse");
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.rows[0].id, "c1");
    assert_eq!(parsed.rows[0].status, ReviewStatus::Fixed);
    assert_eq!(parsed.rows[0].reviewer, "");
    assert_eq!(parsed.rows[0].x, None);
    assert_eq!(parsed.rows[1].status, ReviewStatus::WontFix);

    // A required header missing is fatal for the file.
    let text = "comment_id,slide_id\nc1,s1\n";
    assert!(matches!(
        parse_review_csv(text.as_bytes()),
        Err(ReviewCsvError::MissingColumn(ref name)) if name == "comment"
    ));
    assert!(matches!(
        parse_review_csv(b""),
        Err(ReviewCsvError::MissingHeader)
    ));
}

#[test]
fn m105_s2_bad_values_are_per_row_errors_and_good_rows_survive() {
    let text = format!(
        "{HEADER}\n\
         , ,s1,,,,,,Pat,,No id,open,,\n\
         c2,,,,,,,,Pat,,No slide id,open,,\n\
         c3,,s1,,,not-a-number,2,0,Pat,,Bad x,open,,\n\
         c4,,s1,,,1,2,-5,Pat,,Bad time,open,,\n\
         c5,,s1,,,1,2,0,Pat,,Bad status,pending,,\n\
         c6,,s1,,,1,2,0,Pat,,,open,,\n\
         c7,,s1,,,1,2,0,Pat,,All good,open,,\n"
    );
    let parsed = parse_review_csv(text.as_bytes()).expect("parse");
    assert_eq!(parsed.rows.len(), 1);
    assert_eq!(parsed.rows[0].id, "c7");
    assert_eq!(parsed.errors.len(), 6, "errors: {:?}", parsed.errors);
    assert_eq!(parsed.errors[0].row, 2);
    assert_eq!(parsed.errors[5].row, 7);
}

#[test]
fn m105_s2_quoted_newlines_and_cr_lf_endings() {
    let text = format!(
        "{HEADER}\rc1,,s1,,,,,,Pat,,\"line one\nline two\r\nline three\",open,,\rc2,,s1,,,,,,Pat,,Next,open,,\r"
    );
    let parsed = parse_review_csv(text.as_bytes()).expect("parse");
    assert!(parsed.errors.is_empty(), "errors: {:?}", parsed.errors);
    assert_eq!(parsed.rows.len(), 2);
    assert_eq!(parsed.rows[0].comment, "line one\nline two\r\nline three");
    assert_eq!(parsed.rows[1].id, "c2");
}

#[test]
fn m105_s2_status_spellings_normalize() {
    for (cell, want) in [
        ("open", ReviewStatus::Open),
        ("OPEN", ReviewStatus::Open),
        ("", ReviewStatus::Open),
        ("Fixed", ReviewStatus::Fixed),
        ("won't fix", ReviewStatus::WontFix),
        ("wont fix", ReviewStatus::WontFix),
        ("won't_fix", ReviewStatus::WontFix),
        ("won’t fix", ReviewStatus::WontFix),
    ] {
        assert_eq!(ReviewStatus::parse(cell), Some(want), "cell {cell:?}");
    }
    assert_eq!(ReviewStatus::parse("pending"), None);
}

#[test]
fn m105_s2_writer_refuses_cells_its_reader_would_reject() {
    let mut row = sample_row();
    row.comment = "bad\u{0}cell".to_owned();
    assert!(matches!(
        write_review_csv(&[row]),
        Err(ReviewCsvError::InvalidCell(_))
    ));

    let mut row = sample_row();
    row.comment = String::new();
    assert!(matches!(
        write_review_csv(&[row]),
        Err(ReviewCsvError::InvalidCell(_))
    ));

    let mut row = sample_row();
    row.x = Some(f64::NAN);
    assert!(matches!(
        write_review_csv(&[row]),
        Err(ReviewCsvError::InvalidCell(_))
    ));

    let limits = ReviewCsvLimits {
        max_rows: 1,
        ..ReviewCsvLimits::default()
    };
    assert!(matches!(
        write_review_csv_with_limits(&[sample_row(), sample_row()], &limits),
        Err(ReviewCsvError::TooManyRows)
    ));
    assert!(matches!(
        parse_review_csv_with_limits(
            HEADER.as_bytes(),
            &ReviewCsvLimits {
                max_rows: 0,
                ..ReviewCsvLimits::default()
            }
        )
        .map(|docs| docs.rows.len()),
        Ok(0)
    ));
}

#[test]
fn m105_s2_row_cap_is_fatal_with_custom_limits() {
    let limits = ReviewCsvLimits {
        max_rows: 1,
        ..ReviewCsvLimits::default()
    };
    let text = format!("{HEADER}\nc1,,s1,,,,,,Pat,,One,open,,\nc2,,s1,,,,,,Pat,,Two,open,,\n");
    assert!(matches!(
        parse_review_csv_with_limits(text.as_bytes(), &limits),
        Err(ReviewCsvError::TooManyRows)
    ));
}

#[test]
fn bounded_records_and_excel_text() {
    let limits = ReviewCsvLimits {
        max_rows: 2,
        max_columns: 14,
        max_cell_bytes: 32,
        ..Default::default()
    };
    let text = format!(
        "{HEADER}\n{}{}\n{}\n",
        "\n".repeat(1_000_000),
        ",".repeat(100_000),
        "x".repeat(100_000)
    );
    let parsed = parse_review_csv_with_limits(text.as_bytes(), &limits).expect("valid fixture");
    assert_eq!(parsed.errors.len(), 2);
    assert_eq!(parsed.errors[0].row, 1_000_002);
    let text = "\u{feff}comment_id\tslide_id\tcomment\tstatus\nc\ts\t\"عربي\t日本\n語\"\topen";
    let bytes: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(
        parse_review_csv(&bytes).expect("valid fixture").rows[0].comment,
        "عربي\t日本\n語"
    );
}

#[test]
fn exact_encoded_and_logical_limits() {
    for lead in ['=', '+', '-', '@', '\t', '\r'] {
        for count in 0..4 {
            let mut row = sample_row();
            row.comment = format!("{}{lead}\"{}", "'".repeat(count), "a".repeat(30 - count));
            let rows = [row];
            let bytes = write_review_csv(&rows).expect("valid fixture");
            let mut limits = ReviewCsvLimits {
                max_cell_bytes: 32,
                max_bytes: bytes.len(),
                ..Default::default()
            };
            assert_eq!(
                write_review_csv_with_limits(&rows, &limits).expect("valid fixture"),
                bytes
            );
            assert_eq!(
                parse_review_csv_with_limits(&bytes, &limits)
                    .expect("valid fixture")
                    .rows,
                rows
            );
            let excel = String::from_utf8(bytes)
                .expect("valid fixture")
                .replace(',', ";");
            assert_eq!(
                parse_review_csv(excel.as_bytes())
                    .expect("valid fixture")
                    .rows,
                rows
            );
            limits.max_bytes -= 1;
            assert!(write_review_csv_with_limits(&rows, &limits).is_err());
            limits.max_bytes = 3;
            assert!(write_review_csv_with_limits(&[], &limits).is_err());
        }
    }
}

#[test]
fn feedback_read_stops_at_sentinel_and_counts_decoded_bytes() {
    let mut reader = std::io::repeat(0).take(MAX_REVIEW_CSV_BYTES as u64 + 10);
    assert!(matches!(
        read_feedback_text(&mut reader, MAX_REVIEW_CSV_BYTES),
        Err(ReviewCsvError::TooLarge)
    ));
    assert_eq!(reader.limit(), 9);
    let utf16 = [255, 254, 0, 78, 0, 78, 0, 78];
    assert!(matches!(
        read_feedback_text(&utf16[..], 8),
        Err(ReviewCsvError::TooLarge)
    ));
}

#[test]
fn hunt0190_a_delimiter_tie_between_tab_and_semicolon_is_comma() {
    // Spec: the more frequent delimiter wins and a tie is a comma.
    // The header has 14 commas, and one unknown column holding 15 tabs and
    // 15 semicolons (a tie above the comma count): comma must still win.
    let unknown = format!("{}{}", "\t".repeat(15), ";".repeat(15));
    let header = format!("{HEADER},{unknown}");
    let text = format!("{header}\nc1,,s1,,,,,,Pat,,Hello,open,,\n");
    let parsed = parse_review_csv(text.as_bytes()).expect("comma wins the tie");
    assert_eq!(parsed.delimiter, ',');
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    assert_eq!(parsed.rows.len(), 1);
}

#[test]
fn hunt0190_a_writer_refuses_c1_control_character() {
    let mut row = sample_row();
    row.comment = "has\u{85}control".to_owned();
    assert!(
        write_review_csv(&[row]).is_err(),
        "spec: writer refuses a cell containing a control character"
    );
}

#[test]
fn m105_b4_noncharacters_round_trip_and_reader_refuses_c1() {
    // U+FFFE is not a control character: writer emits it, reader takes
    // it back. C1 controls are refused the same way on both sides.
    let mut row = sample_row();
    row.comment = "pasted\u{fffe}text".to_owned();
    let bytes = write_review_csv(&[row]).expect("writer emits noncharacter");
    let parsed = parse_review_csv(&bytes).expect("reader takes noncharacter back");
    assert_eq!(parsed.rows.len(), 1);
    assert_eq!(parsed.rows[0].comment, "pasted\u{fffe}text");
    let text = format!("{HEADER}\nc1,,s1,,,,,,Pat,,has\u{85}control,open,,\n");
    let parsed = parse_review_csv(text.as_bytes()).expect("file still parses");
    assert!(parsed.rows.is_empty(), "{parsed:?}");
    assert_eq!(parsed.error_count, 1, "{parsed:?}");
}
