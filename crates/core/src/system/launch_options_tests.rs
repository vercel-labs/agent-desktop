use super::*;

#[test]
fn default_preserves_attach_if_running_semantics() {
    let options = LaunchOptions::default();

    assert!(
        options.attach_if_running,
        "default LaunchOptions must attach to an already-running instance, matching \
         launch_app's historical behavior; a derived Default would silently flip this to \
         false and turn every unmodified caller into a --no-attach launch"
    );
    assert!(options.args.is_empty());
    assert!(options.env.is_empty());
    assert!(options.cwd.is_none());
}

#[test]
fn explicit_no_attach_overrides_the_default() {
    let options = LaunchOptions {
        attach_if_running: false,
        ..Default::default()
    };

    assert!(!options.attach_if_running);
}

#[test]
fn instance_selector_rejects_conflicting_launch_options() {
    let empty_token = LaunchOptions {
        process_instance: Some(String::new()),
        ..Default::default()
    };
    assert_eq!(
        empty_token.validate_instance_selector().unwrap_err().code,
        crate::ErrorCode::InvalidArgs
    );

    let no_attach = LaunchOptions {
        pid: Some(crate::ProcessId::new(42)),
        attach_if_running: false,
        ..Default::default()
    };
    assert_eq!(
        no_attach.validate_instance_selector().unwrap_err().code,
        crate::ErrorCode::InvalidArgs
    );

    let with_cdp = LaunchOptions {
        pid: Some(crate::ProcessId::new(42)),
        cdp_port: Some(9222),
        ..Default::default()
    };
    assert_eq!(
        with_cdp.validate_instance_selector().unwrap_err().code,
        crate::ErrorCode::InvalidArgs
    );

    let with_args = LaunchOptions {
        pid: Some(crate::ProcessId::new(42)),
        args: vec!["--flag".into()],
        ..Default::default()
    };
    assert_eq!(
        with_args.validate_instance_selector().unwrap_err().code,
        crate::ErrorCode::InvalidArgs
    );
}
