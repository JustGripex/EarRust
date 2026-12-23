//! The real transport: synchronous WinHTTP, which brings the TLS stack, the
//! certificate store and the proxy settings of Windows.

use std::ffi::c_void;
use std::io::{self, Read};
use std::ptr;
use std::sync::Arc;

use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_CONNECTION_ERROR, ERROR_WINHTTP_NAME_NOT_RESOLVED,
    ERROR_WINHTTP_SECURE_FAILURE, ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_DISABLE_AUTHENTICATION, WINHTTP_DISABLE_COOKIES,
    WINHTTP_FLAG_ESCAPE_DISABLE, WINHTTP_FLAG_ESCAPE_DISABLE_QUERY, WINHTTP_FLAG_SECURE,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_RAW_HEADERS_CRLF, WINHTTP_QUERY_STATUS_CODE,
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::transport::{Headers, Request, Response, Transport};
use crate::{Error, Result};

/// The same for everybody: no version and nothing about the computer.
const USER_AGENT: PCWSTR = w!("earrust-update");
/// In milliseconds, for each single step. Nothing waits for ever.
const CONNECT_TIMEOUT: i32 = 15_000;
const TRANSFER_TIMEOUT: i32 = 30_000;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Proxy {
    /// Whatever Windows is configured to use.
    System,
    None,
}

pub(crate) struct WinHttp {
    /// The outcome of opening it; a failure is reported by every request.
    session: std::result::Result<Arc<Handle>, String>,
}

impl WinHttp {
    pub(crate) fn new(proxy: Proxy) -> Self {
        Self {
            session: open_session(proxy).map(Arc::new).map_err(describe),
        }
    }
}

impl Transport for WinHttp {
    fn get(&self, request: &Request) -> Result<Response> {
        let session = self.session.clone().map_err(Error::Network)?;
        send(session, request).map_err(|error| Error::Network(describe(error)))
    }
}

fn open_session(proxy: Proxy) -> windows::core::Result<Handle> {
    let access = match proxy {
        Proxy::System => WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        Proxy::None => WINHTTP_ACCESS_TYPE_NO_PROXY,
    };
    // SAFETY: all strings are static or null.
    let session =
        Handle::new(unsafe { WinHttpOpen(USER_AGENT, access, PCWSTR::null(), PCWSTR::null(), 0) })?;
    // SAFETY: the handle is live.
    unsafe {
        WinHttpSetTimeouts(
            session.0,
            CONNECT_TIMEOUT,
            CONNECT_TIMEOUT,
            TRANSFER_TIMEOUT,
            TRANSFER_TIMEOUT,
        )
    }?;
    session.set(
        WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT,
        TRANSFER_TIMEOUT.cast_unsigned(),
    )?;
    session.set(
        WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
    )?;
    Ok(session)
}

fn send(session: Arc<Handle>, request: &Request) -> windows::core::Result<Response> {
    let url = request.url();
    let host = HSTRING::from(url.host());
    // SAFETY: the session is live and the string outlives the call.
    let connection = Handle::new(unsafe { WinHttpConnect(session.0, &host, url.port(), 0) })?;

    // The target needs no escaping: it is known to be plain ASCII.
    let mut flags = WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY;
    if url.is_https() {
        flags |= WINHTTP_FLAG_SECURE;
    }
    let target = HSTRING::from(url.target());
    // SAFETY: the connection is live and the strings outlive the call; null
    // means HTTP/1.1, no referrer and no list of accepted types.
    let handle = Handle::new(unsafe {
        WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &target,
            PCWSTR::null(),
            PCWSTR::null(),
            ptr::null(),
            flags,
        )
    })?;
    handle.set(
        WINHTTP_OPTION_DISABLE_FEATURE,
        WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
    )?;

    let headers: String = request
        .headers()
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect();
    let headers: Vec<u16> = headers.encode_utf16().collect();
    let headers = (!headers.is_empty()).then_some(headers.as_slice());
    // SAFETY: the request is live, the headers outlive the call, and there is
    // no body.
    unsafe { WinHttpSendRequest(handle.0, headers, None, 0, 0, 0) }?;
    // SAFETY: the request is live and has been sent.
    unsafe { WinHttpReceiveResponse(handle.0, ptr::null_mut()) }?;

    Ok(Response {
        status: status(&handle)?,
        headers: parse_headers(&raw_headers(&handle)?),
        body: Box::new(Body {
            request: handle,
            _connection: connection,
            _session: session,
        }),
    })
}

