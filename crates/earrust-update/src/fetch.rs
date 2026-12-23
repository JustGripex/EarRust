//! Requests with every hop checked, and bodies with every byte counted.

use std::io::{self, Read, Write};
use std::time::{Duration, Instant, SystemTime};

use crate::endpoint::{Endpoint, Purpose, malformed};
use crate::rate_limit;
use crate::transport::{Headers, Request, Response, Transport};
use crate::updater::Progress;
use crate::url::Url;
use crate::{Cancel, Error, Result};

const MAX_REDIRECTS: usize = 5;
const CHUNK: usize = 64 * 1024;

/// When to give up, however lively the server is. Looked at between the steps
/// that can take long.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Deadline(Option<Instant>);

impl Deadline {
    pub(crate) const NEVER: Self = Self(None);

    pub(crate) fn after(patience: Duration) -> Self {
        Self(Instant::now().checked_add(patience))
    }

    fn check(self) -> Result<()> {
        if self.0.is_some_and(|end| Instant::now() >= end) {
            return Err(Error::Network("the server took too long".into()));
        }
        Ok(())
    }
}

/// Asks for `url` and follows redirects, each only after a look at where it
/// leads. The answer can have any status that is not a redirect.
pub(crate) fn get(
    transport: &dyn Transport,
    endpoint: &Endpoint,
    purpose: Purpose,
    mut url: Url,
    deadline: Deadline,
) -> Result<Response> {
    for _ in 0..=MAX_REDIRECTS {
        deadline.check()?;
        endpoint.check(purpose, &url)?;
        let response = transport.get(&Request::new(url.clone(), headers(purpose)))?;
        if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
            return Ok(response);
        }
        let location = response
            .headers
            .get("Location")
            .ok_or_else(|| Error::BadResponse("a redirect without a target".into()))?;
        url = url.join(location).ok_or_else(malformed)?;
    }
    Err(Error::BadResponse("too many redirects".into()))
}

fn headers(purpose: Purpose) -> Headers {
    let mut headers = Headers::default();
    match purpose {
        Purpose::Api => {
            headers.push("Accept", "application/vnd.github+json");
            // No X-GitHub-Api-Version: a version that has ended is answered with
            // 410, so naming one would end updates for every copy on that day.
        }
        Purpose::Download => headers.push("Accept", "application/octet-stream"),
    }
    headers
}

/// Turns every status but 200 into an error.
pub(crate) fn expect_ok(response: Response, purpose: Purpose, now: SystemTime) -> Result<Response> {
    match (response.status, purpose) {
        (200, _) => Ok(response),
        // On the asset hosts a 403 is an expired link and not a limit.
        (403, Purpose::Api) | (429, _) => Err(Error::RateLimited {
            retry_after: rate_limit::retry_after(&response.headers, now),
        }),
        // Not from the server at all.
        (407, _) => Err(Error::Network("the proxy asks for a sign-in".into())),
        (status, _) => Err(Error::BadResponse(format!("HTTP status {status}"))),
    }
}

/// The whole body, as long as it is not larger than `limit` bytes.
pub(crate) fn read_all(mut response: Response, limit: u64, deadline: Deadline) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut buffer = vec![0; CHUNK];
    loop {
        deadline.check()?;
        match response.body.read(&mut buffer) {
            Ok(0) => return Ok(bytes),
            Ok(count) => bytes.extend_from_slice(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(lost(error)),
        }
        if bytes.len() as u64 > limit {
            return Err(Error::TooLarge);
        }
    }
}

