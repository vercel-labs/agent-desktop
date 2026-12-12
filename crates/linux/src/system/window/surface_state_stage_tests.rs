use super::place_tests::windows;
use super::*;
use agent_desktop_core::Rect;

fn shell_window(frame: Extents, buffer: Extents) -> ShellWindow {
    ShellWindow {
        pid: 321,
        title: "Doc".to_owned(),
        wayland: true,
        minimized: false,
        frame,
        buffer,
    }
}

fn staged(
    listed: &mut [ListedWindow],
    endpoint: Endpoint,
    shell: Option<&[ShellWindow]>,
) -> Vec<SurfaceState> {
    let native = X11Read::NotX11;
    let read = || shell.map(<[ShellWindow]>::to_vec);
    let evidence = SurfaceEvidence {
        native: &native,
        desktops: None,
        stack: None,
        endpoint,
        generation: 3,
        shell: Some(&read),
    };
    let states = surface_states(listed, &evidence);
    crate::system::window::window_listing::project(listed, &states, &native);
    states
}

fn sized(width: i32, height: i32) -> Vec<ListedWindow> {
    let mut listed = windows(("gtk", "4.14.5"));
    listed[0].frame.extents = Some(Extents {
        x: 0,
        y: 0,
        width,
        height,
    });
    listed
}

const FRAME: Extents = Extents {
    x: 458,
    y: 124,
    width: 700,
    height: 520,
};
const BUFFER: Extents = Extents {
    x: 397,
    y: 69,
    width: 822,
    height: 642,
};

#[test]
fn a_native_wayland_frame_the_shell_places_lists_its_visible_frame() {
    let shell = [shell_window(FRAME, BUFFER)];
    for (size, origin, shadow) in [
        ((700, 520), (458, 124), (0, 0, 0, 0)),
        ((822, 642), (397, 69), (61, 55, 61, 67)),
    ] {
        let mut listed = sized(size.0, size.1);
        let states = staged(&mut listed, Endpoint::WaylandOnly, Some(&shell));
        assert!(states[0].on_stage());
        assert_eq!(
            listed[0].info.bounds,
            Some(Rect {
                x: 458.0,
                y: 124.0,
                width: 700.0,
                height: 520.0
            })
        );
        let Placement::Known {
            shadow: placed,
            transform,
            ..
        } = states[0].placement
        else {
            panic!("a placed frame");
        };
        assert_eq!(placed, shadow);
        let calibration = transform.calibration().copied().expect("calibrated");
        assert_eq!(calibration.origin(), origin);
        assert_eq!(calibration.space(), Space::Window);
        assert_eq!(states[0].pointer_transform(), Some(transform));
    }
}

#[test]
fn a_frame_on_another_monitor_does_not_add_its_origin_twice() {
    let frame = Extents {
        x: 1920,
        y: 32,
        width: 800,
        height: 600,
    };
    let shell = [shell_window(frame, frame)];
    let mut listed = sized(800, 600);
    listed[0].frame.extents = Some(Extents { y: 0, ..frame });
    let states = staged(&mut listed, Endpoint::WaylandOnly, Some(&shell));
    let calibration = *states[0].transform().calibration().expect("calibrated");
    assert_eq!(
        calibration.to_device(Extents {
            x: 1950,
            y: 40,
            width: 100,
            height: 30
        }),
        Some(Extents {
            x: 1950,
            y: 72,
            width: 100,
            height: 30
        })
    );
}

#[test]
fn without_a_shell_match_a_native_wayland_frame_stays_unplaced_as_before() {
    let other = [ShellWindow {
        title: "Other".to_owned(),
        ..shell_window(FRAME, BUFFER)
    }];
    for shell in [None, Some(&other[..])] {
        let mut listed = sized(700, 520);
        let states = staged(&mut listed, Endpoint::WaylandOnly, shell);
        assert!(!states[0].on_stage());
        assert_eq!(listed[0].info.bounds, None);
        assert_eq!(
            states[0].placement,
            Placement::Unknown(Uncalibrated::NoWindowOrigin)
        );
        assert_eq!(states[0].pointer_transform(), None);
    }
}

#[test]
fn the_shell_never_places_a_frame_the_x11_reads_own() {
    let shell = [shell_window(FRAME, BUFFER)];
    for endpoint in [Endpoint::X11Native, Endpoint::Unknown] {
        let mut with_shell = sized(700, 520);
        let mut without = sized(700, 520);
        let placed = staged(&mut with_shell, endpoint, Some(&shell));
        let base = staged(&mut without, endpoint, None);
        assert_eq!(placed, base);
        assert!(!placed[0].on_stage());
        assert_eq!(with_shell[0].info.bounds, without[0].info.bounds);
    }
}

#[test]
fn the_shell_is_read_only_for_a_pass_with_a_native_wayland_frame() {
    let reads = std::cell::Cell::new(0);
    let read = || {
        reads.set(reads.get() + 1);
        Some(vec![shell_window(FRAME, BUFFER)])
    };
    let native = X11Read::NotX11;
    for (endpoint, want) in [
        (Endpoint::X11Native, 0),
        (Endpoint::Unknown, 0),
        (Endpoint::WaylandOnly, 1),
    ] {
        reads.set(0);
        let listed = sized(700, 520);
        let evidence = SurfaceEvidence {
            native: &native,
            desktops: None,
            stack: None,
            endpoint,
            generation: 3,
            shell: Some(&read),
        };
        surface_states(&listed, &evidence);
        assert_eq!(reads.get(), want, "{endpoint:?}");
    }
}
