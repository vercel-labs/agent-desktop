use super::surface_state::{Placement, SurfaceTransport};
use crate::system::registry::listed_window::ListedWindow;
use crate::system::shell::extension::{PlaceQuery, StagePlace};
use crate::tree::placement::transform::{Space, Transform};

pub(crate) type ShellPlaces<'a> = dyn Fn(&[PlaceQuery]) -> Option<Vec<Option<StagePlace>>> + 'a;

/// The placement of a native Wayland window from the rectangle the compositor
/// reported for it, or `None` when the frame is outside that rectangle.
pub(super) fn stage_placement(
    window: &ListedWindow,
    place: StagePlace,
    generation: u64,
) -> Option<Placement> {
    let extents = window
        .frame
        .extents
        .filter(|extents| extents.width > 0 && extents.height > 0)?;
    let shadow = place.shadow()?;
    Some(Placement::Known {
        visible: place.frame,
        shadow,
        transform: Transform::on_stage(
            generation,
            place,
            Space::of(window.frame.global_position),
            (extents.x, extents.y),
        )?,
    })
}

/// Asks the shell once for the placements of every native Wayland frame in
/// `windows` whose AT-SPI frame facts are complete enough to query.
pub(super) fn stage_places(
    windows: &[ListedWindow],
    transports: &[SurfaceTransport],
    shell: Option<&ShellPlaces<'_>>,
) -> Vec<Option<StagePlace>> {
    let mut queries = Vec::new();
    let mut query_of = vec![None; windows.len()];
    for (index, (window, transport)) in windows.iter().zip(transports).enumerate() {
        if *transport != SurfaceTransport::WaylandNative {
            continue;
        }
        let Some(extents) = window.frame.extents else {
            continue;
        };
        let Some(query) = PlaceQuery::new(
            window.frame.pid,
            window.frame.title.clone(),
            extents.width,
            extents.height,
        ) else {
            continue;
        };
        query_of[index] = Some(queries.len());
        queries.push(query);
    }
    let places = if queries.is_empty() {
        None
    } else {
        shell.and_then(|read| read(&queries))
    };
    query_of
        .into_iter()
        .map(|index| {
            let query = index?;
            places.as_ref()?.get(query).copied().flatten()
        })
        .collect()
}
