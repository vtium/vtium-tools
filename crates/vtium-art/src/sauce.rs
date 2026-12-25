//! Character records in SAUCE 00.5, <https://www.acid.org/info/sauce/sauce.htm>
//! Only a well formed trailer can select the layout of the picture.

use crate::WIDTH_MAX;

/// The useful parts of a character record. Font names remain data.
pub struct Sauce {
    /// Columns to use after applying the default for an invalid width.
    pub width: usize,
    /// Height reported by the artist. It never controls allocation.
    pub height: usize,
    /// Non-blink mode, letter spacing and aspect ratio.
    pub flags: u8,
    /// A display name from the file. Use [Self::font_set] for a console request.
    pub font: String,
}

impl Sauce {
    /// Pick from a fixed list even if the file supplies a control string.
    pub fn font_set(&self) -> Option<&'static str> {
        match self.font.as_str() {
            "IBM VGA" | "" if (self.flags >> 1) & 3 == 2 => Some("ansi-ibm-vga-9x16"),
            "IBM VGA" | "" => Some("ansi-ibm-vga-8x16"),
            "IBM EGA" => Some("ansi-ibm-ega-8x14"),
            "IBM VGA50" | "IBM EGA43" => Some("ansi-ibm-ega-8x8"),
            _ => None,
        }
    }
}

pub(super) fn split(bytes: &[u8]) -> (&[u8], Result<Option<Sauce>, &'static str>) {
    let mut end = bytes.len();
    let record = (|| {
        let Some(start) = end.checked_sub(128) else {
            return Ok(None);
        };
        let r = &bytes[start..];
        if !r.starts_with(b"SAUCE00") {
            return Ok(None);
        }
        end = start;
        let comments = usize::from(r[104]);
        if comments > 0 {
            let offset = start.checked_sub(5 + 64 * comments).ok_or("COMNT")?;
            if !bytes[offset..start].starts_with(b"COMNT") {
                return Err("COMNT");
            }
            end = offset;
        }
        if r[94] != 1 || r[95] > 1 {
            return Err("DataType/FileType");
        }
        let flags = r[105];
        if flags & 0xe0 != 0 || flags & 6 == 6 || flags & 24 == 24 {
            return Err("TFlags");
        }
        let width = usize::from(u16::from_le_bytes([r[96], r[97]]));
        let font = r[106..]
            .iter()
            .copied()
            .take_while(|&b| b != 0)
            .map(super::character)
            .collect::<String>();
        Ok(Some(Sauce {
            width: if (1..=WIDTH_MAX).contains(&width) {
                width
            } else {
                80
            },
            height: usize::from(u16::from_le_bytes([r[98], r[99]])),
            flags,
            font: font.trim_end().into(),
        }))
    })();
    let art = &bytes[..end];
    (
        &art[..art.iter().position(|&b| b == 26).unwrap_or(end)],
        record,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_four_installed_sets_can_come_from_metadata() {
        for (font, flags, want) in [
            ("IBM VGA", 0, Some("ansi-ibm-vga-8x16")),
            ("IBM VGA", 2, Some("ansi-ibm-vga-8x16")),
            ("IBM VGA", 5, Some("ansi-ibm-vga-9x16")),
            ("IBM EGA", 0, Some("ansi-ibm-ega-8x14")),
            ("IBM EGA43", 0, Some("ansi-ibm-ega-8x8")),
            ("IBM VGA50", 0, Some("ansi-ibm-ega-8x8")),
            ("../../file", 0, None),
        ] {
            let mut record = [0; 128];
            record[..7].copy_from_slice(b"SAUCE00");
            record[94..100].copy_from_slice(&[1, 1, 255, 255, 255, 255]);
            record[105] = flags;
            record[106..106 + font.len()].copy_from_slice(font.as_bytes());
            let (art, metadata) = super::split(&record);
            assert!(art.is_empty());
            let sauce = metadata.unwrap().unwrap();
            assert_eq!(sauce.width, 80);
            assert_eq!(sauce.font_set(), want);
        }
    }
}
