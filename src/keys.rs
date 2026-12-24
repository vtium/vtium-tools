//! The keys a terminal sends.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Ctrl(char),
    Enter,
    Backspace,
    Esc,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    /// A key the reader has no use for.
    Other,
}

/// Takes the next key off the front of `bytes`. `None` means that the bytes
/// so far may be the start of a longer key. With `last` set nothing more is
/// coming, so a lone ESC is the Esc key.
pub fn take(bytes: &mut Vec<u8>, last: bool) -> Option<Key> {
    let (key, used) = read(bytes, last)?;
    bytes.drain(..used);
    Some(key)
}

fn read(bytes: &[u8], last: bool) -> Option<(Key, usize)> {
    match *bytes.first()? {
        0x1b => match bytes.get(1) {
            None => last.then_some((Key::Esc, 1)),
            Some(b'[' | b'O') => {
                // Parameters, then one byte from @ to ~ that ends the key.
                match bytes[2..].iter().position(|b| (0x40..=0x7e).contains(b)) {
                    Some(n) => Some((sequence(&bytes[2..2 + n], bytes[2 + n]), n + 3)),
                    None => last.then_some((Key::Other, bytes.len())),
                }
            }
            Some(_) => Some((Key::Esc, 1)),
        },
        b'\r' | b'\n' => Some((Key::Enter, 1)),
        0x7f | 0x08 => Some((Key::Backspace, 1)),
        b @ 0x01..=0x1a => Some((Key::Ctrl(char::from(b'a' + b - 1)), 1)),
        0..=0x1f => Some((Key::Other, 1)),
        first => {
            let len = match first {
                0xf0.. => 4,
                0xe0.. => 3,
                0xc0.. => 2,
                _ => 1,
            };
            if bytes.len() < len && !last {
                return None;
            }
            let end = len.min(bytes.len());
            let key = std::str::from_utf8(&bytes[..end])
                .ok()
                .and_then(|s| s.chars().next());
            Some(key.map_or((Key::Other, 1), |c| (Key::Char(c), end)))
        }
    }
}

fn sequence(params: &[u8], end: u8) -> Key {
    match (params, end) {
        (_, b'A') => Key::Up,
        (_, b'B') => Key::Down,
        (_, b'H') | (b"1" | b"7", b'~') => Key::Home,
        (_, b'F') | (b"4" | b"8", b'~') => Key::End,
        (b"5", b'~') => Key::PageUp,
        (b"6", b'~') => Key::PageDown,
        _ => Key::Other,
    }
}
