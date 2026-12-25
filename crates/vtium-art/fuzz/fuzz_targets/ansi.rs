#![no_main]

use libfuzzer_sys::fuzz_target;
use vtium_art::{Picture, WIDTH_MAX};

fuzz_target!(|bytes: &[u8]| {
    let width = usize::from(bytes.first().copied().unwrap_or(0)) + 1;
    if let Some(picture) = Picture::parse(bytes, width, width % 2 == 1) {
        assert!((1..=WIDTH_MAX).contains(&picture.width()));
        assert!(picture.height() <= 10_000);
        for y in [0, picture.height().saturating_sub(1)] {
            let mut row = Vec::new();
            picture.row(&mut row, y, 0, width).unwrap();
            let text = std::str::from_utf8(&row).unwrap();
            for part in text.split('\x1b').skip(1) {
                let (style, _) = part.split_once('m').unwrap();
                let params = style.strip_prefix('[').unwrap();
                assert!(params.bytes().all(|b| b.is_ascii_digit() || b == b';'));
            }
            assert!(!text.chars().any(|ch| ch.is_control() && ch != '\x1b'));
        }
    }
});
