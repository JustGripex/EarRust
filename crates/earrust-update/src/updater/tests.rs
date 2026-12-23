//! Whole flows with prepared answers and a dummy program in a temporary folder.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;

use super::*;
use crate::digest;
use crate::install::testing::program::unusable;
use crate::install::testing::temp_dir;
use crate::transport::fake::Fake;

const LATEST: &str = "https://api.github.com/repos/JustGripex/EarRust/releases/latest";
const LIST: &str = "https://api.github.com/repos/JustGripex/EarRust/releases?per_page=30";
const DOWNLOAD: &str = "https://github.com/JustGripex/EarRust/releases/download/v1.1.0/earrust.exe";
const ASSET: &str = "https://release-assets.githubusercontent.com/1/2?sig=3";

/// What the release of version 1.1.0 consists of.
fn newer() -> Vec<u8> {
    unusable("1.1.0")
}

/// A folder of its own for each test, removed afterwards.
pub(super) struct Folder(PathBuf);

impl Folder {
    pub(super) fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("earrust-updater-{}-{count}", std::process::id());
        let folder = Self(temp_dir().join(name));
        fs::create_dir(&folder.0).expect("a new folder");
        fs::write(folder.exe(), "the old program").expect("writable");
        folder
    }

    pub(super) fn exe(&self) -> PathBuf {
        self.0.join("dummy.exe")
    }

    /// The names and contents of everything but the lock.
    pub(super) fn files(&self) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<_> = fs::read_dir(&self.0)
            .expect("folder")
            .map(|entry| entry.expect("entry"))
            .map(|entry| (entry.file_name().into_string().expect("text"), entry.path()))
            .filter(|(name, _)| !name.ends_with(".update-lock"))
            .map(|(name, path)| (name, fs::read(path).expect("readable")))
            .collect();
        files.sort();
        files
    }

    fn is_untouched(&self) -> bool {
        self.files() == [("dummy.exe".to_owned(), b"the old program".to_vec())]
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn updater(fake: &Fake, exe: &Path, prereleases: bool) -> Updater {
    let config = Config {
        endpoint: Endpoint::github(),
        current: Version::new(1, 0, 0),
        prereleases,
        exe: exe.to_owned(),
    };
    Updater::with_transport(config, Box::new(fake.clone()))
}

fn check(fake: Fake) -> Result<Check> {
    updater(&fake, Path::new("unused.exe"), false).check()
}

/// Version 1.1.0 with the digest of [`newer()`].
fn answer() -> String {
    answer_for(&newer())
}

/// Version 1.1.0 with these contents and the right digest for them.
fn answer_for(program: &[u8]) -> String {
    json!({
        "tag_name": "v1.1.0",
        "html_url": "https://github.com/JustGripex/EarRust/releases/tag/v1.1.0",
        "draft": false,
        "prerelease": false,
        "assets": [{
            "name": "earrust.exe",
            "size": program.len(),
            "state": "uploaded",
            "digest": digest::of_reader(&mut &program[..]).expect("digest").to_string(),
            "browser_download_url": DOWNLOAD
        }]
    })
    .to_string()
}

fn redirecting() -> Fake {
    Fake::default()
        .on(LATEST, 200, &[], answer())
        .on(DOWNLOAD, 302, &[("Location", ASSET)], "")
}

fn update(fake: Fake, folder: &Folder, cancel: &Cancel) -> Result<Staged> {
    let updater = updater(&fake, &folder.exe(), false);
    let Check::Available(release) = updater.check()? else {
        panic!("an update was expected");
    };
    updater.download(&release, cancel, &mut |_| {})
}

#[test]
fn can_be_shared_between_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<Updater>();
}

#[test]
fn finds_downloads_and_verifies() {
    let folder = Folder::new();
    let length = newer().len().to_string();
    let fake = redirecting().on(ASSET, 200, &[("Content-Length", &length)], newer());
    let updater = updater(&fake, &folder.exe(), false);
    let Check::Available(release) = updater.check().expect("answer") else {
        panic!("an update was expected");
    };
    assert_eq!(*release.version(), Version::new(1, 1, 0));

    let mut seen = Vec::new();
    let staged = updater
        .download(&release, &Cancel::default(), &mut |progress| {
            seen.push(progress);
        })
        .expect("verified");
    let total = newer().len() as u64;
    let received = total;
    assert_eq!(seen, [Progress { received, total }]);
    let names: Vec<_> = folder.files().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["dummy.exe", "dummy.exe.update-new"]);
    drop(staged);
    assert!(folder.is_untouched());
}

