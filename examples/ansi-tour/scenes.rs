//! Two original scenes. Each half of a character cell holds one pixel.
//! The colors are ANSI indices, with 8 added for a bright color.

use std::fs::File;
use std::io::{self, BufWriter, Seek, Write};
use std::path::Path;

pub fn draw(path: &Path, width: u16, pixel: fn(i32, i32) -> u8) -> io::Result<()> {
    let mut out = BufWriter::new(File::create_new(path)?);
    let mut previous = None;
    for row in 0..24 {
        // The last block wraps to the next row in DOS. A newline here
        // would leave a blank line between every two rows.
        for x in 0..i32::from(width) {
            let top = pixel(x, row * 2);
            let bottom = pixel(x, row * 2 + 1);
            if previous != Some((top, bottom)) {
                let bright = if top >= 8 { ";1" } else { "" };
                let ice = if bottom >= 8 { ";5" } else { "" };
                write!(out, "\x1b[0{bright}{ice};3{};4{}m", top % 8, bottom % 8)?;
                previous = Some((top, bottom));
            }
            out.write_all(&[0xdf])?; // CP437 upper half block
        }
    }
    // The SAUCE trailer selects 8×16 VGA with bright backgrounds.
    let mut record = [0; 128];
    record[..7].copy_from_slice(b"SAUCE00");
    record[7..90].fill(b' ');
    out.write_all(b"\x1b[0m")?;
    let size = u32::try_from(out.stream_position()?).expect("the demo fits a SAUCE file size");
    record[90..94].copy_from_slice(&size.to_le_bytes());
    record[94..96].copy_from_slice(&[1, 1]);
    record[96..98].copy_from_slice(&width.to_le_bytes());
    record[98..100].copy_from_slice(&24_u16.to_le_bytes());
    record[105] = 3;
    record[106..113].copy_from_slice(b"IBM VGA");
    out.write_all(b"\x1a")?;
    out.write_all(&record)?;
    out.flush()
}

// A striped tower, its beam, and a moon reflected in the bay.
pub fn beacon(x: i32, y: i32) -> u8 {
    let tower = (x - 16).abs();
    let moon = (x - 57).abs();
    let wave = (x * 7 + y * y * 11 + x * y) % 37;
    let cliff = 32 + (x / 3) % 2 + (x - 20).max(0) / 2;
    if y >= cliff && x < 44 {
        return match y - cliff {
            0 => 14,
            1..=2 => 6,
            3..=5 if x % 7 > 2 => 4,
            _ => 0,
        };
    }
    if (9..=12).contains(&y) && tower <= y - 9 {
        return 9;
    }
    if (13..=15).contains(&y) && tower <= 2 {
        return if tower == 2 { 0 } else { 11 };
    }
    if y == 16 && tower <= 5 {
        return 0;
    }
    if (17..36).contains(&y) && tower <= 2 + (y - 15) / 6 {
        return if tower == 0 && (25..27).contains(&y) {
            0
        } else if y / 4 % 2 == 0 {
            9
        } else if x < 16 {
            7
        } else {
            15
        };
    }
    if moon * moon + (y - 16).pow(2) <= 81 {
        return 11;
    }
    if y < 31 {
        let ridge = (x - 34).abs().min((x - 75).abs()).min(x);
        if y >= 25 + ridge / 2 {
            return if y >= 27 + ridge / 2 { 4 } else { 12 };
        }
        if x > 18 && (y - 14).abs() * 5 <= x - 18 {
            return 6;
        }
        return match y {
            0..=16 if wave == 3 && x % 3 == 0 => 15,
            0..=10 => 0,
            11..=21 => 4,
            22..=26 => 12,
            _ => 13,
        };
    }
    if moon < 3 + (y * 7) % 11 && wave < 27 {
        return if y % 3 == 0 { 15 } else { 11 };
    }
    if wave < 3 {
        14
    } else if y < 38 {
        6
    } else {
        4
    }
}

// A wide city at dusk. The water mirrors the towers in broken bands.
pub fn skyline(x: i32, y: i32) -> u8 {
    if y < 36 {
        return city(x, y);
    }
    let ripple = (y * y + x / 3) % 5;
    if ripple == 0 {
        12
    } else {
        city((x + ripple).min(143), 35 - (y - 36) * 2)
    }
}

fn city(x: i32, y: i32) -> u8 {
    let roof = [16, 25, 12, 8, 19, 24, 23, 29, 25, 16, 21, 11, 18, 8, 25, 20][x as usize / 9];
    let left = x % 9;
    if y >= roof && left < 8 {
        if left % 2 == 1 && left < 7 && y > roof && y % 3 != 0 && (x * y + y) % 7 > 1 {
            return match roof % 3 {
                0 => 14,
                1 => 11,
                _ => 13,
            };
        }
        return if left == 0 { 4 } else { 0 };
    }
    if roof < 18 && left == 4 && y < roof && y >= roof - 5 {
        return if y == roof - 5 { 9 } else { 0 };
    }
    if y > 24 + (x / 4) % 6 {
        return 5;
    }
    if (x - 63).pow(2) + (y - 17).pow(2) <= 196 && (y < 13 || y % 4 != 0) {
        return if y < 17 { 11 } else { 9 };
    }
    match y {
        0..=6 if (x * 31 + y * 71) % 79 == 1 => 15,
        0..=6 => 4,
        7..=11 => 5,
        12..=24 => 13,
        25 => 9,
        _ => 11,
    }
}
