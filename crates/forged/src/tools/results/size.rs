//! How wide and high a PNG or a JPEG is, by what its file says: known before
//! anything draws it.

/// Its width and height; `None` for a file that doesn't say, or says 0.
pub(super) fn of(bytes: &[u8]) -> Option<(u32, u32)> {
    let size = if bytes.starts_with(b"\x89PNG") {
        png(bytes)
    } else {
        jpeg(bytes)
    };
    size.filter(|&(width, height)| width > 0 && height > 0)
}

/// `IHDR` is a PNG's first chunk: 8 bytes of signature, 4 of length, its
/// name, then the width and the height.
fn png(bytes: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    Some((number(16)?, number(20)?))
}

/// A JPEG is segments, each with its marker and its length. The one that
/// starts the frame has the size, before anything that's drawn.
fn jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let mut at = 2;
    loop {
        if *bytes.get(at)? != 0xFF {
            return None;
        }
        match *bytes.get(at + 1)? {
            // One may be filled up with these.
            0xFF => at += 1,
            // C4, C8 and CC are tables, not frames.
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Some((number(at + 7)?.into(), number(at + 5)?.into()));
            }
            // The picture's data begins, or it ends, without a frame.
            0xD8..=0xDA | 0x00 => return None,
            _ => at += 2 + usize::from(number(at + 2)?),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_png_says_its_size_in_its_first_chunk() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x05\0\0\0\x02\xd0".to_vec();
        assert_eq!(of(&png), Some((1280, 720)));
        assert_eq!(of(&png[..22]), None, "cut");
        png[12] = b'x';
        assert_eq!(of(&png), None, "another chunk first");
    }

    #[test]
    fn a_jpeg_says_its_size_where_its_frame_starts() {
        // An application segment, a filled marker, then the frame.
        let jpeg = b"\xff\xd8\xff\xe0\0\x04ab\xff\xff\xc2\0\x0b\x08\x02\xd0\x05\0";
        assert_eq!(of(jpeg), Some((1280, 720)));
        assert_eq!(of(&jpeg[..17]), None, "cut");
        for bad in [
            &b"\xff\xd8\xff\xda\0\x04ab"[..],
            b"\xff\xd8\xff\xe0\0\x04abrest",
            b"\xff\xd8\xff\xe0\xff\xffab",
            b"\xff\xd8\xff",
        ] {
            assert_eq!(of(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_picture_without_width_or_height_has_no_size() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\0\0\0\x02\xd0";
        assert_eq!(of(png), None);
    }
}
