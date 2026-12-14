//! Reading an Xbox program's (XBE's) title from the start of the file.
//!
//! An XBE begins with an image header: the magic `XBEH`, then at 0x104 the
//! base address the image loads at, and at 0x118 the address of its
//! certificate. Addresses are as loaded, so the certificate's place in the
//! file is its address minus the base. The certificate holds the title ID
//! (at +0x08) and the title name (at +0x0C, 40 UTF-16LE characters,
//! zero-padded). Both sit in the headers, within the first few KB.

/// How much of an XBE to read to find its title.
pub const HEAD_BYTES: usize = 16 * 1024;

const BASE_AT: usize = 0x104;
const CERT_AT: usize = 0x118;
const TITLE_ID_AT: usize = 0x08;
const NAME_AT: usize = 0x0C;
const NAME_CHARS: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XbeInfo {
    /// The title name, trimmed; may be empty for some homebrew.
    pub title: String,
    pub title_id: u32,
}

impl XbeInfo {
    /// The title ID as usually written: the publisher's two letters and
    /// the game number, e.g. `MS-004` for 0x4D530004.
    pub fn title_id_text(&self) -> String {
        let [a, b, ..] = self.title_id.to_be_bytes();
        let n = self.title_id & 0xFFFF;
        if a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric() {
            format!("{}{}-{n:03}", a as char, b as char)
        } else {
            format!("{:08X}", self.title_id)
        }
    }
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let b = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The title of the XBE whose first bytes are `data`, or `None` if it
/// isn't an XBE or its certificate lies beyond `data`.
pub fn parse(data: &[u8]) -> Option<XbeInfo> {
    if data.get(..4)? != b"XBEH" {
        return None;
    }
    let base = u32_at(data, BASE_AT)?;
    let cert = u32_at(data, CERT_AT)?.checked_sub(base)? as usize;
    let title_id = u32_at(data, cert.checked_add(TITLE_ID_AT)?)?;
    let name_at = cert.checked_add(NAME_AT)?;
    let raw = data.get(name_at..name_at + NAME_CHARS * 2)?;
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&u| u != 0)
        .collect();
    let title = String::from_utf16_lossy(&units)
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    Some(XbeInfo { title, title_id })
}

/// Builds the start of an XBE with the given title, for tests here and
/// in the app.
#[doc(hidden)]
pub fn sample(title: &str, title_id: u32) -> Vec<u8> {
    let base: u32 = 0x10000;
    let cert: u32 = 0x178;
    let mut data = vec![0u8; 0x1000];
    data[..4].copy_from_slice(b"XBEH");
    data[BASE_AT..BASE_AT + 4].copy_from_slice(&base.to_le_bytes());
    data[CERT_AT..CERT_AT + 4].copy_from_slice(&(base + cert).to_le_bytes());
    let c = cert as usize;
    data[c..c + 4].copy_from_slice(&0x1D0u32.to_le_bytes());
    data[c + TITLE_ID_AT..c + TITLE_ID_AT + 4].copy_from_slice(&title_id.to_le_bytes());
    for (i, u) in title.encode_utf16().take(NAME_CHARS).enumerate() {
        let at = c + NAME_AT + i * 2;
        data[at..at + 2].copy_from_slice(&u.to_le_bytes());
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_title_and_id() {
        let info = parse(&sample("Halo 2", 0x4D53_0064)).unwrap();
        assert_eq!(info.title, "Halo 2");
        assert_eq!(info.title_id_text(), "MS-100");
    }

    #[test]
    fn full_length_title_has_no_terminator() {
        let long = "A".repeat(40);
        assert_eq!(parse(&sample(&long, 1)).unwrap().title, long);
        // Longer names are cut at 40 when written, as on a real XBE.
        assert_eq!(parse(&sample(&"B".repeat(50), 1)).unwrap().title.len(), 40);
    }

    #[test]
    fn non_ascii_title() {
        assert_eq!(parse(&sample("ファミコン", 2)).unwrap().title, "ファミコン");
    }

    #[test]
    fn odd_title_ids_print_as_hex() {
        let info = parse(&sample("x", 0x0000_0001)).unwrap();
        assert_eq!(info.title_id_text(), "00000001");
    }

    #[test]
    fn rejects_other_files_and_short_reads() {
        assert!(parse(b"PK\x03\x04 not an xbe").is_none());
        assert!(parse(b"XBEH").is_none());
        let data = sample("Halo", 1);
        assert!(parse(&data[..0x180]).is_none()); // certificate cut off
    }

    #[test]
    fn certificate_below_base_is_rejected() {
        let mut data = sample("x", 1);
        data[CERT_AT..CERT_AT + 4].copy_from_slice(&0x100u32.to_le_bytes());
        assert!(parse(&data).is_none());
    }
}
