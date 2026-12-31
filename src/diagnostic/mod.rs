/// Writes one diagnostic line to stderr and drops a failed write. `eprintln!`
/// panics when stderr is closed, and a panic aborts this binary, so every
/// diagnostic goes through here.
pub(crate) fn note(message: impl std::fmt::Display) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{message}");
}

pub(crate) fn report_output_failure(error: std::io::Error) -> std::process::ExitCode {
    note(format_args!(
        "agent-desktop: failed to write response to stdout: {error}"
    ));
    std::process::ExitCode::FAILURE
}

const UNKNOWN_COMMAND_NAME: &str = "unknown";

pub(crate) fn clap_command_name(args: impl IntoIterator<Item = String>) -> String {
    let command = crate::root_command();
    let global_flags: Vec<_> = command
        .get_arguments()
        .filter(|arg| arg.is_global_set())
        .map(|arg| {
            (
                arg.get_long().map(str::to_owned),
                arg.get_short(),
                matches!(
                    arg.get_action(),
                    clap::ArgAction::Set | clap::ArgAction::Append
                ),
            )
        })
        .collect();
    let subcommands: Vec<_> = command
        .get_subcommands()
        .map(|subcommand| {
            (
                subcommand.get_name().to_owned(),
                subcommand
                    .get_all_aliases()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let mut args = args.into_iter().peekable();
    while let Some(token) = args.next() {
        if let Some(long) = token.strip_prefix("--") {
            let flag = long.split('=').next().unwrap_or(long);
            if let Some((_, _, takes_value)) = global_flags
                .iter()
                .find(|(name, _, _)| name.as_deref() == Some(flag))
            {
                if *takes_value && !long.contains('=') {
                    args.next();
                }
                continue;
            }
        } else if token.starts_with('-') && token.len() == 2 {
            let short = token.chars().nth(1);
            if let Some((_, _, takes_value)) = global_flags
                .iter()
                .find(|(_, candidate, _)| *candidate == short)
            {
                if *takes_value {
                    args.next();
                }
                continue;
            }
        }
        if let Some((name, _)) = subcommands
            .iter()
            .find(|(name, aliases)| token == *name || aliases.contains(&token))
        {
            return name.clone();
        }
    }
    UNKNOWN_COMMAND_NAME.to_owned()
}

pub(crate) fn bounded_text(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_none() {
        return prefix;
    }
    format!("{prefix}… <truncated; {} bytes total>", text.len())
}

pub(crate) fn token_label(token: &str) -> String {
    if token.len() <= 64
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        format!("'{token}'")
    } else {
        format!("token of {} bytes", token.len())
    }
}

#[cfg(test)]
#[path = "diagnostic_tests.rs"]
mod tests;

/// Collapses a clap parse error into one line that still names the offending
/// argument.
///
/// Clap puts its headline on the first line and the argument names on the
/// lines below it, then a blank line, then usage and help boilerplate. Taking
/// only the first line yields "the following required arguments were not
/// provided:" with nothing after the colon, which tells a caller nothing about
/// what to fix. This keeps everything up to the blank line and drops the
/// boilerplate a machine consumer cannot act on.
pub(crate) fn clap_error_summary(message: &str) -> String {
    let summary = message
        .lines()
        .take_while(|line| !line.trim().is_empty())
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if summary.is_empty() {
        return "parse error".to_owned();
    }
    summary
}

/// Builds the `suggestion` for a clap parse failure: every `tip:` line clap
/// printed, its `Usage:` line, then a pointer at the failing command's
/// `--help`. The command path comes from the usage line, which names a nested
/// command in full (`session start`); without one it is `command_name`, and
/// `UNKNOWN_COMMAND_NAME` there means no command was identified, so the
/// pointer is dropped. `None` when there is nothing to say.
pub(crate) fn clap_error_suggestion(message: &str, command_name: &str) -> Option<String> {
    suggestion_with(message, command_name, |_, _| None)
}

/// `clap_error_suggestion` plus, after clap's tips, the options the failing
/// command takes, so a caller that guessed a flag or wrote a value without its
/// flag learns the real ones without a `--help` round trip.
pub(crate) fn clap_error_suggestion_listing_options(
    message: &str,
    command_name: &str,
    root: &clap::Command,
) -> Option<String> {
    suggestion_with(message, command_name, |path, max_chars| {
        command_options_line(root, path, max_chars)
    })
}

/// The usage line and the `--help` pointer are reserved first, then the tips,
/// and the options take what is left of `SUGGESTION_CHARS`, so the caller never
/// loses the usage or the pointer to a long command. A tip that does not fit is
/// dropped whole: only one that echoes an oversized argument can be that long.
fn suggestion_with(
    message: &str,
    command_name: &str,
    options_for: impl FnOnce(&str, usize) -> Option<String>,
) -> Option<String> {
    let lines = || message.lines().map(str::trim);
    let usage = lines().find(|line| line.starts_with("Usage:"));
    let help_path = usage
        .and_then(usage_command_path)
        .or_else(|| (command_name != UNKNOWN_COMMAND_NAME).then(|| command_name.to_owned()));
    let help = help_path
        .as_deref()
        .map(|path| format!("Run `agent-desktop {path} --help` for every argument."));
    let closing = usage.map(str::to_owned).into_iter().chain(help);
    let closing = closing.collect::<Vec<_>>();
    let mut left = closing.iter().fold(SUGGESTION_CHARS, |left, line| {
        left.saturating_sub(line.chars().count() + 1)
    });
    let mut parts = Vec::new();
    for tip in lines().filter(|line| line.starts_with("tip:")) {
        if let Some(rest) = left.checked_sub(tip.chars().count() + 1) {
            left = rest;
            parts.push(tip.to_owned());
        }
    }
    parts.extend(help_path.and_then(|path| options_for(&path, left)));
    parts.extend(closing);
    (!parts.is_empty()).then(|| parts.join("\n"))
}

/// The bound on `error.suggestion` for a parse failure.
pub(crate) const SUGGESTION_CHARS: usize = 512;
const MORE_OPTIONS: &str = ", …";
const LISTED_VALUES: usize = 8;

/// One line naming the arguments `path` takes. Global options are left out:
/// they are the same for every command and `--help` lists them. Arguments that
/// do not fit in `max_chars` are dropped whole, from the end, behind `, …`;
/// `None` when not even one fits.
pub(crate) fn command_options_line(
    root: &clap::Command,
    path: &str,
    max_chars: usize,
) -> Option<String> {
    let mut command = root;
    for name in path.split_whitespace() {
        command = command
            .get_subcommands()
            .find(|candidate| candidate.get_name() == name)?;
    }
    let arguments = command
        .get_arguments()
        .filter(|arg| !arg.is_global_set() && !arg.is_hide_set())
        .filter(|arg| !matches!(arg.get_id().as_str(), "help" | "version"))
        .map(describe_argument)
        .collect::<Vec<_>>();
    (1..=arguments.len()).rev().find_map(|count| {
        let more = if count < arguments.len() {
            MORE_OPTIONS
        } else {
            ""
        };
        let line = format!("`{path}` takes: {}{more}", arguments[..count].join(", "));
        (line.chars().count() <= max_chars).then_some(line)
    })
}

fn describe_argument(arg: &clap::Arg) -> String {
    let values = arg
        .get_possible_values()
        .into_iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| value.get_name().to_owned())
        .collect::<Vec<_>>();
    let placeholder = if !values.is_empty() && values.len() <= LISTED_VALUES {
        format!("<{}>", values.join("|"))
    } else {
        let name = arg
            .get_value_names()
            .and_then(|names| names.first())
            .map_or_else(|| arg.get_id().as_str().to_uppercase(), ToString::to_string);
        format!("<{name}>")
    };
    let takes_value = matches!(
        arg.get_action(),
        clap::ArgAction::Set | clap::ArgAction::Append
    );
    match arg.get_long() {
        Some(long) if takes_value => format!("--{long} {placeholder}"),
        Some(long) => format!("--{long}"),
        None => placeholder,
    }
}

/// The command path of a clap `Usage:` line: the words after the binary name
/// up to the first option, argument or placeholder.
fn usage_command_path(usage: &str) -> Option<String> {
    let path = usage
        .split_whitespace()
        .skip(2)
        .take_while(|word| !word.starts_with(['[', '<', '-']))
        .collect::<Vec<_>>()
        .join(" ");
    (!path.is_empty()).then_some(path)
}

#[cfg(test)]
#[path = "diagnostic_clap_tests.rs"]
mod clap_tests;
