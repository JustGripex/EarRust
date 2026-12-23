//! The little HTTP a test server needs: one GET per connection.

use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_HEAD: usize = 32 * 1024;

/// Reads one request and returns the path and query of a GET.
pub fn read_target(stream: &TcpStream) -> io::Result<String> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut size = 0;
    loop {
        let mut line = String::new();
        size += reader.read_line(&mut line)?;
        if line.trim_end().is_empty() {
            break;
        }
        if size > MAX_HEAD {
            return Err(invalid("the request is too long"));
        }
    }
    let mut words = first.split_whitespace();
    match (words.next(), words.next()) {
        (Some("GET"), Some(target)) => Ok(target.to_owned()),
        _ => Err(invalid("not a GET request")),
    }
}

/// Sends status line and headers of an answer whose body has `length` bytes.
pub fn send_head(
    mut stream: &TcpStream,
    status: &str,
    length: usize,
    headers: &[(&str, String)],
) -> io::Result<()> {
    let mut head =
        format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())
}

pub fn send(
    mut stream: &TcpStream,
    status: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> io::Result<()> {
    send_head(stream, status, body.len(), headers)?;
    stream.write_all(body)
}

fn invalid(text: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text)
}