fn status(request: &Handle) -> windows::core::Result<u16> {
    let mut status = 0u32;
    let mut length = size_of::<u32>() as u32;
    // SAFETY: the request has its response, and the number flag makes the
    // result a DWORD, for which there is room.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut length,
            ptr::null_mut(),
        )
    }?;
    // Too large for a status is not a status anybody expects.
    Ok(u16::try_from(status).unwrap_or(0))
}

fn raw_headers(request: &Handle) -> windows::core::Result<String> {
    let mut length = 0;
    let query = |buffer: Option<*mut c_void>, length: &mut u32| {
        // SAFETY: the request has its response; `buffer` has room for `length`
        // bytes or is absent, which asks for the length.
        unsafe {
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_RAW_HEADERS_CRLF,
                PCWSTR::null(),
                buffer,
                length,
                ptr::null_mut(),
            )
        }
    };
    match query(None, &mut length) {
        Err(error) if error.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult() => return Err(error),
        _ => {}
    }
    let mut buffer = vec![0u16; length.div_ceil(2) as usize];
    query(Some(buffer.as_mut_ptr().cast()), &mut length)?;
    // On success the length is without the terminating zero.
    buffer.truncate(length as usize / 2);
    Ok(String::from_utf16_lossy(&buffer))
}

fn parse_headers(raw: &str) -> Headers {
    let mut headers = Headers::default();
    // The first line is the status.
    for line in raw.split("\r\n").skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            headers.push(name.trim(), value.trim());
        }
    }
    headers
}

/// Reads the rest of a response. The fields are closed in this order: a
/// request before its connection, and that before the session.
struct Body {
    request: Handle,
    _connection: Handle,
    _session: Arc<Handle>,
}

impl Read for Body {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        // Reading alone would wait until the buffer is full.
        let mut available = 0;
        // SAFETY: the request is live and has its response.
        unsafe { WinHttpQueryDataAvailable(self.request.0, &mut available) }.map_err(broken)?;
        let room = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let mut count = 0;
        // SAFETY: the request is live, and `buffer` has at least `room` bytes.
        unsafe {
            WinHttpReadData(
                self.request.0,
                buffer.as_mut_ptr().cast(),
                room.min(available),
                &mut count,
            )
        }
        .map_err(broken)?;
        Ok(count as usize)
    }
}

fn broken(error: windows::core::Error) -> io::Error {
    io::Error::other(describe(error))
}

/// An open WinHTTP handle of any of the three kinds.
struct Handle(*mut c_void);

// SAFETY: WinHTTP handles are not tied to a thread, and a session may be used
// by several at once. Requests and connections are never shared.
unsafe impl Send for Handle {}
// SAFETY: see above.
unsafe impl Sync for Handle {}

impl Handle {
    /// Takes over what a WinHTTP function just returned; null is an error.
    fn new(handle: *mut c_void) -> windows::core::Result<Self> {
        if handle.is_null() {
            Err(windows::core::Error::from_thread())
        } else {
            Ok(Self(handle))
        }
    }

    fn set(&self, option: u32, value: u32) -> windows::core::Result<()> {
        // SAFETY: the handle is live, and all options used here take a DWORD.
        unsafe { WinHttpSetOption(Some(self.0), option, Some(&value.to_ne_bytes())) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: owned and not used afterwards.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Windows has no texts for WinHTTP's errors outside of its own library.
fn describe(error: windows::core::Error) -> String {
    // The Win32 code within the HRESULT.
    let code = error.code().0.cast_unsigned() & 0xffff;
    let known = [
        (ERROR_WINHTTP_TIMEOUT, "the server did not answer in time"),
        (ERROR_WINHTTP_NAME_NOT_RESOLVED, "the server was not found"),
        (ERROR_WINHTTP_CANNOT_CONNECT, "the server cannot be reached"),
        (ERROR_WINHTTP_CONNECTION_ERROR, "the connection was lost"),
        (
            ERROR_WINHTTP_SECURE_FAILURE,
            "the server's certificate is not trusted",
        ),
    ];
    match known.into_iter().find(|(known, _)| *known == code) {
        Some((_, text)) => format!("{text} (WinHTTP error {code})"),
        None => format!("WinHTTP error {code}"),
    }
}

#[cfg(test)]
mod tests;
