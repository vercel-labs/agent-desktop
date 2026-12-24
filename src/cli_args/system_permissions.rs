use clap::Parser;
use serde::Deserialize;

#[derive(Parser, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PermissionsArgs {
    #[arg(
        long,
        help = "Request missing permissions in the bounded isolated helper"
    )]
    #[serde(default)]
    pub request: bool,
    #[arg(
        long,
        help = "Open System Settings with an on-screen guide for granting the missing permissions (macOS)"
    )]
    #[serde(default)]
    pub guide: bool,
}
