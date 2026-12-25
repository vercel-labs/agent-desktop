//! Builds the sorted Unicode environment block passed to `CreateProcessW`
//! when launching the detached cursor overlay renderer.

#[cfg(target_os = "windows")]
use super::pipe_name;

#[cfg(any(target_os = "windows", test))]
fn uppercase_utf16(units: &[u16]) -> Vec<u16> {
    let mut folded = Vec::with_capacity(units.len());
    for &unit in units {
        if let Some(ch) = char::from_u32(u32::from(unit)) {
            for upper in ch.to_uppercase() {
                let mut buf = [0u16; 2];
                folded.extend_from_slice(upper.encode_utf16(&mut buf));
            }
        } else {
            folded.push(unit);
        }
    }
    folded
}

/// Encodes a double-null-terminated Unicode environment block sorted
/// case-insensitively by key, as required by `CreateProcessW` with
/// `CREATE_UNICODE_ENVIRONMENT`. Malformed entries (empty keys, keys
/// containing `=`, or interior NULs) are dropped, and any pre-existing marker
/// entry (in any casing) is replaced.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn encode_child_environment(
    entries: impl IntoIterator<Item = (Vec<u16>, Vec<u16>)>,
    marker: &str,
    generation: &str,
) -> Vec<u16> {
    let mut sorted: std::collections::BTreeMap<Vec<u16>, (Vec<u16>, Vec<u16>)> =
        std::collections::BTreeMap::new();
    for (key, value) in entries {
        if key.is_empty() || key.contains(&(b'=' as u16)) || key.contains(&0) || value.contains(&0)
        {
            continue;
        }
        sorted.insert(uppercase_utf16(&key), (key, value));
    }
    let marker_wide: Vec<u16> = marker.encode_utf16().collect();
    let generation_wide: Vec<u16> = generation.encode_utf16().collect();
    sorted.insert(
        uppercase_utf16(&marker_wide),
        (marker_wide, generation_wide),
    );

    let mut block: Vec<u16> = Vec::new();
    for (key, value) in sorted.into_values() {
        block.extend(key);
        block.push(b'=' as u16);
        block.extend(value);
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

/// This process's environment plus the marker that turns the child into a
/// renderer, as the sorted, double-null-terminated block `CreateProcessW`
/// wants.
#[cfg(target_os = "windows")]
pub(crate) fn child_environment() -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let entries = std::env::vars_os().map(|(key, value)| {
        (
            key.encode_wide().collect::<Vec<u16>>(),
            value.encode_wide().collect::<Vec<u16>>(),
        )
    });
    encode_child_environment(
        entries,
        pipe_name::CHILD_MARKER,
        pipe_name::PROTOCOL_GENERATION,
    )
}
