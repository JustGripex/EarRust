//! One HTTP request at a time, replaceable for tests.

use std::io::Read;

use crate::Result;
use crate::url::Url;

/// Carries out requests. The updater decides which addresses may be asked and
/// follows redirects itself, one request per hop.
pub trait Transport: Send + Sync {
    /// One GET, redirects not followed.
    fn get(&self, request: &Request) -> Result<Response>;
}

#[derive(Clone, Debug)]
pub struct Request {
    url: Url,
    headers: Headers,
}

impl Request {
    pub(crate) fn new(url: Url, headers: Headers) -> Self {
        Self { url, headers }
    }

    pub fn url(&self) -> &Url {
        &self.url
    }

    /// Without the `User-Agent`, which belongs to the transport.
    pub fn headers(&self) -> &Headers {
        &self.headers
    }
}

pub struct Response {
    pub status: u16,
    pub headers: Headers,
    pub body: Box<dyn Read>,
}

#[derive(Clone, Debug, Default)]
pub struct Headers(Vec<(String, String)>);

impl Headers {
    pub fn push(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.0.push((name.into(), value.into()));
    }

    /// The first value of a header; upper and lower case are the same.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }
}

/// Prepared answers instead of a network.
#[cfg(test)]
pub(crate) mod fake {
    use std::collections::HashMap;
    use std::io::Cursor;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::Error;

    #[derive(Clone)]
    struct Answer {
        status: u16,
        headers: Headers,
        body: Vec<u8>,
    }

    /// Clones share the log, so a test can keep one after giving one away.
    #[derive(Clone, Default)]
    pub(crate) struct Fake {
        answers: HashMap<String, Answer>,
        requests: Arc<Mutex<Vec<Request>>>,
    }

    impl Fake {
        pub(crate) fn on(
            mut self,
            url: &str,
            status: u16,
            headers: &[(&str, &str)],
            body: impl Into<Vec<u8>>,
        ) -> Self {
            let mut all = Headers::default();
            for (name, value) in headers {
                all.push(*name, *value);
            }
            let answer = Answer {
                status,
                headers: all,
                body: body.into(),
            };
            self.answers.insert(url.into(), answer);
            self
        }

        pub(crate) fn requests(&self) -> Vec<Request> {
            self.requests.lock().expect("log").clone()
        }
    }

    impl Transport for Fake {
        fn get(&self, request: &Request) -> Result<Response> {
            self.requests.lock().expect("log").push(request.clone());
            let url = request.url().to_string();
            let answer = self
                .answers
                .get(&url)
                .ok_or_else(|| Error::Network(format!("nothing at {url}")))?
                .clone();
            Ok(Response {
                status: answer.status,
                headers: answer.headers,
                body: Box::new(Cursor::new(answer.body)),
            })
        }
    }
}
