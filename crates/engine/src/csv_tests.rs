//! Tests for `bank.import_csv`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coursecraft_course::{Course, QuestionKind, Severity};
use serde_json::json;

use crate::Session;
use crate::commands::{MAX_CSV_BYTES, MAX_CSV_ROWS, parse_csv};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");
const TEMPLATE: &str = include_str!("../../../examples/questions.csv");

fn session() -> Session {
    Session::new(Course::from_json(HELLO).unwrap())
}

fn import(s: &mut Session, csv: &str) -> Result<serde_json::Value, String> {
    s.execute("bank.import_csv", &json!({"csv": csv}))
        .map_err(|e| e.to_string())
}

#[test]
fn the_template_imports_one_question_of_each_type() {
    let mut s = session();
    let before = s.undo_len();
    let result = import(&mut s, TEMPLATE).unwrap();
    assert_eq!(result["imported"], 4);
    assert_eq!(s.undo_len(), before + 1, "one undo step");
    let bank = s.course.banks.last().unwrap();
    assert_eq!(bank.slides.len(), 4);
    let kinds: Vec<QuestionKind> = bank
        .slides
        .iter()
        .map(|sl| sl.question.as_ref().unwrap().kind)
        .collect();
    assert_eq!(
        kinds,
        [
            QuestionKind::MultipleChoice,
            QuestionKind::MultipleResponse,
            QuestionKind::TrueFalse,
            QuestionKind::FillIn
        ]
    );
    let q = |i: usize| bank.slides[i].question.as_ref().unwrap();
    assert_eq!(q(0).choices.len(), 4);
    assert!(q(0).choices[0].correct && !q(0).choices[1].correct);
    assert_eq!(q(1).choices.iter().filter(|c| c.correct).count(), 2, "1;3");
    assert!(q(2).prompt.contains("goggles"), "quoted comma kept");
    assert_eq!(q(3).accepted, ["112", "one one two"]);
    assert_eq!(q(1).points, 20);
    assert!(
        !s.course
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Error)
    );
    s.undo().unwrap();
    assert_eq!(
        s.course.banks.len(),
        Course::from_json(HELLO).unwrap().banks.len()
    );
}

#[test]
fn numeric_rows_import_their_conditions() {
    use coursecraft_course::{NumericAnswer, NumericCondition};
    let mut s = session();
    let csv = "type,question,correct,points\nnumeric,How many legs?,8,10\nnumeric,Temperature?,>5;<=100;10:20;!=7,5\n";
    import(&mut s, csv).unwrap();
    let bank = s.course.banks.last().unwrap();
    assert_eq!(bank.slides.len(), 2);
    let q = |i: usize| bank.slides[i].question.as_ref().unwrap();
    assert_eq!(q(0).kind, QuestionKind::Numeric);
    assert_eq!(
        q(0).numeric_answers,
        [NumericAnswer {
            condition: NumericCondition::EqualTo,
            value: 8.0,
            upper: None,
        }]
    );
    assert_eq!(
        q(1).numeric_answers,
        [
            NumericAnswer {
                condition: NumericCondition::GreaterThan,
                value: 5.0,
                upper: None,
            },
            NumericAnswer {
                condition: NumericCondition::LessThanOrEqual,
                value: 100.0,
                upper: None,
            },
            NumericAnswer {
                condition: NumericCondition::Between,
                value: 10.0,
                upper: Some(20.0),
            },
            NumericAnswer {
                condition: NumericCondition::NotEqualTo,
                value: 7.0,
                upper: None,
            },
        ]
    );
    assert_eq!(q(1).points, 5);
    assert!(
        !s.course
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Error)
    );

    // A reversed range is a row problem and imports nothing.
    let mut s = session();
    let before = s.course.clone();
    let err = import(&mut s, "type,question,correct\nnumeric,Range?,20:10\n").unwrap_err();
    assert!(err.contains("starts above its end"), "{err}");
    assert_eq!(s.course, before);
}

#[test]
fn word_bank_rows_import_sentence_distractors_and_reuse() {
    let mut s = session();
    let csv = "type,question,correct,reuse\nword_bank,The cat {sat} and the dog {ran}.,slept;jumped,false\nword_bank,We {go} now.,,true\n";
    import(&mut s, csv).unwrap();
    let bank = s.course.banks.last().unwrap();
    assert_eq!(bank.slides.len(), 2);
    let q = |i: usize| bank.slides[i].question.as_ref().unwrap();
    assert_eq!(q(0).kind, QuestionKind::WordBank);
    assert_eq!(q(0).word_bank_text, "The cat {sat} and the dog {ran}.");
    assert_eq!(q(0).word_bank_blanks(), ["sat", "ran"]);
    assert_eq!(q(0).word_bank_distractors, ["slept", "jumped"]);
    assert!(!q(0).word_bank_reuse);
    assert_eq!(q(0).word_bank_words(), ["sat", "ran", "slept", "jumped"]);
    assert!(q(1).word_bank_reuse);
    assert!(q(1).word_bank_distractors.is_empty());
    assert!(
        !s.course
            .validate()
            .iter()
            .any(|i| i.severity == Severity::Error)
    );

    // A sentence without blanks is a row problem and imports nothing.
    let mut s = session();
    let before = s.course.clone();
    let err = import(
        &mut s,
        "type,question,correct\nword_bank,No blanks here.,slept\n",
    )
    .unwrap_err();
    assert!(err.contains("needs 1 to 20 blanks"), "{err}");
    assert_eq!(s.course, before);
}

