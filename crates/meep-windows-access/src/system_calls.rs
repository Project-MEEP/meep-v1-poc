//! The only unsafe code in Meep (VZ-03): four calls into Windows through Microsoft's bindings, each alone in its
//! block. No pointer leaves this file, and none that Windows writes is followed. Everything a call needs to be
//! sound is held by the argument types, so no caller can get it wrong.

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, BorrowedHandle};
use std::ptr;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetKernelObjectSecurity, GetTokenInformation,
    OWNER_SECURITY_INFORMATION, SECURITY_ATTRIBUTES, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW, VOLUME_NAME_DOS,
};

use crate::system::{WellFormedDescriptor, WideName};

/// What `GetCurrentProcessToken` returns. It is an inline function of processthreadsapi.h, so the bindings do not
/// have it. It may be asked questions, never needs closing, and is the process's own even if a thread acts for
/// another user.
const THIS_PROCESS_TOKEN: isize = -4;

/// Make the folder `name` with this owner and list, in one step.
pub(crate) fn make_folder(name: &WideName, descriptor: &WellFormedDescriptor) -> io::Result<()> {
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        // Windows only reads it; the field is `*mut` for all uses alike.
        lpSecurityDescriptor: descriptor.words().as_ptr().cast_mut().cast::<c_void>(),
        bInheritHandle: 0,
    };
    // SAFETY: `name` ends with a NUL (`WideName`). `attributes` is complete, and its descriptor is self-relative
    // with every offset and length inside its bytes (`WellFormedDescriptor`), aligned to 8. All three are
    // borrowed until the call returns, and Windows keeps none of them.
    let made = unsafe { CreateDirectoryW(name.units().as_ptr(), &raw const attributes) };
    succeeded(made)
}

/// Copy the owner and access list of an open file or folder into `buffer`, and the bytes needed into `needed`.
pub(crate) fn read_owner_and_list(
    handle: BorrowedHandle<'_>,
    buffer: &mut [u64],
    needed: &mut u32,
) -> io::Result<()> {
    // SAFETY: the handle is open for as long as it is borrowed. Windows writes at most the given number of bytes
    // to `buffer`, which has at least that many, is borrowed for writing and is aligned to 8; any bytes are
    // valid `u64`s. `needed` is a valid place for one number.
    let read = unsafe {
        GetKernelObjectSecurity(
            handle.as_raw_handle(),
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            buffer.as_mut_ptr().cast::<c_void>(),
            size_in_bytes(buffer),
            needed,
        )
    };
    succeeded(read)
}

/// Copy this process's user (a TOKEN_USER) into `buffer`, and the bytes needed into `needed`.
pub(crate) fn read_process_user(buffer: &mut [u64], needed: &mut u32) -> io::Result<()> {
    let token: HANDLE = ptr::without_provenance_mut(THIS_PROCESS_TOKEN.cast_unsigned());
    // SAFETY: `token` is the documented constant for this process's own token and always valid. Windows writes at
    // most the given number of bytes to `buffer`, which has at least that many, is borrowed for writing and is
    // aligned to 8, as TOKEN_USER needs; any bytes are valid `u64`s. `needed` is a valid place for one number.
    let read = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast::<c_void>(),
            size_in_bytes(buffer),
            needed,
        )
    };
    succeeded(read)
}

/// Copy the full path of an open file or folder, links resolved, into `buffer`. Returns its length; when that is
/// not less than the buffer's, nothing was copied and it is the length needed.
pub(crate) fn read_final_path(handle: BorrowedHandle<'_>, buffer: &mut [u16]) -> io::Result<usize> {
    let units = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
    // SAFETY: the handle is open for as long as it is borrowed. Windows writes at most `units` characters to
    // `buffer`, which has at least that many and is borrowed for writing; any two bytes are a valid `u16`.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            handle.as_raw_handle(),
            buffer.as_mut_ptr(),
            units,
            FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
        )
    };
    match usize::try_from(length) {
        Ok(0) | Err(_) => Err(io::Error::last_os_error()),
        Ok(length) => Ok(length),
    }
}

/// Never more than `buffer` has.
fn size_in_bytes(buffer: &[u64]) -> u32 {
    u32::try_from(size_of_val(buffer)).unwrap_or(u32::MAX)
}

/// Windows answers 0 for a failure and keeps the reason until the thread's next call.
fn succeeded(answer: i32) -> io::Result<()> {
    if answer == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
