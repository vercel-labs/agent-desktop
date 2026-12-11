use super::*;

fn rect(x: i32, y: i32, width: i32, height: i32) -> Extents {
    Extents {
        x,
        y,
        width,
        height,
    }
}

fn native(pid: u32, title: &str, frame: Extents, buffer: Extents) -> ShellWindow {
    ShellWindow {
        pid,
        title: title.to_owned(),
        wayland: true,
        minimized: false,
        frame,
        buffer,
    }
}

const EDITOR: &str = r#"[{"pid":243,"title":"New Document (Draft) - Text Editor","wayland":true,"minimized":false,"frame":{"x":458,"y":124,"width":700,"height":520},"buffer":{"x":397,"y":69,"width":822,"height":642}}]"#;

#[test]
fn a_reply_as_the_extension_sends_it_parses() {
    let windows = parse_windows(EDITOR).expect("a valid reply");
    assert_eq!(
        windows,
        [native(
            243,
            "New Document (Draft) - Text Editor",
            rect(458, 124, 700, 520),
            rect(397, 69, 822, 642)
        )]
    );
    assert_eq!(parse_windows("[]"), Some(Vec::new()));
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
        one("pid", "0"),
        one("pid", "-3"),
        one("pid", "4294967296"),
        one("title", "7"),
        one("wayland", "\"yes\""),
        one("minimized", "null"),
        one("frame", "{\"x\":1.5,\"y\":0,\"width\":1,\"height\":1}"),
        one("frame", "{\"x\":0,\"y\":0,\"width\":-1,\"height\":1}"),
        one("frame", "{\"x\":2097152,\"y\":0,\"width\":1,\"height\":1}"),
        one("buffer", "{\"x\":0,\"y\":0,\"width\":1}"),
        format!("[{}]", "{\"pid\":1}"),
        format!("[{}]", vec!["0"; MAX_WINDOWS + 1].join(",")),
    ] {
        assert_eq!(parse_windows(&bad), None, "{bad:.120}");
    }
}

#[test]
fn one_window_with_an_oversized_title_drops_only_itself() {
    let body = EDITOR.trim_start_matches('[').trim_end_matches(']');
    let hostile = body.replace("Text Editor", &"t".repeat(MAX_TITLE_BYTES + 1));
    let windows = parse_windows(&format!("[{hostile},{body}]")).expect("a valid reply");
    assert_eq!(windows, parse_windows(EDITOR).expect("a valid reply"));
}

#[test]
fn a_frame_sized_toolkit_starts_at_the_visible_frame() {
    let windows = parse_windows(EDITOR).expect("a valid reply");
    let place = stage_place(
        &windows,
        243,
        "New Document (Draft) - Text Editor",
        (700, 520),
    )
    .expect("one match");
    assert_eq!(place.space, rect(458, 124, 700, 520));
    assert_eq!(place.shadow(), Some((0, 0, 0, 0)));
}

#[test]
fn a_surface_sized_toolkit_starts_at_the_buffer_and_keeps_its_shadow() {
    let windows = [native(
        9,
        "gedit",
        rect(50, 32, 900, 747),
        rect(24, 9, 952, 799),
    )];
    let place = stage_place(&windows, 9, "gedit", (952, 799)).expect("one match");
    assert_eq!(place.frame, rect(50, 32, 900, 747));
    assert_eq!(place.space, rect(24, 9, 952, 799));
    assert_eq!(place.shadow(), Some((26, 23, 26, 29)));
}

#[test]
fn no_match_twins_xwayland_and_minimized_windows_place_nothing() {
    let frame = rect(10, 10, 300, 200);
    let buffer = rect(0, 0, 320, 220);
    let one = native(5, "Doc", frame, buffer);
    let elsewhere = native(5, "Doc", rect(400, 10, 300, 200), rect(390, 0, 320, 220));
    let xwayland = ShellWindow {
        wayland: false,
        ..one.clone()
    };
    let minimized = ShellWindow {
        minimized: true,
        ..elsewhere.clone()
    };
    assert!(stage_place(std::slice::from_ref(&one), 5, "Doc", (300, 200)).is_some());
    assert_eq!(
        stage_place(std::slice::from_ref(&one), 6, "Doc", (300, 200)),
        None
    );
    assert_eq!(
        stage_place(std::slice::from_ref(&one), 5, "Other", (300, 200)),
        None
    );
    assert_eq!(
        stage_place(std::slice::from_ref(&one), 5, "Doc", (301, 200)),
        None
    );
    assert_eq!(
        stage_place(std::slice::from_ref(&one), 5, "Doc", (0, 200)),
        None
    );
    assert_eq!(
        stage_place(&[one.clone(), elsewhere], 5, "Doc", (300, 200)),
        None
    );
    assert_eq!(stage_place(&[xwayland], 5, "Doc", (300, 200)), None);
    assert_eq!(stage_place(&[one, minimized], 5, "Doc", (300, 200)), None);
}

#[test]
fn a_frame_outside_its_buffer_is_not_placed() {
    let windows = [native(
        5,
        "Doc",
        rect(0, 0, 300, 200),
        rect(10, 10, 300, 200),
    )];
    assert!(stage_place(&windows, 5, "Doc", (300, 200)).is_some());
    let skewed = [native(
        5,
        "Doc",
        rect(0, 0, 310, 200),
        rect(10, 10, 300, 200),
    )];
    assert_eq!(stage_place(&skewed, 5, "Doc", (300, 200)), None);
}
