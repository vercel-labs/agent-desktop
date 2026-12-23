use super::imp::read;
use super::{alignment, hex_color};
use crate::system::test_support::apartment::ensure_test_apartment;
use crate::system::test_support::test_time::deadline;
use crate::tree::automation::automation_client;
use crate::tree::element::UIAElement;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use uiautomation::types::Handle;
use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DispatchMessageW, GetMessageW, MSG, PostMessageW, SendMessageW, WM_QUIT,
    WM_USER, WS_OVERLAPPEDWINDOW,
};

const EM_SETTEXTEX: u32 = WM_USER + 97;
const ES_MULTILINE: u32 = 4;
const DOCUMENT: &[u8] =
    b"{\\rtf1\\ansi{\\fonttbl{\\f0 Arial;}}{\\colortbl;\\red51\\green102\\blue153;}\
\\pard\\qc\\f0\\b\\fs48\\cf1 Heading\\par\
\\pard\\ql\\b0\\fs24\\cf0 plain \\i slanted\\i0  tail\\par}\0";

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

/// Owns a rich edit control on its own thread, which answers UI Automation
/// until it receives `WM_QUIT`.
fn host_document(sender: Sender<isize>) {
    unsafe {
        LoadLibraryW(wide("Msftedit.dll").as_ptr());
        let window = CreateWindowExW(
            0,
            wide("RICHEDIT50W").as_ptr(),
            wide("").as_ptr(),
            WS_OVERLAPPEDWINDOW | ES_MULTILINE,
            0,
            0,
            400,
            300,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        );
        let default_flags_and_code_page = [0_u32; 2];
        SendMessageW(
            window,
            EM_SETTEXTEX,
            default_flags_and_code_page.as_ptr() as usize,
            DOCUMENT.as_ptr() as isize,
        );
        let _ = sender.send(window as isize);
        let mut message = MSG::default();
        while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

#[test]
fn a_rich_edit_document_reads_as_its_runs_and_pages_by_offset() {
    let (sender, receiver) = channel();
    let host = std::thread::spawn(move || host_document(sender));
    let window = receiver
        .recv_timeout(Duration::from_secs(5))
        .expect("the control was created");
    ensure_test_apartment();
    let element = automation_client()
        .expect("a UIA client is available")
        .element_from_handle(Handle::from(window))
        .expect("the control resolves");
    let handle = UIAElement::from(element).into_native_handle();

    let whole = read(&handle, 0, 4_096, deadline(5_000)).expect("the document reads");
    let heading = &whole.runs[0];
    assert!(heading.text.starts_with("Heading"), "{whole:?}");
    assert_eq!(heading.style.font_size_pt, Some(24.0), "{whole:?}");
    assert_eq!(heading.style.bold, Some(true), "{whole:?}");
    assert_eq!(heading.style.alignment, Some("center"), "{whole:?}");
    assert_eq!(heading.style.color_hex.as_deref(), Some("#336699"));
    let slanted = whole
        .runs
        .iter()
        .find(|run| run.text == "slanted")
        .unwrap_or_else(|| panic!("no italic run: {whole:?}"));
    assert_eq!(slanted.style.italic, Some(true));
    assert_eq!(slanted.style.bold, Some(false));
    assert_eq!(slanted.end - slanted.start, 7, "{whole:?}");
    assert!(!whole.truncated, "{whole:?}");

    let page = read(&handle, slanted.start + 1, 3, deadline(5_000)).expect("a page reads");
    assert_eq!(page.runs.len(), 1, "{page:?}");
    assert_eq!(page.runs[0].text, "lan");
    assert_eq!(page.runs[0].start, slanted.start + 1);
    assert!(page.truncated);

    unsafe {
        PostMessageW(window as _, WM_QUIT, 0, 0);
    }
    let _ = host.join();
}

#[test]
fn values_outside_the_documented_range_are_left_out() {
    assert_eq!(hex_color(0x0099_6633).as_deref(), Some("#336699"));
    assert_eq!(hex_color(-1), None);
    assert_eq!(alignment(2), Some("right"));
    assert_eq!(alignment(-1), None);
}
