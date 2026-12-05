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
fn a_word_bank_is_multiple_choice_with_the_first_word_right() {
    let shapes = format!(
        r#"{TITLE}{}<wordBankItem g="w2" name="Word" parentG="q">{}<plain>dog</plain></wordBankItem><wordBankItem g="w1" name="Word" parentG="q">{}<plain>cat</plain></wordBankItem>"#,
        intr("whichWordIntr", "", "", ""),
        loc(300),
        loc(200),
    );
    let i = import(&shapes);
    clean(&i);
    let q = question(&i);
    assert_eq!(q.kind, QuestionKind::MultipleChoice);
    assert_eq!(texts(q), ["cat", "dog"], "top to bottom");
    let right: Vec<&str> = q
        .choices
        .iter()
        .filter(|c| c.correct)
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(right, ["dog"], "the first word in the slide's order");
    assert_eq!(q.prompt, "Answer this");
    assert!(q.prompt_object.is_some());
    assert_eq!(object_names(&i), ["Title"], "the words are the question's");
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
fn a_numeric_question_keeps_its_equal_answers_and_reports_ranges() {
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
    assert_eq!(q.kind, QuestionKind::FillIn);
    assert_eq!(q.accepted, ["42", "2.5"]);
    assert!(
        i.report
            .notes
            .iter()
            .any(|n| n.detail.contains("range or comparison")),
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
