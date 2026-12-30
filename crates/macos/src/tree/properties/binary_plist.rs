/// A read-only view of a binary property list (`bplist00`).
///
/// Every offset, length and reference is checked against the buffer and the
/// trailer's object count, so a malformed list yields `None` rather than a
/// read past its end. Only the object kinds a keyed archive's structure needs
/// are decoded; the rest read as [`PlistObject::Other`].
pub(crate) struct BinaryPlist<'a> {
    bytes: &'a [u8],
    offset_size: usize,
    ref_size: usize,
    count: usize,
    top: usize,
    table: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlistObject {
    Int(u64),
    Uid(u64),
    Text(String),
    Array(Vec<usize>),
    Dict(Vec<(usize, usize)>),
    Other,
}

const MAGIC: &[u8] = b"bplist00";
const TRAILER: usize = 32;

impl<'a> BinaryPlist<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Option<Self> {
        if bytes.len() < MAGIC.len() + TRAILER || !bytes.starts_with(MAGIC) {
            return None;
        }
        let trailer = &bytes[bytes.len() - TRAILER..];
        let offset_size = usize::from(trailer[6]);
        let ref_size = usize::from(trailer[7]);
        let count = to_usize(big_endian(&trailer[8..16])?)?;
        let top = to_usize(big_endian(&trailer[16..24])?)?;
        let table = to_usize(big_endian(&trailer[24..32])?)?;
        let table_end = count.checked_mul(offset_size)?.checked_add(table)?;
        let sizes_valid = (1..=8).contains(&offset_size) && (1..=8).contains(&ref_size);
        (sizes_valid && top < count && table_end <= bytes.len() - TRAILER).then_some(Self {
            bytes,
            offset_size,
            ref_size,
            count,
            top,
            table,
        })
    }

    pub(crate) fn top(&self) -> usize {
        self.top
    }

    pub(crate) fn object(&self, index: usize) -> Option<PlistObject> {
        if index >= self.count {
            return None;
        }
        let at = self.table + index * self.offset_size;
        let offset = to_usize(big_endian(self.bytes.get(at..at + self.offset_size)?)?)?;
        let marker = *self.bytes.get(offset)?;
        let info = usize::from(marker & 0x0f);
        match marker >> 4 {
            0x1 => self.int(offset + 1, info).map(PlistObject::Int),
            0x5 => {
                let (len, start) = self.length(offset, info)?;
                let raw = self.slice(start, len)?;
                raw.is_ascii()
                    .then(|| PlistObject::Text(raw.iter().copied().map(char::from).collect()))
            }
            0x6 => {
                let (len, start) = self.length(offset, info)?;
                let units = self
                    .slice(start, len.checked_mul(2)?)?
                    .chunks_exact(2)
                    .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
                    .collect::<Vec<_>>();
                String::from_utf16(&units).ok().map(PlistObject::Text)
            }
            0x8 => big_endian(self.slice(offset + 1, info + 1)?).map(PlistObject::Uid),
            0xA => {
                let (len, start) = self.length(offset, info)?;
                self.refs(start, len).map(PlistObject::Array)
            }
            0xD => {
                let (len, start) = self.length(offset, info)?;
                let keys = self.refs(start, len)?;
                let values = self.refs(start.checked_add(len.checked_mul(self.ref_size)?)?, len)?;
                Some(PlistObject::Dict(keys.into_iter().zip(values).collect()))
            }
            _ => Some(PlistObject::Other),
        }
    }

    fn int(&self, start: usize, info: usize) -> Option<u64> {
        let width = 1_usize.checked_shl(u32::try_from(info).ok()?)?;
        big_endian(self.slice(start, width)?)
    }

    fn length(&self, offset: usize, info: usize) -> Option<(usize, usize)> {
        if info != 0x0f {
            return Some((info, offset + 1));
        }
        let marker = *self.bytes.get(offset + 1)?;
        if marker >> 4 != 0x1 {
            return None;
        }
        let info = usize::from(marker & 0x0f);
        let len = to_usize(self.int(offset + 2, info)?)?;
        Some((len, offset + 2 + (1 << info)))
    }

    fn refs(&self, start: usize, len: usize) -> Option<Vec<usize>> {
        self.slice(start, len.checked_mul(self.ref_size)?)?
            .chunks_exact(self.ref_size)
            .map(|chunk| big_endian(chunk).and_then(to_usize))
            .collect()
    }

    fn slice(&self, start: usize, len: usize) -> Option<&'a [u8]> {
        self.bytes.get(start..start.checked_add(len)?)
    }
}

fn big_endian(bytes: &[u8]) -> Option<u64> {
    (bytes.len() <= 8).then(|| {
        bytes
            .iter()
            .fold(0_u64, |value, byte| (value << 8) | u64::from(*byte))
    })
}

fn to_usize(value: u64) -> Option<usize> {
    usize::try_from(value).ok()
}
