//! Import tests for the question kinds in `import/forms.rs`, on small packages built
//! here from the format notes. 🟡 These structures come from public notes, not from a
//! save of our own: when a real sample arrives, check each test against it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use coursecraft_course::{
    CmpOp, Condition, HotspotShape, ObjectKind, Question, QuestionKind, Slide, ValueSource,
};

use crate::tests::{ASSET, VAR_NAME, one_slide};
use crate::{Imported, NoteKind, import_story};

const LAYERS: &str = r#"<sldLayerLst><feedBackLayer g="fbOk" name="" defaultName="Correct"><shapeLst /></feedBackLayer><feedBackLayer g="fbNo" name="" defaultName="Incorrect"><shapeLst /></feedBackLayer><feedBackLayer g="fbTy" name="" defaultName="Thank You"><shapeLst /></feedBackLayer></sldLayerLst>"#;

fn import(shapes: &str) -> Imported {
    import_story(&one_slide(LAYERS, shapes), "T").unwrap()
}

fn slide(i: &Imported) -> &Slide {
    &i.course.scenes[0].slides[0]
}

fn question(i: &Imported) -> &Question {
    slide(i).question.as_ref().expect("a question")
}

/// Nothing the validator refused, and no question left unconverted.
fn clean(i: &Imported) {
    let bad: Vec<String> = i
        .report
        .notes
        .iter()
        .filter(|n| matches!(n.kind, NoteKind::Repaired | NoteKind::Question))
        .map(ToString::to_string)
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
}

/// The object ids on the slide's base layer.
fn object_names(i: &Imported) -> Vec<String> {
    slide(i).objects.iter().map(|o| o.name.clone()).collect()
}

fn texts(q: &Question) -> Vec<&str> {
    q.choices.iter().map(|c| c.text.as_str()).collect()
}

