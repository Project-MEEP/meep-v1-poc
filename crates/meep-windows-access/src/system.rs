//! The safe side of `system_calls`: what goes in is checked here, and what comes back is owned bytes.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::BorrowedHandle;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;

use crate::account::{Account, account_in_token_user};
use crate::descriptor::Descriptor;
use crate::refusal::Refusal;
use crate::system_calls;

/// Enough for nearly every folder; a longer answer is asked for again.
const FIRST_WORDS: usize = 128;
/// A list has at most 64 KiB. Something that asks for more than this is not one.
const MOST_BYTES: usize = 128 * 1024;
/// The longest path Windows has, with its NUL.
const MOST_PATH_UNITS: usize = 32_768;
/// How often a buffer that was too small is made larger: the answer can grow in between.
const TRIES: usize = 4;

/// A path as Windows reads it: ends with a NUL and has no other.
pub(crate) struct WideName(Vec<u16>);

impl WideName {
    pub(crate) fn new(path: &Path) -> Result<Self, Refusal> {
        let mut units: Vec<u16> = path.as_os_str().encode_wide().collect();
        if units.contains(&0) {
            return Err(Refusal::NulInPath);
        }
        units.push(0);
        Ok(Self(units))
    }

    pub(crate) fn units(&self) -> &[u16] {
        &self.0
    }
}

/// A self-relative descriptor that was read to its last byte, in memory aligned as Windows wants it.
pub(crate) struct WellFormedDescriptor(Vec<u64>);

impl WellFormedDescriptor {
    pub(crate) fn new(bytes: &[u8]) -> Result<Self, Refusal> {
        Descriptor::parse(bytes)?;
        let words = bytes.chunks(size_of::<u64>()).map(|chunk| {
            let mut word = [0; size_of::<u64>()];
            word.iter_mut()
                .zip(chunk)
                .for_each(|(to, from)| *to = *from);
            u64::from_ne_bytes(word)
        });
        Ok(Self(words.collect()))
    }

    pub(crate) fn words(&self) -> &[u64] {
        &self.0
    }
}

pub(crate) fn make_folder(path: &Path, descriptor: &[u8]) -> Result<(), Refusal> {
    let name = WideName::new(path)?;
    let descriptor = WellFormedDescriptor::new(descriptor)?;
    system_calls::make_folder(&name, &descriptor).map_err(|error| Refusal::NotMade(error.kind()))
}

/// The owner and access list of an open file or folder: the bytes of a self-relative descriptor.
pub(crate) fn owner_and_list(handle: BorrowedHandle<'_>) -> Result<Vec<u8>, Refusal> {
    let answer =
        read_whole(|buffer, needed| system_calls::read_owner_and_list(handle, buffer, needed))?;
    Ok(answer.bytes())
}

/// The account ID of the user this process runs as.
pub(crate) fn this_user() -> Result<Vec<u8>, Refusal> {
    let answer = read_whole(system_calls::read_process_user)?;
    account_in_token_user(&answer.bytes(), answer.address())
        .map(|account: Account<'_>| account.bytes().to_vec())
        .ok_or(Refusal::Malformed)
}

/// The full path of an open file or folder, links resolved.
pub(crate) fn final_path(handle: BorrowedHandle<'_>) -> Result<PathBuf, Refusal> {
    let mut buffer = vec![0u16; MOST_PATH_UNITS];
    let length = system_calls::read_final_path(handle, &mut buffer).map_err(unreadable)?;
    // As long as the buffer or longer means that it did not fit.
    let path = buffer
        .get(..length)
        .filter(|path| path.len() < MOST_PATH_UNITS)
        .ok_or(Refusal::Malformed)?;
    Ok(PathBuf::from(OsString::from_wide(path)))
}

pub(crate) fn unreadable(error: io::Error) -> Refusal {
    Refusal::Unreadable(error.kind())
}

/// What a call wrote, still where it wrote it.
struct Answer {
    words: Vec<u64>,
    length: usize,
}

impl Answer {
    fn bytes(&self) -> Vec<u8> {
        let bytes = self.words.iter().flat_map(|word| word.to_ne_bytes());
        bytes.take(self.length).collect()
    }

    fn address(&self) -> usize {
        self.words.as_ptr().addr()
    }
}

/// Call `read` with a buffer, and again with a larger one while Windows says that it is too small.
fn read_whole(read: impl Fn(&mut [u64], &mut u32) -> io::Result<()>) -> Result<Answer, Refusal> {
    let mut words = vec![0u64; FIRST_WORDS];
    for _ in 0..TRIES {
        let mut needed = 0;
        let result = read(&mut words, &mut needed);
        let length = usize::try_from(needed).map_err(|_| Refusal::Malformed)?;
        match result {
            Ok(()) if length <= size_of_val(words.as_slice()) => {
                return Ok(Answer { words, length });
            }
            Err(error) if !is_too_small(&error) => return Err(unreadable(error)),
            _ if length > MOST_BYTES => return Err(Refusal::Malformed),
            _ => words = vec![0; length.div_ceil(size_of::<u64>())],
        }
    }
    Err(Refusal::Malformed)
}

fn is_too_small(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_INSUFFICIENT_BUFFER.cast_signed())
}
