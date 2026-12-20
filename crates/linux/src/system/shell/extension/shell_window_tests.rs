use super::*;

fn rect(x: i32, y: i32, width: i32, height: i32) -> Extents {
    Extents {
        x,
        y,
        width,
        height,
    }
}

const EDITOR: &str = r#"[{"frame":{"x":458,"y":124,"width":700,"height":520},"space":{"x":397,"y":69,"width":822,"height":642}},null]"#;

#[test]
fn a_reply_as_the_extension_sends_it_parses() {
    let places = parse_places(EDITOR, 2).expect("a valid reply");
    assert_eq!(
        places,
        [
            Some(StagePlace {
                frame: rect(458, 124, 700, 520),
                space: rect(397, 69, 822, 642),
            }),
            None
        ]
    );
    assert_eq!(parse_places("[]", 0), Some(Vec::new()));
}

#[test]
fn a_malformed_reply_is_refused_whole() {
    let one = |field: &str, value: &str| {
        EDITOR.replacen(
            &format!("\"{field}\":"),
            &format!("\"{field}\":{value},\"_{field}\":"),
            1,
        )
    };
    for bad in [
        "{}".to_owned(),
        "not json".to_owned(),
        one("frame", "null"),
        one("frame", "\"wide\""),
        one("frame", "{\"x\":1.5,\"y\":0,\"width\":1,\"height\":1}"),
        one("frame", "{\"x\":0,\"y\":0,\"width\":-1,\"height\":1}"),
        one("frame", "{\"x\":2097152,\"y\":0,\"width\":1,\"height\":1}"),
        one("space", "{\"x\":0,\"y\":0,\"width\":1}"),
        format!(
            "[{}]",
            "{\"frame\":{\"x\":0,\"y\":0,\"width\":1,\"height\":1}}"
        ),
        format!("[{}]", vec!["null"; MAX_QUERIES + 1].join(",")),
    ] {
        let expected = if bad.contains("null,null") {
            MAX_QUERIES + 1
        } else {
            2
        };
        assert_eq!(parse_places(&bad, expected), None, "{bad:.120}");
    }
    assert_eq!(parse_places("[]", 1), None);
    assert_eq!(parse_places(EDITOR, 3), None);
    assert_eq!(parse_places("[]", MAX_QUERIES + 1), None);
}

#[test]
fn a_frame_outside_its_space_places_nothing_while_other_queries_still_place() {
    let reply = r#"[{"frame":{"x":0,"y":0,"width":300,"height":200},"space":{"x":10,"y":10,"width":300,"height":200}},{"frame":{"x":10,"y":10,"width":300,"height":200},"space":{"x":0,"y":0,"width":320,"height":220}}]"#;
    let places = parse_places(reply, 2).expect("a valid reply");
    assert_eq!(
        places,
        [
            None,
            Some(StagePlace {
                frame: rect(10, 10, 300, 200),
                space: rect(0, 0, 320, 220),
            })
        ]
    );
}

#[test]
fn queries_are_bounded_and_serialized_for_the_extension() {
    let query = PlaceQuery::new(243, "Editor".to_owned(), 700, 520).expect("a valid query");
    let request = queries_json(std::slice::from_ref(&query)).expect("a valid request");
    let parsed: serde_json::Value = serde_json::from_str(&request).expect("valid json");
    assert_eq!(parsed.as_array().map(Vec::len), Some(1));
    assert_eq!(parsed[0]["pid"].as_u64(), Some(243));
    assert_eq!(parsed[0]["title"].as_str(), Some("Editor"));
    assert_eq!(parsed[0]["width"].as_i64(), Some(700));
    assert_eq!(parsed[0]["height"].as_i64(), Some(520));
    assert_eq!(PlaceQuery::new(0, "Editor".to_owned(), 700, 520), None);
    assert_eq!(PlaceQuery::new(243, "Editor".to_owned(), 0, 520), None);
    assert_eq!(PlaceQuery::new(243, "Editor".to_owned(), 700, -1), None);
    assert_eq!(
        PlaceQuery::new(243, "Editor".to_owned(), 1 << 20, 520),
        Some(PlaceQuery {
            pid: 243,
            title: "Editor".to_owned(),
            width: 1 << 20,
            height: 520,
        })
    );
    assert_eq!(
        PlaceQuery::new(243, "Editor".to_owned(), (1 << 20) + 1, 520),
        None
    );
    assert_eq!(
        PlaceQuery::new(243, "t".repeat(MAX_TITLE_BYTES + 1), 700, 520),
        None
    );
    assert!(queries_json(&vec![query.clone(); MAX_QUERIES]).is_some());
    assert_eq!(queries_json(&vec![query; MAX_QUERIES + 1]), None);
}

#[test]
fn tokens_are_lowercase_hex_of_thirty_two_bytes() {
    assert!(valid_token(&"a".repeat(TOKEN_HEX_BYTES)));
    assert!(valid_token(&"0".repeat(TOKEN_HEX_BYTES)));
    for bad in [
        String::new(),
        "a".repeat(TOKEN_HEX_BYTES - 1),
        "a".repeat(TOKEN_HEX_BYTES + 1),
        "A".repeat(TOKEN_HEX_BYTES),
        format!("{}g", "a".repeat(TOKEN_HEX_BYTES - 1)),
    ] {
        assert!(!valid_token(&bad), "{bad:.70}");
    }
}

#[test]
fn a_frames_shadow_is_nonnegative_only_inside_its_space() {
    let place = StagePlace {
        frame: rect(50, 32, 900, 747),
        space: rect(24, 9, 952, 799),
    };
    assert_eq!(place.shadow(), Some((26, 23, 26, 29)));
    assert_eq!(
        StagePlace {
            frame: rect(0, 0, 300, 200),
            space: rect(10, 10, 300, 200),
        }
        .shadow(),
        None
    );
}
