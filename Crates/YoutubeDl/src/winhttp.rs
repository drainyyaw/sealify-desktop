use crate::error::{Error, Result};
use windows::Win32::Networking::WinHttp::*;
use windows::core::PCWSTR;

const AGENT: &str = "Sealify";

type Handle = *mut core::ffi::c_void;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Connection(Handle, Handle);

impl Connection {
    pub fn open(host: &str) -> Result<Self> {
        // SAFETY: handles are null-checked and closed in Drop on every path;
        // strings are NUL-terminated and outlive the calls.
        unsafe {
            let agent = wide(AGENT);
            let session = WinHttpOpen(
                PCWSTR(agent.as_ptr()),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
            if session.is_null() {
                return Err(Error::Transport("WinHttpOpen".into()));
            }
            let host = wide(host);
            let connection = WinHttpConnect(session, PCWSTR(host.as_ptr()), 443, 0);
            if connection.is_null() {
                let _ = WinHttpCloseHandle(session);
                return Err(Error::Transport("WinHttpConnect".into()));
            }
            Ok(Self(session, connection))
        }
    }

    pub fn request(
        &self,
        verb: &str,
        path: &str,
        header: Option<&str>,
        body: &[u8],
    ) -> Result<(u32, Vec<u8>)> {
        // SAFETY: as in open(); the request handle is closed on all paths.
        unsafe {
            let verb = wide(verb);
            let path = wide(path);
            let request = WinHttpOpenRequest(
                self.1,
                PCWSTR(verb.as_ptr()),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            );
            if request.is_null() {
                return Err(Error::Transport("WinHttpOpenRequest".into()));
            }
            let result = self.perform(request, header, body);
            let _ = WinHttpCloseHandle(request);
            result
        }
    }

    fn perform(
        &self,
        request: Handle,
        header: Option<&str>,
        body: &[u8],
    ) -> Result<(u32, Vec<u8>)> {
        unsafe {
            if let Some(header) = header {
                let header = wide(header);
                WinHttpAddRequestHeaders(
                    request,
                    &header[..header.len() - 1],
                    WINHTTP_ADDREQ_FLAG_ADD,
                )
                .map_err(|_| Error::Transport("WinHttpAddRequestHeaders".into()))?;
            }
            let optional = if body.is_empty() {
                None
            } else {
                Some(body.as_ptr() as *const _)
            };
            WinHttpSendRequest(
                request,
                None,
                optional,
                body.len() as u32,
                body.len() as u32,
                0,
            )
            .map_err(|_| Error::Transport("WinHttpSendRequest".into()))?;
            WinHttpReceiveResponse(request, std::ptr::null_mut())
                .map_err(|_| Error::Transport("WinHttpReceiveResponse".into()))?;
            let mut status = 0u32;
            let mut size = size_of::<u32>() as u32;
            WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(&mut status as *mut u32 as *mut _),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(|_| Error::Transport("WinHttpQueryHeaders".into()))?;
            let mut bytes = Vec::new();
            let mut chunk = [0u8; 64 * 1024];
            loop {
                let mut read = 0u32;
                WinHttpReadData(
                    request,
                    chunk.as_mut_ptr() as *mut _,
                    chunk.len() as u32,
                    &mut read,
                )
                .map_err(|_| Error::Transport("WinHttpReadData".into()))?;
                if read == 0 {
                    break;
                }
                bytes.extend_from_slice(&chunk[..read as usize]);
            }
            Ok((status, bytes))
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.1);
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