/// Copies a body of exactly `size` bytes to `target`.
pub(crate) fn receive(
    mut response: Response,
    size: u64,
    target: &mut dyn Write,
    cancel: &Cancel,
    progress: &mut dyn FnMut(Progress),
) -> Result<()> {
    if let Some(length) = response.headers.get("Content-Length")
        && length.parse() != Ok(size)
    {
        return Err(Error::BadResponse("the download has another size".into()));
    }
    let mut buffer = vec![0; CHUNK];
    let mut received = 0;
    loop {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let count = match response.body.read(&mut buffer) {
            Ok(0) if received == size => return Ok(()),
            Ok(0) => return Err(Error::Network("the download ended early".into())),
            Ok(count) => count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(lost(error)),
        };
        received += count as u64;
        if received > size {
            return Err(Error::TooLarge);
        }
        target.write_all(&buffer[..count])?;
        progress(Progress {
            received,
            total: size,
        });
    }
}

fn lost(error: io::Error) -> Error {
    Error::Network(error.to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use super::*;
    use crate::transport::fake::Fake;

    const START: &str = "https://github.com/JustGripex/EarRust/releases/download/v1/earrust.exe";
    const ASSET: &str = "https://release-assets.githubusercontent.com/a?sig=x%2B";

    fn download(fake: &Fake) -> Result<Response> {
        let url = Url::parse(START).expect("url");
        get(
            fake,
            &Endpoint::github(),
            Purpose::Download,
            url,
            Deadline::NEVER,
        )
    }

    fn hosts(fake: &Fake) -> Vec<String> {
        let requests = fake.requests();
        requests.iter().map(|r| r.url().host().into()).collect()
    }

    fn untrusted<T>(result: Result<T>) -> bool {
        matches!(result, Err(Error::UntrustedUrl(_)))
    }

    #[test]
    fn follows_the_redirect_to_the_asset_host() {
        let fake = Fake::default()
            .on(START, 302, &[("location", ASSET)], "")
            .on(ASSET, 200, &[], "data");
        let response = download(&fake).expect("allowed");
        assert_eq!(
            read_all(response, 10, Deadline::NEVER).expect("body"),
            b"data"
        );
        let requests = fake.requests();
        assert_eq!(requests.len(), 2);
        for request in requests {
            let headers: Vec<_> = request.headers().iter().collect();
            assert_eq!(headers, [("Accept", "application/octet-stream")]);
        }
    }

    #[test]
    fn a_redirect_elsewhere_is_refused_before_connecting() {
        for target in [
            "https://evil.example/earrust.exe",
            "//evil.example/earrust.exe",
            "https://github.com.evil.example/a",
            "https://github.com@evil.example/a",
            "https://api.github.com/a",
            "http://release-assets.githubusercontent.com/a",
            "http://github.com/a",
            "http://127.0.0.1:80/a",
            "ftp://github.com/a",
            "relative",
            "",
        ] {
            let fake = Fake::default().on(START, 302, &[("Location", target)], "");
            assert!(untrusted(download(&fake)), "{target}");
            assert_eq!(hosts(&fake), ["github.com"], "{target}");
        }
    }

    #[test]
    fn a_later_hop_is_checked_like_the_first() {
        let fake = Fake::default()
            .on(START, 302, &[("Location", ASSET)], "")
            .on(ASSET, 307, &[("Location", "https://evil.example/")], "");
        assert!(untrusted(download(&fake)));
        assert_eq!(fake.requests().len(), 2);
    }

    #[test]
    fn a_relative_location_stays_on_the_host() {
        let fake = Fake::default()
            .on(START, 301, &[("Location", "/moved?x=1")], "")
            .on("https://github.com/moved?x=1", 200, &[], "");
        assert_eq!(download(&fake).expect("allowed").status, 200);
    }

    #[test]
    fn redirects_end_somewhere() {
        let fake = Fake::default().on(START, 302, &[("Location", START)], "");
        assert!(matches!(download(&fake), Err(Error::BadResponse(_))));
        assert_eq!(fake.requests().len(), 1 + MAX_REDIRECTS);

        // Exactly as many as allowed.
        let hop = |i| format!("https://github.com/{i}");
        let mut fake = Fake::default().on(START, 302, &[("Location", &hop(1))], "");
        for i in 1..MAX_REDIRECTS {
            fake = fake.on(&hop(i), 302, &[("Location", &hop(i + 1))], "");
        }
        let fake = fake.on(&hop(MAX_REDIRECTS), 200, &[], "");
        assert_eq!(download(&fake).expect("allowed").status, 200);

        let fake = Fake::default().on(START, 302, &[], "");
        assert!(matches!(download(&fake), Err(Error::BadResponse(_))));
    }

    #[test]
    fn a_renamed_repository_is_followed_within_the_api() {
        let endpoint = Endpoint::github();
        let start = endpoint.releases_url(false).expect("url");
        let moved = "https://api.github.com/repositories/1/releases/latest";
        let ask = |fake: &Fake| {
            get(
                fake,
                &endpoint,
                Purpose::Api,
                start.clone(),
                Deadline::NEVER,
            )
        };

        let fake = Fake::default()
            .on(&start.to_string(), 301, &[("Location", moved)], "")
            .on(moved, 200, &[], "{}");
        assert_eq!(ask(&fake).expect("allowed").status, 200);
        let request = &fake.requests()[1];
        let headers: Vec<_> = request.headers().iter().collect();
        assert_eq!(headers, [("Accept", "application/vnd.github+json")]);
        assert_eq!(request.headers().get("X-GitHub-Api-Version"), None);

        let away = [("Location", "https://github.com/a")];
        assert!(untrusted(ask(&Fake::default().on(
            &start.to_string(),
            301,
            &away,
            ""
        ))));
    }

    #[test]
    fn statuses() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_000_000);
        let judge = |status, purpose| {
            let mut headers = Headers::default();
            headers.push("Retry-After", "7");
            let response = Response {
                status,
                headers,
                body: Box::new(io::empty()),
            };
            expect_ok(response, purpose, now)
        };
        let limited = |result| matches!(result, Err(Error::RateLimited { retry_after }) if retry_after.as_secs() == 7);
        for purpose in [Purpose::Api, Purpose::Download] {
            assert!(judge(200, purpose).is_ok());
            assert!(limited(judge(429, purpose)));
            assert!(matches!(judge(407, purpose), Err(Error::Network(_))));
            for status in [204, 206, 304, 400, 404, 410, 500, 503] {
                assert!(matches!(judge(status, purpose), Err(Error::BadResponse(_))));
            }
        }
        assert!(limited(judge(403, Purpose::Api)));
        assert!(matches!(
            judge(403, Purpose::Download),
            Err(Error::BadResponse(_))
        ));
    }

    #[test]
    fn a_deadline_is_looked_at_before_each_request() {
        /// Every answer takes a while and leads to the next one.
        struct Slow(AtomicUsize);
        impl Transport for Slow {
            fn get(&self, _: &Request) -> Result<Response> {
                self.0.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(60));
                let mut headers = Headers::default();
                headers.push("Location", START);
                Ok(Response {
                    status: 302,
                    headers,
                    body: Box::new(io::empty()),
                })
            }
        }
        let slow = Slow(AtomicUsize::new(0));
        let url = Url::parse(START).expect("url");
        let deadline = Deadline::after(Duration::from_millis(100));
        let endpoint = Endpoint::github();
        let result = get(&slow, &endpoint, Purpose::Download, url, deadline);
        // Without the deadline it would be "too many redirects".
        assert!(matches!(result, Err(Error::Network(_))));
        assert!(slow.0.load(Ordering::Relaxed) <= 2);
    }

    #[test]
    fn a_deadline_ends_a_body_that_trickles() {
        struct Trickle;
        impl Read for Trickle {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                std::thread::sleep(Duration::from_millis(5));
                buffer[0] = b' ';
                Ok(1)
            }
        }
        let start = Instant::now();
        let deadline = Deadline::after(Duration::from_millis(50));
        let result = read_all(body(None, Trickle), u64::MAX, deadline);
        assert!(matches!(result, Err(Error::Network(_))));
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    /// A body in small pieces that counts how often it is read.
    struct Pieces {
        left: usize,
        reads: Arc<AtomicUsize>,
    }

    impl Read for Pieces {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.reads.fetch_add(1, Ordering::Relaxed);
            let count = self.left.min(10).min(buffer.len());
            buffer[..count].fill(b'x');
            self.left -= count;
            Ok(count)
        }
    }

    fn body(length: Option<&str>, body: impl Read + 'static) -> Response {
        let mut headers = Headers::default();
        if let Some(length) = length {
            headers.push("Content-Length", length);
        }
        Response {
            status: 200,
            headers,
            body: Box::new(body),
        }
    }

    fn receive_quietly(response: Response, size: u64) -> (Result<()>, Vec<u8>) {
        let mut target = Vec::new();
        let result = receive(response, size, &mut target, &Cancel::default(), &mut |_| {});
        (result, target)
    }

    #[test]
    fn receives_exactly_the_announced_size() {
        for length in [None, Some("4")] {
            let (result, target) = receive_quietly(body(length, &b"data"[..]), 4);
            assert!(result.is_ok());
            assert_eq!(target, b"data");
        }
        let (result, _) = receive_quietly(body(None, &b"dat"[..]), 4);
        assert!(matches!(result, Err(Error::Network(_))));
        let (result, target) = receive_quietly(body(None, &b"data!"[..]), 4);
        assert!(matches!(result, Err(Error::TooLarge)));
        assert!(target.is_empty(), "surplus must not reach the disk");
    }

    #[test]
    fn a_lying_content_length_is_refused() {
        for length in ["3", "5", "", "-1", "4, 4", "99999999999999999999"] {
            let (result, target) = receive_quietly(body(Some(length), &b"data"[..]), 4);
            assert!(matches!(result, Err(Error::BadResponse(_))), "{length}");
            assert!(target.is_empty());
        }
    }

    #[test]
    fn an_endless_body_is_cut_off() {
        let (result, target) = receive_quietly(body(None, io::repeat(0)), 100_000);
        assert!(matches!(result, Err(Error::TooLarge)));
        assert!(target.len() <= 100_000);
        assert!(matches!(
            read_all(body(None, io::repeat(0)), 1000, Deadline::NEVER),
            Err(Error::TooLarge)
        ));
        assert_eq!(
            read_all(body(None, &b"data"[..]), 4, Deadline::NEVER).expect("fits"),
            b"data"
        );
    }

    #[test]
    fn a_broken_connection_is_a_network_error_and_a_full_disk_is_not() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("reset"))
            }
        }
        let (result, _) = receive_quietly(body(None, Broken), 4);
        assert!(matches!(result, Err(Error::Network(_))));

        let mut full: &mut [u8] = &mut [0; 2];
        let response = body(None, &b"data"[..]);
        let result = receive(response, 4, &mut full, &Cancel::default(), &mut |_| {});
        assert!(matches!(result, Err(Error::Io(_))));
    }

    #[test]
    fn cancelling_stops_before_the_next_read() {
        let reads = Arc::new(AtomicUsize::new(0));
        let pieces = Pieces {
            left: 100,
            reads: reads.clone(),
        };
        let response = body(None, pieces);
        let cancel = Cancel::default();
        let other = cancel.clone();
        let mut seen = Vec::new();
        let mut target = Vec::new();
        let result = receive(response, 100, &mut target, &cancel, &mut |progress| {
            seen.push((progress.received, progress.total));
            if progress.received == 50 {
                other.cancel();
            }
        });
        assert!(matches!(result, Err(Error::Cancelled)));
        assert_eq!(seen, [10, 20, 30, 40, 50].map(|received| (received, 100)));
        assert_eq!(target.len(), 50);
        assert_eq!(reads.load(Ordering::Relaxed), 5);
    }
}
