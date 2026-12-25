//! M110 Part B review (R7) tests for `coursecraft-control` theme pack helpers.

use coursecraft_engine::Session;
use serde_json::json;

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0a, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

#[test]
fn m110_r7_picture_sizes_includes_question_bank_slides() {
    let mut s = Session::new_course("Bank Picture Sizes");
    let bank_id = s
        .execute("bank.create", &json!({ "title": "Quiz Bank" }))
        .expect("bank.create")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let bank_slide_id = s
        .execute(
            "bank.add_question",
            &json!({ "bank": &bank_id, "title": "Bank Slide" }),
        )
        .expect("bank.add_question")["id"]
        .as_str()
        .unwrap()
        .to_owned();
    s.execute(
        "object.add",
        &json!({
            "slide": &bank_slide_id,
            "id": "bank_img",
            "kind": { "type": "image", "src": "bank-photo.png", "alt": "Bank" },
            "frame": { "x": 100, "y": 100, "w": 200, "h": 200 }
        }),
    )
    .expect("object.add");

    let mut params = json!({
        "slides": [&bank_slide_id],
        "design": "builtin:picture-edge"
    });
    coursecraft_control::expand_params(
        "slide.set_design",
        &mut params,
        &s.course,
        &[("bank-photo.png", PNG_1X1)],
    )
    .expect("expand_params");

    assert_eq!(
        params["sizes"]["bank-photo.png"],
        json!([1.0, 1.0]),
        "picture_sizes must include pictures on question-bank slides: {params}"
    );
}