fn loc(t: u32) -> String {
    format!(r#"<loc l="100" t="{t}" r="500" b="{}" />"#, t + 40)
}

fn intr(tag: &str, extra: &str, props: &str, inner: &str) -> String {
    format!(
        r#"<{tag} g="q" name="Question" {extra}><loc l="100" t="100" r="900" b="600" /><intrProps titleBoxG="title" attempts="one" corPts="10" corFbG="fbOk" incFbG="fbNo" thankFbG="fbTy" {props} />{inner}</{tag}>"#
    )
}

const TITLE: &str = r#"<textBox g="title" name="Title"><loc l="100" t="20" r="900" b="80" /><plain>Answer this</plain></textBox>"#;

#[test]
fn a_word_bank_is_a_word_bank_question_with_the_first_word_right() {
    let shapes = format!(
        r#"{TITLE}{}<wordBankItem g="w2" name="Word" parentG="q">{}<plain>dog</plain></wordBankItem><wordBankItem g="w1" name="Word" parentG="q">{}<plain>cat</plain></wordBankItem>"#,
        intr("whichWordIntr", "", "", ""),
        loc(300),
        loc(200),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::WordBank);
    assert!(q.choices.is_empty());
    assert_eq!(
        q.word_bank_blanks(),
        ["dog"],
        "the first word in the slide's order"
    );
    assert_eq!(q.word_bank_distractors, ["cat"]);
    assert_eq!(q.word_bank_words(), ["dog", "cat"]);
    assert_eq!(q.prompt, "Answer this");
    assert!(q.prompt_object.is_some());
    assert_eq!(object_names(&i), ["Title"], "the words are the question's");
}

#[test]
fn a_word_bank_with_braces_and_a_long_word_imports_clean() {
    let long_word = "x".repeat(600);
    let title = r#"<textBox g="title" name="Title"><loc l="100" t="20" r="900" b="80" /><plain>Pick {one} now</plain></textBox>"#;
    let shapes = format!(
        r#"{title}{}<wordBankItem g="w1" name="Word" parentG="q">{}<plain>ca{{t}}</plain></wordBankItem><wordBankItem g="w2" name="Word" parentG="q">{}<plain>{long_word}</plain></wordBankItem>"#,
        intr("whichWordIntr", "", "", ""),
        loc(200),
        loc(300),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(
        q.word_bank_blanks(),
        ["cat"],
        "braces in the word are taken out"
    );
    assert_eq!(
        q.word_bank_text, "Pick one now {cat}",
        "braces in the prompt are taken out of the sentence"
    );
    assert_eq!(
        q.word_bank_distractors[0].chars().count(),
        500,
        "a bank word is cut to the 500-character limit"
    );
}

#[test]
fn a_word_bank_with_an_empty_first_word_and_many_items_imports_clean() {
    let mut items = format!(
        r#"<wordBankItem g="w0" name="Word" parentG="q">{}<plain></plain></wordBankItem>"#,
        loc(100)
    );
    for n in 1..=41u32 {
        items.push_str(&format!(
            r#"<wordBankItem g="w{n}" name="Word" parentG="q">{}<plain>word{n}</plain></wordBankItem>"#,
            loc(100 + n * 10)
        ));
    }
    let shapes = format!(
        "{TITLE}{intr}{items}",
        intr = intr("whichWordIntr", "", "", "")
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(
        q.word_bank_blanks(),
        ["word"],
        "the empty first word falls back"
    );
    assert_eq!(
        q.word_bank_words().len(),
        40,
        "the bank never exceeds 40 words: {:?}",
        q.word_bank_words()
    );
    assert_eq!(q.word_bank_distractors.len(), 39);
}

#[test]
fn matching_by_drag_and_drop_pairs_each_drop_area_with_its_item() {
    let row = |g: &str, t: u32, left: &str, right: &str| {
        format!(
            r#"<matchDragDropItem g="{g}" parentG="q">{l}<childLst><g>{g}a</g><g>{g}b</g></childLst></matchDragDropItem><matchDropArea g="{g}a" parentG="{g}">{l}<plain>{left}</plain></matchDropArea><matchDragItem g="{g}b" parentG="{g}">{l}<plain>{right}</plain></matchDragItem>"#,
            l = loc(t)
        )
    };
    let shapes = format!(
        "{TITLE}{}{}{}",
        intr("matchDragDropIntr", "", "", ""),
        row("r2", 300, "Paris", "France"),
        row("r1", 200, "Rome", "Italy"),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Matching);
    let pairs: Vec<(&str, &str)> = q
        .pairs
        .iter()
        .map(|p| (p.left.as_str(), p.right.as_str()))
        .collect();
    assert_eq!(pairs, [("Rome", "Italy"), ("Paris", "France")]);
    assert!(q.choices.is_empty());
    assert_eq!(
        q.correct_layer.as_deref(),
        Some(slide(&i).layers[0].id.as_str())
    );
    assert_eq!(object_names(&i), ["Title"]);
}

#[test]
fn matching_by_drop_down_pairs_labels_with_lists_in_order() {
    let shapes = format!(
        r#"{TITLE}{}<intrLabelDropDown g="l1" parentG="q">{}<plain>One</plain></intrLabelDropDown><intrLabelDropDown g="l2" parentG="q">{}<plain>Two</plain></intrLabelDropDown><comboMatch g="c1">{}<plain>Uno</plain></comboMatch><comboMatch g="c2">{}<plain>Due</plain></comboMatch>"#,
        intr("matchDropDownIntr", "", "", ""),
        loc(200),
        loc(300),
        loc(200),
        loc(300),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Matching);
    assert_eq!(q.pairs[1].left, "Two");
    assert_eq!(q.pairs[1].right, "Due");
    assert_eq!(object_names(&i), ["Title"], "the lists are the question's");
}

#[test]
fn a_sequence_lists_its_items_top_to_bottom() {
    let shapes = format!(
        r#"{TITLE}{}<seqDragDropItem g="s3" parentG="q">{}<plain>Third</plain></seqDragDropItem><seqDragDropItem g="s1" parentG="q">{}<plain>First</plain></seqDragDropItem><seqDragDropItem g="s2" parentG="q">{}<plain>Second</plain></seqDragDropItem>"#,
        intr("seqDragDropIntr", "", "", ""),
        loc(400),
        loc(200),
        loc(300),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Sequence);
    assert_eq!(texts(q), ["First", "Second", "Third"]);
    assert!(!q.practice);
}

#[test]
fn a_drop_down_sequence_finds_lists_without_a_parent() {
    let shapes = format!(
        r#"{TITLE}{}<comboSeq g="s2">{}<plain>Later</plain></comboSeq><comboSeq g="s1">{}<plain>Sooner</plain></comboSeq>"#,
        intr("seqDropDownIntr", "", "", ""),
        loc(300),
        loc(200),
    );
    let i = import(&shapes);
    clean(&i);
    assert_eq!(texts(question(&i)), ["Sooner", "Later"]);
    assert_eq!(object_names(&i), ["Title"]);
}

#[test]
fn a_fill_in_takes_its_accepted_answers_and_case() {
    let shapes = format!(
        r#"{TITLE}{}<intrTextEntryBox g="e" parentG="q">{}</intrTextEntryBox>"#,
        intr(
            "textEntryIntr",
            r#"textEntryG="e" case="true""#,
            "",
            "<choices><intrFreeChoice g=\"a1\"><text>Rome</text></intrFreeChoice><intrFreeChoice g=\"a2\"><plain>Roma</plain></intrFreeChoice></choices>"
        ),
        loc(200),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::FillIn);
    assert_eq!(q.accepted, ["Rome", "Roma"]);
    assert!(q.case_sensitive);
    assert_eq!(q.points, 10);
    assert_eq!(
        object_names(&i),
        ["Title"],
        "the player draws the entry box"
    );
}

#[test]
fn a_numeric_question_keeps_its_equal_and_between_answers() {
    let shapes = format!(
        "{TITLE}{}",
        intr(
            "numericIntr",
            "",
            "",
            r#"<choices><intrFreeChoice g="a1" compType="eq" numA="42" /><intrFreeChoice g="a2" compType="eq" numA="2.5" /><intrFreeChoice g="a3" compType="btwn" numA="1" numB="3" /></choices>"#
        ),
    );
    let i = import(&shapes);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Numeric);
    assert_eq!(
        q.numeric_answers,
        [
            coursecraft_course::NumericAnswer {
                condition: coursecraft_course::NumericCondition::EqualTo,
                value: 42.0,
                upper: None,
            },
            coursecraft_course::NumericAnswer {
                condition: coursecraft_course::NumericCondition::EqualTo,
                value: 2.5,
                upper: None,
            },
            coursecraft_course::NumericAnswer {
                condition: coursecraft_course::NumericCondition::Between,
                value: 1.0,
                upper: Some(3.0),
            },
        ]
    );
    assert!(
        i.report
            .notes
            .iter()
            .all(|n| !n.detail.contains("comparison CourseCraft cannot read")),
        "{:?}",
        i.report.notes
    );
}

#[test]
fn a_numeric_question_reports_a_comparison_it_cannot_read() {
    let shapes = format!(
        "{TITLE}{}",
        intr(
            "numericIntr",
            "",
            "",
            r#"<choices><intrFreeChoice g="a1" compType="eq" numA="42" /><intrFreeChoice g="a2" compType="mystery" numA="5" /></choices>"#
        ),
    );
    let i = import(&shapes);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Numeric);
    assert_eq!(q.numeric_answers.len(), 1);
    assert!(
        i.report
            .notes
            .iter()
            .any(|n| n.detail.contains("comparison CourseCraft cannot read")),
        "{:?}",
        i.report.notes
    );
}

#[test]
fn short_answer_and_how_many_are_ungraded_text_answers() {
    let essay = format!(
        r#"{TITLE}{}<intrTextEntryBox g="e" parentG="q" multi="true">{}</intrTextEntryBox>"#,
        intr("shortAnswerIntr", r#"textEntryG="e""#, "", ""),
        loc(200),
    );
    let i = import(&essay);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Essay, "several lines");
    assert_eq!(
        q.correct_layer.as_deref(),
        Some(slide(&i).layers[0].id.as_str()),
        "its own correct layer wins over Thank You"
    );
    let how_many = format!(
        r#"{TITLE}{}<intrTextEntryBox g="e" parentG="q">{}</intrTextEntryBox>"#,
        intr("howManyIntr", "", "", ""),
        loc(200),
    );
    let i = import(&how_many);
    clean(&i);
    assert_eq!(question(&i).kind, QuestionKind::ShortAnswer);
}

#[test]
fn a_freeform_fill_in_compares_its_entry_variable_with_each_answer() {
    let shapes = format!(
        r#"<textEntry g="e" name="Entry" varG="{VAR_NAME}">{}<plain>Type here</plain></textEntry>{}"#,
        loc(200),
        intr(
            "freeTextEntryIntr",
            r#"textEntryG="e""#,
            "",
            "<choices><intrFreeChoice g=\"a1\"><text>blue</text></intrFreeChoice><intrFreeChoice g=\"a2\"><text>azure</text></intrFreeChoice></choices>"
        ),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Freeform);
    let Some(Condition::Any(terms)) = &q.correct_when else {
        panic!("any of the answers: {:?}", q.correct_when)
    };
    let Condition::Compare {
        variable,
        op,
        value,
    } = &terms[1]
    else {
        panic!("a comparison")
    };
    assert_eq!(*op, CmpOp::EqIgnoreCase, "case ignored by default");
    assert!(matches!(value, ValueSource::Constant(v) if format!("{v:?}").contains("azure")));
    let entry = slide(&i)
        .objects
        .iter()
        .find(|o| o.name == "Entry")
        .expect("the entry box stays on the slide");
    let ObjectKind::TextEntry {
        variable: bound, ..
    } = &entry.kind
    else {
        panic!("a text entry")
    };
    assert_eq!(bound, variable);
}

#[test]
fn a_hotspot_question_reads_its_areas_onto_the_picture_under_them() {
    let shapes = format!(
        r#"<pic g="p" name="Map" assetG="{ASSET}" parentG="q"><loc l="0" t="0" r="1000" b="700" /></pic>{}<clkAreaRect g="h1" parentG="q"><loc l="100" t="100" r="200" b="200" /><scoreData correct="false" /></clkAreaRect><clkAreaOval g="h2" parentG="q"><loc l="300" t="300" r="400" b="360" /><scoreData correct="true" /></clkAreaOval>"#,
        intr("hotSpotIntr", "", "", ""),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Hotspot);
    let map = slide(&i)
        .objects
        .iter()
        .find(|o| o.name == "Map")
        .expect("the picture stays");
    assert_eq!(q.hotspot_image.as_deref(), Some(map.id.as_str()));
    assert_eq!(q.regions.len(), 2);
    let oval = &q.regions[1];
    assert_eq!(oval.shape, HotspotShape::Ellipse);
    assert!(oval.correct);
    assert_eq!(
        (oval.x, oval.y, oval.w, oval.h),
        (300.0, 300.0, 100.0, 60.0)
    );
    assert!(!q.require_all_regions);
    assert_eq!(
        object_names(&i),
        ["Map"],
        "the click areas are the question's"
    );
}

#[test]
fn a_freeform_hotspot_takes_its_regions_from_the_objects_it_names() {
    let shapes = format!(
        r#"<pic g="p" name="Map" assetG="{ASSET}"><loc l="0" t="0" r="1000" b="700" /></pic><oval g="o" name="Spot"><loc l="500" t="500" r="600" b="600" /></oval>{}"#,
        intr(
            "freeHotSpotIntr",
            "",
            "",
            r#"<choices><intrFreeChoice g="c1" shpG="o"><scoringData correct="true" /></intrFreeChoice></choices>"#
        ),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Hotspot);
    assert_eq!(q.regions[0].shape, HotspotShape::Ellipse);
    assert_eq!(q.regions[0].x, 500.0);
    assert!(
        object_names(&i).contains(&"Spot".to_string()),
        "a freeform question's objects stay"
    );
}

#[test]
fn a_survey_pick_one_is_a_likert_that_shows_thank_you() {
    let radio = |g: &str, t: u32, w: &str| {
        format!(
            r#"<radio g="{g}" parentG="q">{}<plain>{w}</plain></radio>"#,
            loc(t)
        )
    };
    let shapes = format!(
        "{TITLE}{}{}{}{}",
        intr("pickOneIntr", "", r#"corFbG="" incFbG="""#, ""),
        radio("a", 200, "Often"),
        radio("b", 300, "Sometimes"),
        radio("c", 400, "Never"),
    );
    let i = import(&shapes.replace(r#"corFbG="fbOk" incFbG="fbNo" "#, ""));
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Likert);
    assert_eq!(texts(q), ["Often", "Sometimes", "Never"]);
    assert!(q.choices.iter().all(|c| !c.correct));
    assert_eq!(
        q.correct_layer.as_deref(),
        Some(slide(&i).layers[2].id.as_str()),
        "the Thank You layer"
    );
}

#[test]
fn a_survey_pick_many_is_a_practice_question_every_answer_fits() {
    let check = |g: &str, t: u32, w: &str| {
        format!(
            r#"<checkBox g="{g}" parentG="q">{}<plain>{w}</plain></checkBox>"#,
            loc(t)
        )
    };
    let shapes = format!(
        "{TITLE}{}{}{}",
        intr("pickManyIntr", "", "", ""),
        check("a", 200, "Email"),
        check("b", 300, "Phone"),
    )
    .replace(r#"corFbG="fbOk" incFbG="fbNo" "#, "");
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::MultipleResponse);
    assert!(q.practice, "it adds nothing to the score");
    assert!(q.choices.iter().all(|c| c.correct));
    let thanks = slide(&i).layers[2].id.as_str();
    assert_eq!(q.correct_layer.as_deref(), Some(thanks));
    assert_eq!(q.incorrect_layer.as_deref(), Some(thanks));
    assert_eq!(object_names(&i), ["Title"]);
}

#[test]
fn a_likert_reads_its_scale_left_to_right() {
    let label = |g: &str, l: u32, w: &str| {
        format!(
            r#"<likertLabel g="{g}" parentG="q"><loc l="{l}" t="150" r="{}" b="180" /><plain>{w}</plain></likertLabel>"#,
            l + 80
        )
    };
    let shapes = format!(
        r#"{}<likertStatement g="s1" parentG="q">{}<plain>I enjoyed it</plain></likertStatement><likertStatement g="s2" parentG="q">{}<plain>I learned</plain></likertStatement>{}{}{}"#,
        intr("likertIntr", "", "", ""),
        loc(200),
        loc(300),
        label("k3", 500, "Agree"),
        label("k1", 100, "Disagree"),
        label("k2", 300, "Neutral"),
    );
    let i = import(&shapes);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Likert);
    assert_eq!(texts(q), ["Disagree", "Neutral", "Agree"]);
    assert_eq!(
        q.prompt, "I enjoyed it",
        "no prompt box: the first statement"
    );
    assert!(
        i.report
            .notes
            .iter()
            .any(|n| n.detail.contains("several statements"))
    );
    assert!(slide(&i).objects.is_empty(), "the scale is the question's");
}

#[test]
fn a_ranking_is_a_practice_sequence() {
    let item = |g: &str, t: u32, w: &str| {
        format!(
            r#"<rect g="{g}" parentG="q">{}<plain>{w}</plain></rect>"#,
            loc(t)
        )
    };
    let shapes = format!(
        "{TITLE}{}{}{}",
        intr("rankingDrapDropIntr", "", "", ""),
        item("a", 300, "Price"),
        item("b", 200, "Quality"),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::Sequence);
    assert!(q.practice);
    assert_eq!(texts(q), ["Quality", "Price"]);
}

#[test]
fn multiple_response_with_check_boxes_becomes_a_question() {
    let check = |g: &str, t: u32, w: &str, ok: bool| {
        format!(
            r#"<checkBox g="{g}" parentG="q">{}<plain>{w}</plain><scoreData correct="{ok}" /></checkBox>"#,
            loc(t)
        )
    };
    let shapes = format!(
        "{TITLE}{}{}{}{}",
        intr("multiRespIntr", "", "", ""),
        check("a", 200, "Red", true),
        check("b", 300, "Green", false),
        check("c", 400, "Blue", true),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::MultipleResponse);
    assert_eq!(texts(q), ["Red", "Green", "Blue"]);
    assert_eq!(q.choices.iter().filter(|c| c.correct).count(), 2);
    assert_eq!(object_names(&i), ["Title"], "the boxes are the question's");
}

#[test]
fn a_form_question_without_its_parts_is_reported() {
    let shapes = format!("{TITLE}{}", intr("matchDragDropIntr", "", "", ""));
    let i = import(&shapes);
    assert!(slide(&i).question.is_none());
    assert!(
        i.report
            .notes
            .iter()
            .any(|n| matches!(n.kind, NoteKind::Question))
    );
}

/// M79-8: Every experimental `.story` form question kind imported through `forms::convert`
/// emits a `NoteKind::Experimental` reminder to check the correct answer.
#[test]
fn m79_experimental_form_questions_emit_check_answer_note() {
    let cases = [
        (
            "whichWordIntr",
            format!(
                r#"{TITLE}{}<wordBankItem g="w1" parentG="q">{}<plain>cat</plain></wordBankItem><wordBankItem g="w2" parentG="q">{}<plain>dog</plain></wordBankItem>"#,
                intr("whichWordIntr", "", "", ""),
                loc(200),
                loc(300),
            ),
        ),
        (
            "matchDragDropIntr",
            format!(
                r#"{TITLE}{}<matchDragDropItem g="r1" parentG="q">{l1}<childLst><g>r1a</g><g>r1b</g></childLst></matchDragDropItem><matchDropArea g="r1a" parentG="r1">{l1}<plain>Rome</plain></matchDropArea><matchDragItem g="r1b" parentG="r1">{l1}<plain>Italy</plain></matchDragItem><matchDragDropItem g="r2" parentG="q">{l2}<childLst><g>r2a</g><g>r2b</g></childLst></matchDragDropItem><matchDropArea g="r2a" parentG="r2">{l2}<plain>Paris</plain></matchDropArea><matchDragItem g="r2b" parentG="r2">{l2}<plain>France</plain></matchDragItem>"#,
                intr("matchDragDropIntr", "", "", ""),
                l1 = loc(200),
                l2 = loc(300),
            ),
        ),
        (
            "seqDragDropIntr",
            format!(
                r#"{TITLE}{}<seqDragDropItem g="s1" parentG="q">{}<plain>First</plain></seqDragDropItem><seqDragDropItem g="s2" parentG="q">{}<plain>Second</plain></seqDragDropItem>"#,
                intr("seqDragDropIntr", "", "", ""),
                loc(200),
                loc(300),
            ),
        ),
        (
            "textEntryIntr",
            format!(
                r#"{TITLE}{}<intrTextEntryBox g="e" parentG="q">{}</intrTextEntryBox>"#,
                intr(
                    "textEntryIntr",
                    r#"textEntryG="e""#,
                    "",
                    r#"<choices><intrFreeChoice g="a1"><plain>Rome</plain></intrFreeChoice></choices>"#
                ),
                loc(200),
            ),
        ),
        (
            "numericIntr",
            format!(
                "{TITLE}{}",
                intr(
                    "numericIntr",
                    "",
                    "",
                    r#"<choices><intrFreeChoice g="a1" compType="eq" numA="42" /></choices>"#
                ),
            ),
        ),
        (
            "hotSpotIntr",
            format!(
                r#"<pic g="p" name="Map" assetG="{ASSET}" parentG="q"><loc l="0" t="0" r="1000" b="700" /></pic>{}<clkAreaRect g="h1" parentG="q"><loc l="100" t="100" r="200" b="200" /><scoreData correct="true" /></clkAreaRect>"#,
                intr("hotSpotIntr", "", "", ""),
            ),
        ),
        (
            "freeTextEntryIntr",
            format!(
                r#"<textEntry g="e" name="Entry" varG="{VAR_NAME}">{}<plain>Type</plain></textEntry>{}"#,
                loc(200),
                intr(
                    "freeTextEntryIntr",
                    r#"textEntryG="e""#,
                    "",
                    r#"<choices><intrFreeChoice g="a1"><text>blue</text></intrFreeChoice></choices>"#
                ),
            ),
        ),
        (
            "likertIntr",
            format!(
                r#"{}<likertStatement g="s1" parentG="q">{}<plain>I enjoyed it</plain></likertStatement><likertLabel g="k1" parentG="q"><loc l="100" t="150" r="180" b="180" /><plain>Disagree</plain></likertLabel><likertLabel g="k2" parentG="q"><loc l="300" t="150" r="380" b="180" /><plain>Agree</plain></likertLabel>"#,
                intr("likertIntr", "", "", ""),
                loc(200),
            ),
        ),
    ];

    for (label, shapes) in cases {
        let imported = import(&shapes);
        assert!(
            slide(&imported).question.is_some(),
            "{label}: expected question"
        );
        let exp_notes: Vec<_> = imported
            .report
            .notes
            .iter()
            .filter(|n| n.kind == NoteKind::Experimental)
            .collect();
        assert_eq!(
            exp_notes.len(),
            1,
            "{label}: expected one experimental note, got {:?}",
            imported.report.notes
        );
        assert_eq!(exp_notes[0].slide, Some(1), "{label}");
        assert_eq!(
            exp_notes[0].detail,
            crate::EXPERIMENTAL_QUESTION_NOTE,
            "{label}"
        );
        assert!(
            imported
                .report
                .summary_text()
                .contains(crate::EXPERIMENTAL_QUESTION_NOTE),
            "{label}: summary_text missing note"
        );
    }
}

/// M79-8: Standard question kinds handled in `questions.rs` must not emit an
/// experimental-question note.
#[test]
fn m79_standard_multiple_choice_does_not_emit_experimental_question_note() {
    let shapes = format!(
        r#"{TITLE}<multiChoiceIntr g="q" name="Question"><loc l="100" t="100" r="900" b="600" /><childLst><g>a</g><g>b</g></childLst><intrProps titleBoxG="title" attempts="one" corPts="1" /></multiChoiceIntr><radio g="a" parentG="q">{}<plain>Yes</plain><scoreData correct="true" /></radio><radio g="b" parentG="q">{}<plain>No</plain><scoreData correct="false" /></radio>"#,
        loc(200),
        loc(300),
    );
    let imported = import(&shapes);
    assert!(slide(&imported).question.is_some());
    assert!(
        !imported
            .report
            .notes
            .iter()
            .any(|n| n.kind == NoteKind::Experimental),
        "unexpected experimental note: {:?}",
        imported.report.notes
    );
}
