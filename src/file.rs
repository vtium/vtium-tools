//! Reading a file or a pipe up to a limit.

use std::io::{self, Read};

/// All of `input`, or `None` when it holds more than `max` bytes. At most
/// one byte past the limit is read, so an input without an end still ends.
pub fn read(input: impl Read, max: usize) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    input.take(max as u64 + 1).read_to_end(&mut bytes)?;
    Ok((bytes.len() <= max).then_some(bytes))
}
