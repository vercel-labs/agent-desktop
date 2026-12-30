use clap::Args;

#[derive(Args, Debug, Default)]
pub(crate) struct InteractionArgs {
    #[arg(
        long,
        global = true,
        conflicts_with = "allow_focus",
        help = "Prefer physical delivery for natural input commands and permit focus/cursor side effects. Default is strict headless semantic delivery."
    )]
    pub headed: bool,
    #[arg(
        long,
        global = true,
        conflicts_with = "headed",
        help = "Allow actions that take key focus, raise a window, or send real keyboard input without moving the pointer. Default is strict headless semantic delivery."
    )]
    pub allow_focus: bool,
}
