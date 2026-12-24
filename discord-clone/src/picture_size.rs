//! A picture's size in pixels, read from the head of its file. A sent picture
//! carries it, so that a conversation can lay it out before it has loaded.

/// The width and height at which a PNG, GIF, JPEG or WebP file is shown.
/// `None` for any other file, and for one whose head is cut short.
pub(crate) fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let (width, height) = if bytes.starts_with(b"\x89PNG") {
        (number(bytes, 16, 4, false)?, number(bytes, 20, 4, false)?)
    } else if bytes.starts_with(b"GIF8") {
        (number(bytes, 6, 2, true)?, number(bytes, 8, 2, true)?)
    } else if bytes.starts_with(b"\xFF\xD8") {
        jpeg_size(bytes)?
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12)? == b"WEBP" {
        webp_size(bytes)?
    } else {
        return None;
    };
    (width > 0 && height > 0).then_some((width, height))
}

/// The number in the `len` bytes from `at` on, lowest byte first if `little`.
fn number(bytes: &[u8], at: usize, len: usize, little: bool) -> Option<u32> {
    let digits = bytes.get(at..at.checked_add(len)?)?;
    let add = |sum: u32, byte: &u8| sum << 8 | u32::from(*byte);
    Some(if little { digits.iter().rev().fold(0, add) } else { digits.iter().fold(0, add) })
}

fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.get(12..16)? {
        b"VP8 " => Some((number(bytes, 26, 2, true)? & 0x3FFF, number(bytes, 28, 2, true)? & 0x3FFF)),
        // Two numbers of 14 bits, each one less than the side.
        b"VP8L" => {
            let sides = number(bytes, 21, 4, true)?;
            Some(((sides & 0x3FFF) + 1, (sides >> 14 & 0x3FFF) + 1))
        }
        b"VP8X" => Some((number(bytes, 24, 3, true)? + 1, number(bytes, 27, 3, true)? + 1)),
        _ => None,
    }
}

/// A JPEG is a run of parts, each a marker and a length. The frame part holds
/// the size, and a camera's note before it says how the picture is turned.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    let mut turned = false;
    loop {
        let marker = number(bytes, at, 2, false)?;
        let end = at + 2 + number(bytes, at + 2, 2, false)? as usize;
        match marker {
            0xFFE1 => turned |= turned_a_quarter(bytes.get(at + 4..end)?),
            // These three share the frame markers' range but hold tables.
            0xFFC4 | 0xFFC8 | 0xFFCC => {}
            0xFFC0..=0xFFCF => {
                let (height, width) = (number(bytes, at + 5, 2, false)?, number(bytes, at + 7, 2, false)?);
                return Some(if turned { (height, width) } else { (width, height) });
            }
            0xFFE0..=0xFFFE | 0xFFDB | 0xFFDD => {}
            _ => return None,
        }
        at = end;
    }
}

/// Whether a camera's note (Exif) has the picture shown turned a quarter, as a
/// phone's upright photo is.
fn turned_a_quarter(note: &[u8]) -> bool {
    const ORIENTATION: u32 = 0x0112;
    let orientation = || {
        let tiff = note.strip_prefix(b"Exif\0\0")?;
        let read = |at, len| number(tiff, at, len, tiff.starts_with(b"II"));
        let table = read(4, 4)? as usize;
        let mut entries = (0..read(table, 2)? as usize).map(|i| table + 2 + i * 12);
        read(entries.find(|at| read(*at, 2) == Some(ORIENTATION))? + 8, 2)
    };
    matches!(orientation(), Some(5..=8))
}

#[cfg(test)]
mod tests {
    use super::picture_size;

    fn jpeg(parts: &[&[u8]]) -> Vec<u8> {
        [&[&b"\xFF\xD8"[..]], parts].concat().concat()
    }

    /// A 640 x 480 frame.
    const FRAME: &[u8] = b"\xFF\xC0\x00\x0B\x08\x01\xE0\x02\x80\x01\x01\x11\x00";
    const TABLE: &[u8] = b"\xFF\xC4\x00\x04\x00\x00";

    #[test]
    fn each_kind_of_picture_says_its_size() {
        assert_eq!(picture_size(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\x40\0\0\0\x50"), Some((320, 80)));
        assert_eq!(picture_size(b"GIF89a\x40\x01\x50\x00"), Some((320, 80)));
        assert_eq!(picture_size(&jpeg(&[TABLE, FRAME])), Some((640, 480)));
        assert_eq!(picture_size(b"RIFF\0\0\0\0WEBPVP8 \0\0\0\0\0\0\0\x9D\x01\x2A\x40\x01\x50\x00"), Some((320, 80)));
        assert_eq!(picture_size(b"RIFF\0\0\0\0WEBPVP8L\0\0\0\0\x2F\x3F\xC1\x13\x00"), Some((320, 80)));
        assert_eq!(picture_size(b"RIFF\0\0\0\0WEBPVP8X\0\0\0\0\0\0\0\0\x3F\x01\0\x4F\0\0"), Some((320, 80)));
    }

    #[test]
    fn a_photo_held_upright_is_taller_than_wide() {
        let note = |bytes: &[u8]| [&b"\xFF\xE1"[..], &[0, bytes.len() as u8 + 2], bytes].concat();
        let intel = note(b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0");
        let motorola = note(b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x08\0\0");
        let upside_down = note(b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x03\0\0\0");
        assert_eq!(picture_size(&jpeg(&[&intel, FRAME])), Some((480, 640)));
        assert_eq!(picture_size(&jpeg(&[&motorola, FRAME])), Some((480, 640)));
        assert_eq!(picture_size(&jpeg(&[&upside_down, FRAME])), Some((640, 480)));
    }

    #[test]
    fn a_file_that_does_not_say_has_no_size() {
        assert_eq!(picture_size(b"hello"), None);
        assert_eq!(picture_size(b""), None);
        assert_eq!(picture_size(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0"), None);
        assert_eq!(picture_size(&jpeg(&[TABLE])), None);
        assert_eq!(picture_size(b"\xFF\xD8\xFF\xE0\0\0"), None);
        assert_eq!(picture_size(b"GIF89a\0\0\0\0"), None);
    }
}
