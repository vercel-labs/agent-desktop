use super::*;

fn control(value: Value) -> CursorOverlayControl {
    serde_json::from_value(value).expect("a control as core serializes it")
}

fn request(value: Value) -> Value {
    serde_json::from_str(&cursor_request(&control(value))).expect("a JSON request")
}

#[test]
fn every_action_sends_only_its_fields_with_numbers_and_never_style_text() {
    let style = json!({"accent": "#FF0000", "rim": "#000000", "fill": "#00FF00", "size": 2.0});
    let to = json!({"x": 410.5, "y": 220.0});
    let target = json!({"x": 400.0, "y": 210.0, "width": 80.0, "height": 30.0});
    let styled = json!({"fill": [0.0, 1.0, 0.0], "rim": [0.0, 0.0, 0.0], "accent": [1.0, 0.0, 0.0], "size": 2.0});
    let instruction = |phase| {
        json!({"destination": to, "drag_from": {"x": 10.0, "y": 20.0}, "label": "Go",
               "click": true, "target": target, "phase": phase})
    };
    let simple = [
        (
            json!({"action": "hide", "session_id": "s1"}),
            json!({"action": "hide", "session": "s1", "agent": null}),
        ),
        (
            json!({"action": "show", "session_id": "s1", "agent_id": "a1"}),
            json!({"action": "show", "session": "s1", "agent": "a1"}),
        ),
        (
            json!({"action": "disable", "session_id": "s1"}),
            json!({"action": "disable", "session": "s1"}),
        ),
        (
            json!({"action": "enable", "session_id": "s1", "label": "Hey", "agent_id": "a1", "style": style}),
            json!({"action": "enable", "session": "s1", "agent": "a1", "label": "Hey", "style": styled}),
        ),
    ];
    for (control, want) in simple {
        assert_eq!(request(control), want);
    }
    for phase in ["travel", "drag", "effect", "caret", "caret_follow"] {
        let sent = request(json!({
            "action": "present", "session_id": "s1", "style": style, "instruction": instruction(phase),
        }));
        let want = json!({
            "action": "present", "session": "s1", "agent": null, "phase": phase, "to": to,
            "from": {"x": 10.0, "y": 20.0}, "target": target, "label": "Go",
            "travel_ms": 320, "dwell_ms": 0, "style": styled,
        });
        assert_eq!(sent, want, "{phase}");
        assert!(!sent.to_string().contains('#'));
    }
}

#[test]
fn a_present_carries_the_configured_dwell() {
    let sent = request(json!({
        "action": "present",
        "session_id": "s1",
        "instruction": {"destination": {"x": 1.0, "y": 2.0}, "click": false, "phase": "travel"},
        "motion": {"travel_max_ms": 400, "dwell_ms": 180},
    }));
    assert_eq!(sent["travel_ms"], json!(400));
    assert_eq!(sent["dwell_ms"], json!(180));
}

#[test]
fn a_long_label_is_cut_an_empty_one_left_out_and_hold_release_carry_their_own_fields() {
    let long = request(json!({"action": "enable", "session_id": "s1", "label": "é".repeat(500)}));
    assert_eq!(
        long["label"].as_str().map(|l| l.chars().count()),
        Some(LABEL_CHARS)
    );
    let empty = request(json!({"action": "enable", "session_id": "s1", "label": ""}));
    assert_eq!(empty.get("label"), None);
    let sent = |text: String| serde_json::from_str::<Value>(&text).expect("json");
    assert_eq!(
        sent(hold("123-4", 2_500)),
        json!({"action": "hold", "holdId": "123-4", "hold_ms": 2500})
    );
    assert_eq!(
        sent(release("123-4")),
        json!({"action": "release", "holdId": "123-4"})
    );
}
