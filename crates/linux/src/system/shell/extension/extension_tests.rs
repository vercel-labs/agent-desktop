use super::*;

const STATES: [ExtensionState; 3] = [
    ExtensionState::Unavailable,
    ExtensionState::Connected,
    ExtensionState::Degraded,
];

#[test]
fn every_kept_state_and_every_use_settles_as_the_table_says() {
    use ExtensionState::{Connected as C, Degraded as D, Unavailable as U};
    let uses = [
        Seen::Probed(U),
        Seen::Probed(C),
        Seen::Probed(D),
        Seen::Gone,
        Seen::Transient,
    ];
    let table = [
        (None, [None, Some(C), Some(D), None, None]),
        (Some(C), [None, Some(C), Some(D), None, Some(C)]),
        (Some(D), [None, Some(C), Some(D), None, Some(D)]),
        (Some(U), [None, Some(C), Some(D), None, Some(U)]),
    ];
    for (kept, row) in table {
        for (seen, want) in uses.into_iter().zip(row) {
            assert_eq!(settle(kept, seen), want, "{kept:?} {seen:?}");
        }
    }
}

#[test]
fn transient_probe_preserves_connected_owner() {
    let memo = ExtensionMemo::new();
    memo.keep(Seen::Probed(ExtensionState::Connected), ":1.5".into());
    memo.keep(Seen::Transient, String::new());
    assert_eq!(
        memo.0.lock().unwrap().clone(),
        Some((ExtensionState::Connected, ":1.5".into()))
    );
}

#[test]
fn only_the_desktop_owner_at_this_version_connects() {
    use ExtensionState::{Connected, Degraded, Unavailable};
    let v = PROTOCOL_VERSION;
    let table = [
        (None, true, Some(v), Unavailable),
        (Some(41), true, Some(v), Connected),
        (Some(41), false, Some(v), Degraded),
        (Some(41), true, Some(v + 1), Degraded),
        (Some(41), true, Some(0), Degraded),
        (Some(41), true, None, Degraded),
        (Some(41), false, None, Degraded),
    ];
    for (owner, serves, version, want) in table {
        assert_eq!(
            judge(owner, serves, version),
            want,
            "{owner:?} {serves} {version:?}"
        );
    }
}

#[test]
fn a_missing_owner_or_method_means_the_extension_left() {
    let gone = |name: &str| {
        let call = zbus::message::Message::method_call("/probe", "Probe")
            .and_then(|builder| builder.build(&()))
            .expect("a method call message must build");
        let reply = zbus::message::Message::error(&call.header(), name)
            .and_then(|builder| builder.build(&()))
            .expect("an error reply must build");
        zbus::Error::MethodError(name.try_into().expect("a valid error name"), None, reply)
    };
    for name in GONE {
        assert_eq!(seen_after(&gone(name)), Seen::Gone, "{name}");
    }
    assert_eq!(
        seen_after(&gone("org.freedesktop.DBus.Error.AccessDenied")),
        Seen::Transient
    );
    assert_eq!(
        seen_after(&zbus::Error::InputOutput(std::sync::Arc::new(
            std::io::Error::from(std::io::ErrorKind::TimedOut)
        ))),
        Seen::Transient
    );
}

#[test]
fn off_wayland_the_extension_is_unavailable_and_never_asked() {
    use crate::system::display::session_capabilities::DesktopTransport;
    let caps = SessionCapabilities::for_test(DesktopTransport::X11Native(":9".into()), None);
    let deadline = Deadline::after(1_000).expect("a deadline");
    let memo = ExtensionMemo::new();
    let extension = Extension::new(&caps, &memo);
    assert_eq!(extension.state(deadline), ExtensionState::Unavailable);
    assert_eq!(extension.windows(deadline), None);
    let request = cursor_request::cursor_request(
        &agent_desktop_core::CursorOverlayControl::disable("s1".to_owned()),
    );
    assert_eq!(
        extension.update_cursor(&request, deadline).ok(),
        Some(CursorDelivery::NotConnected)
    );
    assert_eq!(extension.while_held(deadline, || 7), 7);
    assert_eq!(memo.kept(), None);
}

#[test]
fn a_connected_cursor_request_that_gets_no_answer_is_a_delivery_failure() {
    use crate::system::display::session_capabilities::DesktopTransport;
    let caps = SessionCapabilities::for_test(DesktopTransport::Wayland("/missing".into()), None);
    let memo = ExtensionMemo::new();
    memo.keep(
        Seen::Probed(ExtensionState::Connected),
        ":987654321.987654321".into(),
    );
    let extension = Extension::new(&caps, &memo);
    let deadline = Deadline::after(1_000).expect("deadline");
    assert_eq!(
        extension.update_cursor("{}", deadline).ok(),
        Some(CursorDelivery::Failed)
    );
}

#[test]
fn a_gone_owner_clears_the_memo_but_a_transient_failure_preserves_it() {
    let memo = ExtensionMemo::new();
    memo.keep(Seen::Probed(ExtensionState::Connected), ":1.42".into());
    memo.keep(Seen::Transient, String::new());
    assert_eq!(reported_state(Seen::Transient), ExtensionState::Unavailable);
    assert_eq!(
        *memo.0.lock().expect("memo lock"),
        Some((ExtensionState::Connected, ":1.42".into()))
    );
    memo.keep(Seen::Gone, String::new());
    assert_eq!(*memo.0.lock().expect("memo lock"), None);
}

#[test]
fn every_state_names_itself_for_status() {
    let names: Vec<&str> = STATES.iter().map(|state| state.as_str()).collect();
    assert_eq!(names, ["unavailable", "connected", "degraded"]);
}
