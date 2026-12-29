use super::tests::{argv_in, fixture};
use super::*;

#[test]
fn suffix_ids_round_trip_and_ambiguous_names_suggest_desktop_ids() {
    let fixture = fixture(
        &[
            (
                "edit",
                "Name=Files\nType=Application\nExec=launch03-short-bin",
            ),
            (
                "edit.desktop",
                "Name=Files\nType=Application\nExec=launch03-long-bin",
            ),
        ],
        &["launch03-short-bin", "launch03-long-bin"],
    );
    let short = fixture.search.path_dirs[0].join("launch03-short-bin");
    let long = fixture.search.path_dirs[0].join("launch03-long-bin");
    assert_eq!(
        argv_in(&fixture, "edit").unwrap(),
        [short.to_str().unwrap()]
    );
    assert_eq!(
        argv_in(&fixture, "edit.desktop").unwrap(),
        [long.to_str().unwrap()]
    );
    let error = resolve("Files", &[], &fixture.search, &fixture.index)
        .err()
        .expect("a shared name is refused");
    assert_eq!(error.code, ErrorCode::AmbiguousTarget);
    assert_eq!(error.disposition, DeliverySemantics::not_delivered());
    let (_, list) = error.message.split_once(": ").expect("listed ids");
    let listed: Vec<&str> = list.split(", ").collect();
    assert_eq!(listed, ["edit", "edit.desktop"]);
    for (id, expected) in listed.iter().zip([short, long]) {
        assert_eq!(argv_in(&fixture, id).unwrap(), [expected.to_str().unwrap()]);
    }
    let suggestion = error.suggestion.expect("suggestion");
    assert!(!suggestion.contains("snapshot"));
    assert!(suggestion.contains("desktop"));
}
