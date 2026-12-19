//! Verify the actual server on the connected pipe before trusting the Vox
//! handshake. DPAPI is scoped to the current Windows user, with no UI.

use crate::DotExcerptBridgeClient;
use crate::RelayState;
use crate::managed::Endpoint;
use eyre::Result;
use eyre::eyre;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::path::PathBuf;
use std::ptr;
use std::slice;
use tokio::io::split;
use vox::transport::local;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Foundation::HLOCAL;
use windows::Win32::Foundation::LocalFree;
use windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB;
use windows::Win32::Security::Cryptography::CRYPTPROTECT_UI_FORBIDDEN;
use windows::Win32::Security::Cryptography::CryptProtectData;
use windows::Win32::Security::Cryptography::CryptUnprotectData;
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::Threading::OpenProcess;
use windows::Win32::System::Threading::PROCESS_NAME_WIN32;
use windows::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
use windows::Win32::System::Threading::QueryFullProcessImageNameW;
use windows::core::Owned;
use windows::core::PWSTR;

fn image_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: Query-only handle wrapped immediately in `Owned<HANDLE>` for RAII cleanup.
    let process = match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(raw) => {
            // SAFETY: `OpenProcess` succeeded and transferred ownership of `raw`.
            unsafe { Owned::new(raw) }
        }
        Err(error) => {
            tracing::warn!(pid, %error, "OpenProcess failed while inspecting Dot relay");
            return None;
        }
    };
    let mut buf = vec![0_u16; 32_768];
    let Ok(mut size) = u32::try_from(buf.len()) else {
        return None;
    };
    // SAFETY: `*process` is a valid query handle and `buf` has `size` writable UTF-16 elements.
    if let Err(error) = unsafe {
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &raw mut size,
        )
    } {
        tracing::warn!(pid, %error, "QueryFullProcessImageNameW failed for Dot relay");
        return None;
    }
    let len = usize::try_from(size).ok()?;
    let raw_path = PathBuf::from(OsString::from_wide(&buf[..len]));
    Some(raw_path.canonicalize().unwrap_or(raw_path))
}

fn executable_matches(actual: &Path, expected: &Path) -> bool {
    if let Ok(canonical_expected) = expected.canonicalize()
        && actual == canonical_expected
    {
        return true;
    }
    match (actual.file_name(), expected.file_name()) {
        (Some(actual_name), Some(expected_name)) => actual_name.eq_ignore_ascii_case(expected_name),
        _ => false,
    }
}

pub(crate) async fn verified_client(
    endpoint: &Endpoint,
    expected: &Path,
) -> Result<DotExcerptBridgeClient, RelayState> {
    let addr = endpoint.address().map_err(|error| {
        tracing::warn!(%error, "invalid Dot relay endpoint address");
        RelayState::Incompatible
    })?;
    let pipe = local::connect(addr.trim_start_matches("local://"))
        .await
        .map_err(|error| {
            tracing::warn!(%error, "could not connect to local Dot relay pipe");
            RelayState::Unreachable
        })?;
    let mut pid = 0;
    // SAFETY: The live pipe owns its handle and `pid` is a writable out parameter.
    unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &raw mut pid) }.map_err(
        |error| {
            tracing::warn!(%error, "GetNamedPipeServerProcessId failed on Dot relay pipe");
            RelayState::PairingRejected
        },
    )?;
    if pid != endpoint.pid {
        tracing::warn!(
            expected_pid = endpoint.pid,
            actual_pid = pid,
            "Dot relay named pipe server PID mismatch"
        );
        return Err(RelayState::Incompatible);
    }
    let Some(actual_image) = image_path(pid) else {
        return Err(RelayState::Incompatible);
    };
    if !executable_matches(&actual_image, expected) {
        tracing::warn!(
            pid,
            actual = %actual_image.display(),
            expected = %expected.display(),
            "Dot relay executable mismatch"
        );
        return Err(RelayState::Incompatible);
    }
    // Keep this exact pipe for all RPCs. Reopening by name would race a restart.
    let (rx, tx) = split(pipe);
    vox::initiator_on(vox_stream::StreamLink::new(rx, tx))
        .establish::<DotExcerptBridgeClient>()
        .await
        .map_err(|error| {
            tracing::warn!(%error, "could not establish Vox lane on Dot relay pipe");
            RelayState::Incompatible
        })
}

/// Protect an ephemeral pairing secret for the current interactive user via DPAPI.
///
/// # Errors
/// Returns an error if Windows DPAPI protection fails.
pub fn protect(bytes: &[u8]) -> Result<Vec<u8>> {
    dpapi(bytes, true).ok_or_else(|| eyre!("Windows could not protect local pairing"))
}

pub(crate) fn unprotect(bytes: &[u8]) -> Option<String> {
    if bytes.len() > 4096 {
        return None;
    }
    let text = String::from_utf8(dpapi(bytes, false)?).ok()?;
    (text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())).then_some(text)
}

fn dpapi(bytes: &[u8], protect: bool) -> Option<Vec<u8>> {
    let cb_data = u32::try_from(bytes.len()).ok()?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: cb_data,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let status = if protect {
        // SAFETY: The input is read-only and live, and the output blob is writable.
        unsafe {
            CryptProtectData(
                &raw const input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut output,
            )
        }
    } else {
        // SAFETY: Same buffer contract as CryptProtectData. No UI or machine-wide key.
        unsafe {
            CryptUnprotectData(
                &raw const input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &raw mut output,
            )
        }
    };
    if let Err(error) = status {
        tracing::warn!(protect, %error, "Windows DPAPI call failed");
        return None;
    }
    if output.pbData.is_null() {
        return None;
    }
    let out_len = usize::try_from(output.cbData).ok()?;
    // SAFETY: A successful DPAPI call returns a LocalAlloc buffer of `out_len` bytes.
    let raw = unsafe { slice::from_raw_parts_mut(output.pbData, out_len) };
    let result = raw.to_vec();
    for byte in raw {
        // SAFETY: `byte` points into the live writable DPAPI buffer before `LocalFree`.
        unsafe { ptr::write_volatile(byte, 0) };
    }
    // SAFETY: This is the single release of the DPAPI allocation.
    let _freed = unsafe { LocalFree(Some(HLOCAL(output.pbData.cast()))) };
    Some(result)
}