#[test]
fn a_named_bank_is_reused_by_title() {
    let mut s = session();
    let params = json!({"csv": TEMPLATE, "bank": "Quiz A"});
    s.execute("bank.import_csv", &params).unwrap();
    s.execute("bank.import_csv", &params).unwrap();
    let banks: Vec<_> = s
        .course
        .banks
        .iter()
        .filter(|b| b.title == "Quiz A")
        .collect();
    assert_eq!(banks.len(), 1);
    assert_eq!(banks[0].slides.len(), 8);
}

#[test]
fn every_problem_is_listed_with_its_row_and_nothing_is_imported() {
    let mut s = session();
    let before = s.course.clone();
    let csv = "type,question,choice1,choice2,choice3,choice4,correct\r\n\
        multiple_choice,Fine?,a,b,c,d,2\r\n\
        multiple_choice,Bad?,a,b,c,d,5\r\n\
        true_false,Maybe?,,,,,perhaps\r\n\
        essay,What?,,,,,\r\n\
        fill_in,,,,,,x\r\n\
        multiple_choice,One choice,a,,,,1\r\n";
    let err = import(&mut s, csv).unwrap_err();
    assert!(
        err.contains("row 3: correct answer 5 but only 4 choices"),
        "{err}"
    );
    assert!(err.contains("row 4:"), "{err}");
    assert!(err.contains("row 5: type \"essay\""), "{err}");
    assert!(err.contains("row 6: the question is empty"), "{err}");
    assert!(err.contains("row 7: needs at least 2 choices"), "{err}");
    assert_eq!(s.course, before, "all or nothing");
}

#[test]
fn the_reader_handles_rfc_4180() {
    let text = "\u{feff}a,b,c\r\n\"x, y\",\"he said \"\"hi\"\"\",\"line\nbreak\"\n\n1,2,3";
    let rows = parse_csv(text).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0], ["a", "b", "c"]);
    assert_eq!(rows[1], ["x, y", "he said \"hi\"", "line\nbreak"]);
    assert_eq!(rows[2], ["1", "2", "3"]);
    assert!(parse_csv("a,\"open").is_err());
}

#[test]
fn headers_are_case_insensitive_and_order_free() {
    let mut s = session();
    let csv = "Correct,QUESTION,Type,Choice2,Choice1\ntrue,Is it?,True_False,,\n";
    import(&mut s, csv).unwrap();
}

#[test]
fn hostile_input_is_capped() {
    let mut s = session();
    let big = "x".repeat(MAX_CSV_BYTES + 1);
    assert!(import(&mut s, &big).unwrap_err().contains("larger than"));
    let mut rows = String::from("type,question,correct\n");
    for _ in 0..=MAX_CSV_ROWS {
        rows.push_str("true_false,Q?,true\n");
    }
    assert!(import(&mut s, &rows).unwrap_err().contains("more than"));
    assert!(
        import(&mut s, "type,question\nfill_in,Q")
            .unwrap_err()
            .contains("`correct`")
    );
    assert!(import(&mut s, "").unwrap_err().contains("empty"));
}

#[test]
fn rows_of_only_commas_or_whitespace_are_skipped_as_blank() {
    let text = "type,question,correct\n,,,\n , \t ,  \ntrue_false,Is it?,true\n";
    let rows = parse_csv(text).unwrap();
    assert_eq!(rows.len(), 2);

    let mut s = session();
    let res = import(&mut s, text).unwrap();
    assert_eq!(res["imported"], 1);
}

#[test]
fn importing_2000_rows_does_not_slow_down_quadratically() {
    // Growth, not a wall-clock limit: four times the rows must not take more
    // than about eight times as long (best of 3). The sizes stay at the row
    // cap; the smaller size already takes tens of ms here, so a few ms of
    // noise on a slow machine cannot move the ratio near eight. The smaller
    // time is floored at 25 ms for faster machines still.
    let rows_csv = |rows: usize| {
        let mut csv = String::from("type,question,choice1,choice2,correct\n");
        for i in 0..rows {
            csv.push_str(&format!("multiple_choice,Question {i}?,Alpha,Beta,1\n"));
        }
        csv
    };
    let measure = |rows: usize| {
        let csv = rows_csv(rows);
        (0..3)
            .map(|_| {
                let mut s = session();
                let started = std::time::Instant::now();
                let res = import(&mut s, &csv).unwrap();
                assert_eq!(res["imported"], rows);
                started.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    let small = measure(MAX_CSV_ROWS / 4).max(std::time::Duration::from_millis(25));
    let large = measure(MAX_CSV_ROWS).max(std::time::Duration::from_millis(25));
    eprintln!("imported {MAX_CSV_ROWS} question rows in {large:?} (best of 3)");

    let mut s = session();
    let res = import(&mut s, &rows_csv(MAX_CSV_ROWS)).unwrap();
    assert_eq!(res["imported"], MAX_CSV_ROWS);
    let ids = res["slides"].as_array().unwrap();
    let unique: std::collections::HashSet<&str> = ids.iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(unique.len(), MAX_CSV_ROWS);
    assert!(
        large <= small * 8,
        "import grew faster than the rows: {} rows took {small:?}, {MAX_CSV_ROWS} rows took {large:?}",
        MAX_CSV_ROWS / 4
    );
}
