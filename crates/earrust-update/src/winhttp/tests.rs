//! Against a server of a few lines on this computer.

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use super::*;
use crate::url::Url;

/// Serves one connection and returns what the client asked for.
fn serve(
    answer: impl FnOnce(&mut TcpStream) -> io::Result<()> + Send + 'static,
) -> (Url, JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("port");
    let port = listener.local_addr().expect("address").port();
    let url = format!("http://127.0.0.1:{port}/a/b%20c?d=%2F&e='{{f}}'");
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("client");
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        while !request.ends_with(b"\r\n\r\n") {
            let count = stream.read(&mut buffer).expect("request");
            assert_ne!(count, 0, "incomplete request");
            request.extend_from_slice(&buffer[..count]);
        }
        // The client may hang up at any time.
        let _ = answer(&mut stream);
        String::from_utf8(request).expect("text")
    });
    (Url::parse(&url).expect("url"), server)
}

fn say(text: &'static str) -> (Url, JoinHandle<String>) {
    serve(move |stream| stream.write_all(text.as_bytes()))
}

fn get(url: Url) -> Result<Response> {
    let mut headers = Headers::default();
    headers.push("Accept", "application/octet-stream");
    WinHttp::new(Proxy::None).get(&Request::new(url, headers))
}

fn read(response: Response) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut body = response.body;
    body.read_to_end(&mut bytes).map(|_| bytes)
}

#[test]
fn sends_exactly_the_request_and_nothing_personal() {
    let (url, server) = say("HTTP/1.1 200 OK\r\nContent-Length: 4\r\nX-Test:  a: b \r\n\r\ndata");
    let port = url.port();
    // The transport is gone before the body is read.
    let response = get(url).expect("answer");
    assert_eq!(response.status, 200);
    assert_eq!(response.headers.get("content-length"), Some("4"));
    assert_eq!(response.headers.get("x-test"), Some("a: b"));
    assert_eq!(read(response).expect("body"), b"data");

    let request = server.join().expect("server");
    let mut lines: Vec<_> = request.trim_end().split("\r\n").collect();
    assert_eq!(lines.remove(0), "GET /a/b%20c?d=%2F&e='{f}' HTTP/1.1");
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            "Accept: application/octet-stream",
            "Connection: Keep-Alive",
            &format!("Host: 127.0.0.1:{port}"),
            "User-Agent: earrust-update",
        ]
    );
}

#[test]
fn does_not_follow_redirects_or_store_cookies() {
    let (url, server) = say(
        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/x\r\nSet-Cookie: a=b\r\nContent-Length: 0\r\n\r\n",
    );
    let transport = WinHttp::new(Proxy::None);
    let response = transport
        .get(&Request::new(url, Headers::default()))
        .expect("answer");
    assert_eq!(response.status, 302);
    assert_eq!(
        response.headers.get("location"),
        Some("http://127.0.0.1:1/x")
    );
    server.join().expect("server");

    let (url, server) = say("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
    transport
        .get(&Request::new(url, Headers::default()))
        .expect("answer");
    let request = server.join().expect("server");
    assert!(!request.to_lowercase().contains("cookie"), "{request}");
}

#[test]
fn does_not_answer_a_request_for_credentials() {
    let (url, server) =
        say("HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: NTLM\r\nContent-Length: 0\r\n\r\n");
    assert_eq!(get(url).expect("answer").status, 401);
    let request = server.join().expect("server");
    assert!(!request.to_lowercase().contains("authorization"));
}

#[test]
fn reads_a_chunked_body() {
    let (url, server) = say(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
    );
    let response = get(url).expect("answer");
    assert_eq!(response.headers.get("Content-Length"), None);
    assert_eq!(read(response).expect("body"), b"hello world");
    server.join().expect("server");
}

#[test]
fn a_body_that_ends_early_does_not_pass_for_a_whole_one() {
    for text in [
        "HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nshort",
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n64\r\nshort",
    ] {
        let (url, server) = say(text);
        match read(get(url).expect("answer")) {
            Ok(body) => assert_eq!(body, b"short"),
            Err(error) => assert!(error.to_string().contains("WinHTTP error"), "{error}"),
        }
        server.join().expect("server");
    }
}

#[test]
fn hands_over_what_has_arrived_without_waiting_for_the_rest() {
    let (url, server) = serve(|stream| {
        stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\n")?;
        for _ in 0..1000 {
            stream.write_all(b"x")?;
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    });
    let mut body = get(url).expect("answer").body;
    let started = Instant::now();
    let mut buffer = [0; 1000];
    for _ in 0..3 {
        let count = body.read(&mut buffer).expect("some bytes");
        assert!((1..1000).contains(&count), "{count}");
    }
    assert!(started.elapsed() < Duration::from_secs(5));
    // Closing the request in the middle must end the connection as well.
    drop(body);
    server.join().expect("server");
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn garbage_and_silence_are_network_errors() {
    for text in ["", "nonsense\r\n\r\n", "HTTP/1.1 200 OK\r\nContent-"] {
        let (url, server) = say(text);
        assert!(matches!(get(url), Err(Error::Network(_))), "{text:?}");
        server.join().expect("server");
    }
    let unused = TcpListener::bind("127.0.0.1:0").expect("port");
    let port = unused.local_addr().expect("address").port();
    drop(unused);
    let url = Url::parse(&format!("http://127.0.0.1:{port}/")).expect("url");
    assert!(matches!(get(url), Err(Error::Network(_))));
}