#[test]
fn a_repository_without_releases_is_up_to_date() {
    let fake = Fake::default()
        .on(
            LATEST,
            404,
            &[],
            r#"{"message":"Not Found","status":"404"}"#,
        )
        .on(LIST, 404, &[], "");
    for prereleases in [false, true] {
        let updater = updater(&fake, Path::new("unused.exe"), prereleases);
        assert_eq!(updater.check().expect("not an error"), Check::UpToDate);
    }
}

#[test]
fn prereleases_come_from_the_list() {
    let list = format!("[{}]", answer().replace("v1.1.0", "v1.1.0-rc.1"));
    let fake = Fake::default().on(LIST, 200, &[], list);
    let updater = updater(&fake, Path::new("unused.exe"), true);
    let Check::Available(release) = updater.check().expect("answer") else {
        panic!("an update was expected");
    };
    assert_eq!(release.version().to_string(), "1.1.0-rc.1");
}

#[test]
fn bad_answers() {
    let answer = |status, body: &str| check(Fake::default().on(LATEST, status, &[], body));
    for (status, body) in [
        (200, "<html>"),
        (200, ""),
        (500, "{}"),
        (304, ""),
        (410, "{}"),
    ] {
        assert!(
            matches!(answer(status, body), Err(Error::BadResponse(_))),
            "{status} {body}"
        );
    }
    for status in [403, 429] {
        assert!(matches!(
            answer(status, ""),
            Err(Error::RateLimited { retry_after }) if retry_after.as_secs() == 60
        ));
    }
    let endless = " ".repeat(MAX_JSON as usize + 1);
    assert!(matches!(answer(200, &endless), Err(Error::TooLarge)));
    assert!(matches!(check(Fake::default()), Err(Error::Network(_))));
}

#[test]
fn a_bad_download_leaves_nothing_behind() {
    let mut altered = newer();
    altered[0] ^= 1;
    let download = |status, body: &[u8]| {
        let folder = Folder::new();
        let fake = redirecting().on(ASSET, status, &[], body);
        let result = update(fake, &folder, &Cancel::default());
        assert!(folder.is_untouched(), "{:?}", folder.files());
        result
    };
    assert!(matches!(
        download(200, &altered),
        Err(Error::DigestMismatch)
    ));
    assert!(matches!(
        download(200, &newer()[1..]),
        Err(Error::Network(_))
    ));
    assert!(matches!(
        download(200, &[&newer()[..], b"!"].concat()),
        Err(Error::TooLarge)
    ));
    for status in [403, 404, 500] {
        assert!(matches!(
            download(status, &newer()),
            Err(Error::BadResponse(_))
        ));
    }
}

#[test]
fn cancelling_leaves_nothing_behind() {
    // Before the start: not a single request.
    let folder = Folder::new();
    let fake = redirecting().on(ASSET, 200, &[], newer());
    let cancel = Cancel::default();
    cancel.cancel();
    let result = update(fake.clone(), &folder, &cancel);
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(fake.requests().len(), 1);
    assert!(folder.is_untouched());

    // Half way.
    let updater = updater(&fake, &folder.exe(), false);
    let Check::Available(release) = updater.check().expect("answer") else {
        panic!("an update was expected");
    };
    let cancel = Cancel::default();
    let result = updater.download(&release, &cancel, &mut |_| cancel.cancel());
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(folder.is_untouched());
}

#[test]
fn a_program_of_another_version_is_refused() {
    for program in [unusable("1.0.9"), unusable("1.2.0"), b"no program".to_vec()] {
        let folder = Folder::new();
        let fake = Fake::default()
            .on(LATEST, 200, &[], answer_for(&program))
            .on(DOWNLOAD, 302, &[("Location", ASSET)], "")
            .on(ASSET, 200, &[], program);
        let result = update(fake, &folder, &Cancel::default());
        assert!(matches!(result, Err(Error::WrongVersion)), "{result:?}");
        assert!(folder.is_untouched());
    }
}

#[test]
fn a_check_has_a_limit_for_everything_it_does() {
    let fake = redirecting();
    let updater = updater(&fake, Path::new("unused.exe"), false);
    let long_over = Deadline::after(Duration::ZERO);
    let result = updater.check_before(long_over);
    assert!(matches!(result, Err(Error::Network(_))));
    assert_eq!(fake.requests().len(), 0);
    let enough = Deadline::after(CHECK_PATIENCE);
    assert!(matches!(
        updater.check_before(enough),
        Ok(Check::Available(_))
    ));
}
