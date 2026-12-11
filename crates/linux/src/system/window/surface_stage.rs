use super::surface_state::Placement;
use crate::system::registry::listed_window::ListedWindow;
use crate::system::shell::extension::ShellWindow;
use crate::system::shell::extension::shell_window::stage_place;
use crate::tree::placement::transform::Transform;

/// The placement GNOME Shell gives a native Wayland frame: its visible frame,
/// the client-side shadow around it inside the rectangle its toolkit's window
/// coordinates start at, and the transform from that start at the stage's own
/// scale. `None` unless exactly one of its windows matches the frame.
pub(super) fn stage_placement(
    window: &ListedWindow,
    shell: &[ShellWindow],
    generation: u64,
) -> Option<Placement> {
    let extents = window.frame.extents?;
    let size = (extents.width, extents.height);
    let place = stage_place(shell, window.frame.pid, &window.frame.title, size)?;
    Some(Placement::Known {
        visible: place.frame,
        shadow: place.shadow()?,
        transform: Transform::on_stage(generation, place, (extents.x, extents.y))?,
    })
}
