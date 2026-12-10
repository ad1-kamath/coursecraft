use super::*;

fn course_with(scenes: &str) -> Course {
    let json = format!(
        r#"{{"schema_version":1,"id":"f","title":"F","slide_size":{{"w":1280,"h":720}},"scenes":[{scenes}]}}"#
    );
    Course::from_json(&json).expect("valid course")
}

fn jump(to: &str) -> String {
    format!(
        r#"{{"when":{{"event":"timeline_starts"}},"action":{{"action":"jump_to_slide","target":{{"id":"{to}"}}}}}}"#
    )
}

fn slide(id: &str, triggers: &[String]) -> String {
    format!(
        r#"{{"id":"{id}","title":"T {id}","duration_ms":1000,"triggers":[{}]}}"#,
        triggers.join(",")
    )
}

#[test]
fn adjacent_next_is_left_out_but_skips_and_back_jumps_are_drawn() {
    let c = course_with(&format!(
        r#"{{"id":"sc","title":"S","slides":[{},{},{},{}]}}"#,
        slide("a", &[jump("b"), jump("c")]),
        slide("b", &[jump("a")]),
        slide("c", &[]),
        slide("d", &[])
    ));
    let flow = slide_flow(&c);
    let pairs: Vec<_> = flow
        .arrows
        .iter()
        .map(|a| (a.from.as_str(), a.to.as_str()))
        .collect();
    assert_eq!(pairs, vec![("a", "c"), ("b", "a")]);
    // Overlapping spans a-c and a-b... b->a spans 0..1, a->c spans 0..2: different lanes.
    assert_ne!(flow.arrows[0].lane, flow.arrows[1].lane);
}

#[test]
fn other_scene_and_url_give_link_icons() {
    let url = r#"{"when":{"event":"timeline_starts"},"action":{"action":"open_url","url":"https://example.com"}}"#;
    let c = course_with(&format!(
        r#"{{"id":"s1","title":"One","slides":[{}]}},{{"id":"s2","title":"Two","slides":[{}]}}"#,
        slide("a", &[jump("z"), url.to_owned()]),
        slide("z", &[])
    ));
    let flow = slide_flow(&c);
    assert!(flow.arrows.is_empty());
    let links = flow.links_of("a");
    assert!(links.contains(&FlowLinkTarget::Slide {
        scene_title: "Two".into(),
        slide_title: "T z".into()
    }));
    assert!(links.contains(&FlowLinkTarget::Url("https://example.com".into())));
}

#[test]
fn hostile_course_is_capped() {
    let n = 900;
    let slides: Vec<String> = (0..n)
        .map(|i| {
            let ts: Vec<String> = (0..3)
                .map(|k| jump(&format!("s{}", (i + 2 + k) % n)))
                .collect();
            slide(&format!("s{i}"), &ts)
        })
        .collect();
    let c = course_with(&format!(
        r#"{{"id":"sc","title":"S","slides":[{}]}}"#,
        slides.join(",")
    ));
    let flow = slide_flow(&c);
    assert!(flow.arrows.len() <= MAX_FLOW_ARROWS);
    assert!(flow.truncated);
    assert!(flow.arrows.iter().all(|a| a.lane < MAX_FLOW_LANES));
}
