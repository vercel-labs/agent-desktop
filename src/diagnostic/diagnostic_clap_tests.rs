use super::{clap_error_suggestion, clap_error_summary};

/// The shape clap emits for a missing positional: the headline carries no
/// argument name, so a summary built from it alone cannot say what is missing.
const MISSING_POSITIONAL: &str = "error: the following required arguments were not provided:\n  <VALUE>\n\nUsage: agent-desktop.exe set-value <REF> <VALUE>\n\nFor more information, try '--help'.";

#[test]
fn a_missing_argument_summary_names_the_argument() {
    let summary = clap_error_summary(MISSING_POSITIONAL);

    assert!(
        summary.contains("<VALUE>"),
        "the caller cannot act on a message that omits the missing argument, got: {summary}"
    );
    assert!(
        !summary.contains("Usage:"),
        "usage boilerplate is not actionable for a machine consumer, got: {summary}"
    );
    assert!(
        !summary.contains('\n'),
        "the envelope carries a single-line message, got: {summary}"
    );
}

#[test]
fn a_single_line_error_is_unchanged_and_an_empty_one_still_says_something() {
    assert_eq!(
        clap_error_summary("error: unexpected argument '--nope' found"),
        "error: unexpected argument '--nope' found"
    );
    assert_eq!(clap_error_summary(""), "parse error");
    assert_eq!(clap_error_summary("\n\nUsage: x"), "parse error");
}

const UNEXPECTED_POSITIONAL: &str = "error: unexpected argument 'selected' found\n\nUsage: agent-desktop click [OPTIONS] <REF>\n\nFor more information, try '--help'.";

const TIPPED_PARSE_ERROR: &str = "error: unexpected argument '--nope' found\n\n  tip: to pass '--nope' as a value, use '-- --nope'\n\nUsage: agent-desktop click <REF>\n\nFor more information, try '--help'.";

#[test]
fn a_parse_error_suggestion_carries_usage_and_the_subcommand_help_pointer() {
    let suggestion = clap_error_suggestion(UNEXPECTED_POSITIONAL, "click")
        .expect("a usage line is enough for a suggestion");

    assert!(
        suggestion.contains("Usage: agent-desktop click [OPTIONS] <REF>"),
        "the suggestion must carry clap's usage line, got: {suggestion}"
    );
    assert!(
        suggestion.contains("Run `agent-desktop click --help` for every argument."),
        "the suggestion must point at the subcommand help, got: {suggestion}"
    );
}

#[test]
fn a_parse_error_suggestion_leads_with_claps_tip() {
    let suggestion = clap_error_suggestion(TIPPED_PARSE_ERROR, "click")
        .expect("a tip and a usage line yield a suggestion");

    assert!(
        suggestion.starts_with("tip: to pass '--nope'"),
        "clap's tip is the most actionable line and must come first, got: {suggestion}"
    );
    assert!(
        suggestion.contains("Usage: agent-desktop click <REF>"),
        "the usage line follows the tip, got: {suggestion}"
    );
}

const TOP_LEVEL_PARSE_ERROR: &str = "error: unrecognized subcommand 'clik'\n\n  tip: a similar subcommand exists: 'click'\n\nUsage: agent-desktop [OPTIONS] [COMMAND]\n\nFor more information, try '--help'.";

#[test]
fn a_parse_error_without_a_subcommand_omits_the_help_pointer() {
    let suggestion = clap_error_suggestion(TOP_LEVEL_PARSE_ERROR, "unknown")
        .expect("a tip and a usage line yield a suggestion");

    assert!(suggestion.starts_with("tip: a similar subcommand exists"));
    assert!(
        !suggestion.contains("--help"),
        "no identified subcommand means no subcommand help to point at, got: {suggestion}"
    );
}

#[test]
fn a_nested_command_points_at_its_own_help() {
    let message = "error: unexpected argument '--bogus' found\n\nUsage: agent-desktop.exe session start [OPTIONS]\n\nFor more information, try '--help'.";
    let suggestion = clap_error_suggestion(message, "session").expect("a usage line");

    assert!(
        suggestion.ends_with("Run `agent-desktop session start --help` for every argument."),
        "the pointer must name the nested command, got: {suggestion}"
    );
}

#[test]
fn a_parse_error_without_tip_or_usage_still_points_at_the_command_help() {
    let message = "error: a value is required for '--app <APP>' but none was supplied\n\nFor more information, try '--help'.";

    assert_eq!(
        clap_error_suggestion(message, "snapshot").as_deref(),
        Some("Run `agent-desktop snapshot --help` for every argument.")
    );
    assert!(clap_error_suggestion(message, "unknown").is_none());
}

#[test]
fn an_unknown_flag_suggestion_lists_the_options_the_command_takes() {
    let root = crate::root_command();
    let message = "error: unexpected argument '--direction' found\n\nUsage: agent-desktop mouse-wheel --x <X> --y <Y>\n\nFor more information, try '--help'.";
    let suggestion = super::clap_error_suggestion_listing_options(message, "mouse-wheel", &root)
        .expect("a known command yields a suggestion");

    assert!(
        suggestion.contains("`mouse-wheel` takes: "),
        "got: {suggestion}"
    );
    assert!(suggestion.contains("--dy <DY>"), "got: {suggestion}");
    assert!(
        !suggestion.contains("--verbose"),
        "global options are the same everywhere and stay out, got: {suggestion}"
    );
    assert!(suggestion.ends_with("Run `agent-desktop mouse-wheel --help` for every argument."));
}

