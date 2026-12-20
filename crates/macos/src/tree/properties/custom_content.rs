use crate::tree::properties::binary_plist::{BinaryPlist, PlistObject};

/// The label of the `AXCustomContent` entry that carries an element's
/// accessible description.
const DESCRIPTION_LABEL: &str = "description";

/// An archive larger than this is not a list of short labelled strings and is
/// not decoded.
const MAX_ARCHIVE_BYTES: usize = 64 * 1024;

/// How many custom-content entries are inspected for a description.
const MAX_ENTRIES: usize = 32;

/// The accessible description an `AXCustomContent` value carries.
///
/// A web view can publish an element's description (`aria-describedby`) only
/// as a custom-content entry labelled `description` and leave `AXDescription`
/// holding the name, while the element's children, where the text could
/// otherwise be read, are pruned. The value crosses the accessibility API as an
/// `NSKeyedArchiver` archive of `AXCustomContent` objects; this reads the first
/// entry with that label and a non-blank value.
pub(crate) fn description_from_archive(bytes: &[u8]) -> Option<String> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return None;
    }
    let archive = KeyedArchive::parse(bytes)?;
    let PlistObject::Array(entries) = archive.member(&archive.root()?, "NS.objects")? else {
        return None;
    };
    entries.into_iter().take(MAX_ENTRIES).find_map(|entry| {
        let PlistObject::Dict(entry) = archive.followed(archive.plist.object(entry)?)? else {
            return None;
        };
        let label = archive.text(&entry, "label")?;
        let value = archive.text(&entry, "value")?;
        (label.trim().eq_ignore_ascii_case(DESCRIPTION_LABEL) && !value.trim().is_empty())
            .then_some(value)
    })
}

/// The `$objects` table of an `NSKeyedArchiver` archive, through which every
/// archived reference (`UID`) is resolved.
struct KeyedArchive<'a> {
    plist: BinaryPlist<'a>,
    top: Vec<(usize, usize)>,
    objects: Vec<usize>,
}

impl<'a> KeyedArchive<'a> {
    fn parse(bytes: &'a [u8]) -> Option<Self> {
        let plist = BinaryPlist::parse(bytes)?;
        let PlistObject::Dict(top) = plist.object(plist.top())? else {
            return None;
        };
        let mut archive = Self {
            plist,
            top,
            objects: Vec::new(),
        };
        let PlistObject::Array(objects) = archive.raw_member(&archive.top, "$objects")? else {
            return None;
        };
        archive.objects = objects;
        Some(archive)
    }

    fn root(&self) -> Option<Vec<(usize, usize)>> {
        let PlistObject::Dict(top) = self.raw_member(&self.top, "$top")? else {
            return None;
        };
        match self.member(&top, "root")? {
            PlistObject::Dict(root) => Some(root),
            _ => None,
        }
    }

    fn text(&self, dict: &[(usize, usize)], key: &str) -> Option<String> {
        match self.member(dict, key)? {
            PlistObject::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The value of `key`, with an archived reference resolved to its object.
    fn member(&self, dict: &[(usize, usize)], key: &str) -> Option<PlistObject> {
        self.followed(self.raw_member(dict, key)?)
    }

    fn followed(&self, object: PlistObject) -> Option<PlistObject> {
        match object {
            PlistObject::Uid(uid) => {
                let index = usize::try_from(uid).ok()?;
                self.plist.object(*self.objects.get(index)?)
            }
            other => Some(other),
        }
    }

    fn raw_member(&self, dict: &[(usize, usize)], key: &str) -> Option<PlistObject> {
        dict.iter().find_map(|(name, value)| {
            matches!(self.plist.object(*name)?, PlistObject::Text(text) if text == key)
                .then(|| self.plist.object(*value))
                .flatten()
        })
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use core_foundation::{base::CFType, data::CFData};

    /// The description in an `AXCustomContent` attribute value, or `None` when
    /// the value is not an archive this can read.
    pub(crate) fn described_by(item: &CFType) -> Option<String> {
        let data = item.downcast::<CFData>()?;
        super::description_from_archive(data.bytes())
    }
}

#[cfg(target_os = "macos")]
pub(crate) use imp::described_by;

#[cfg(test)]
#[path = "custom_content_tests.rs"]
mod tests;