#[test]
fn listed_options_name_their_values_and_nested_commands_resolve() {
    let root = crate::root_command();
    let get = super::command_options_line(&root, "get", usize::MAX).expect("get takes arguments");
    assert!(
        get.contains("<REF>") && get.contains("--property <"),
        "got: {get}"
    );
    assert!(super::command_options_line(&root, "session start", usize::MAX).is_some());
    assert!(super::command_options_line(&root, "no-such-command", usize::MAX).is_none());
}

/// The suggestion for a real clap failure of `path` with one unknown flag, or
/// `None` when clap reads the flag as something else.
fn unknown_flag_suggestion(root: &clap::Command, path: &str, flag: &str) -> Option<String> {
    let words = std::iter::once("agent-desktop")
        .chain(path.split_whitespace())
        .chain([flag]);
    let error = root.clone().try_get_matches_from(words).err()?;
    (error.kind() == clap::error::ErrorKind::UnknownArgument).then(|| {
        super::clap_error_suggestion_listing_options(&error.to_string(), path, root)
            .expect("an unknown flag yields a suggestion")
    })
}

fn assert_complete(suggestion: &str, path: &str) {
    assert!(
        suggestion.chars().count() <= super::SUGGESTION_CHARS,
        "{path}: over the bound, got: {suggestion}"
    );
    assert!(
        suggestion.contains("\nUsage: agent-desktop") || suggestion.starts_with("Usage:"),
        "{path}: lost the usage line, got: {suggestion}"
    );
    assert!(
        suggestion.ends_with("--help` for every argument."),
        "{path}: lost the help pointer, got: {suggestion}"
    );
    assert!(!suggestion.contains("<truncated"), "{path}: {suggestion}");
}

fn walk(command: &clap::Command, path: &str, visit: &mut impl FnMut(&clap::Command, &str)) {
    for child in command.get_subcommands() {
        let child_path = format!("{path} {}", child.get_name()).trim().to_owned();
        visit(child, &child_path);
        walk(child, &child_path, visit);
    }
}

#[test]
fn every_command_keeps_its_usage_and_help_pointer_within_the_bound() {
    let root = crate::root_command();
    let (mut commands, mut plain, mut tipped) = (0, 0, 0);
    walk(&root, "", &mut |command, path| {
        commands += 1;
        if let Some(suggestion) = unknown_flag_suggestion(&root, path, "--bogus") {
            plain += 1;
            assert_complete(&suggestion, path);
        }
        for long in command.get_arguments().filter_map(clap::Arg::get_long) {
            let misspelled = format!("--{long}x");
            if let Some(suggestion) = unknown_flag_suggestion(&root, path, &misspelled) {
                tipped += usize::from(suggestion.starts_with("tip:"));
                assert_complete(&suggestion, path);
            }
        }
    });
    assert_eq!(plain, commands, "every command rejects an unknown flag");
    assert!(
        tipped > commands,
        "misspelled flags bring clap's tips: {tipped}"
    );
}

#[test]
fn options_that_do_not_fit_are_dropped_whole() {
    let root = crate::root_command();
    let full = super::command_options_line(&root, "cursor-overlay enable", usize::MAX)
        .expect("the longest command takes options");
    let length = full.chars().count();
    let options = full.split(", ").collect::<Vec<_>>();

    let exact = super::command_options_line(&root, "cursor-overlay enable", length);
    assert_eq!(exact.as_deref(), Some(full.as_str()));
    for max_chars in 0..length {
        let Some(line) = super::command_options_line(&root, "cursor-overlay enable", max_chars)
        else {
            continue;
        };
        assert!(line.chars().count() <= max_chars, "got: {line}");
        let kept = line.strip_suffix(", …").expect("a cut list says so");
        let kept = kept.split(", ").collect::<Vec<_>>();
        assert_eq!(kept, options[..kept.len()], "options stay whole");
    }
    assert!(super::command_options_line(&root, "cursor-overlay enable", 20).is_none());
}

#[test]
fn an_oversized_tip_is_dropped_before_the_usage_and_the_help_pointer() {
    let root = crate::root_command();
    let flag = format!("--{}", "x".repeat(600));
    let message = format!(
        "error: unexpected argument '{flag}' found\n\n  tip: to pass '{flag}' as a value, use '-- {flag}'\n\nUsage: agent-desktop get [OPTIONS] <REF>\n\nFor more information, try '--help'."
    );
    let suggestion = super::clap_error_suggestion_listing_options(&message, "get", &root)
        .expect("a known command yields a suggestion");

    assert_complete(&suggestion, "get");
    assert!(suggestion.starts_with("`get` takes: "), "got: {suggestion}");
}
