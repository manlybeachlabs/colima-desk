//! The update source Velopack reads through: a signed feed on https, on 127.0.0.1, or in a folder.
//!
//! Replaces Velopack's own `HttpSource` for two reasons: the feed file is checked against its Ed25519 signature before any entry in it is
//! trusted (updates-S12), and the request carries only a user agent (the stock source adds the app id, the version and a random install id
//! to the address). Package checksums (size, SHA-256) are checked by Velopack itself after each download.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::Duration;

use velopack::bundle::Manifest;
use velopack::sources::UpdateSource;
use velopack::{Error, VelopackAsset, VelopackAssetFeed};

use crate::feed::{FeedKey, FeedLocation, SignatureError};

/// Markers in `velopack::Error::Other` that [`crate::backend`] turns into plain sentences.
pub(crate) const MARK_FEED_MISSING: &str = "desk-feed-missing";
pub(crate) const MARK_UNSIGNED: &str = "desk-feed-unsigned";
pub(crate) const MARK_BAD_SIGNATURE: &str = "desk-feed-bad-signature";
pub(crate) const MARK_BAD_ENTRY: &str = "desk-feed-bad-entry";

pub struct SignedFeedSource {
    location: FeedLocation,
    /// `None` is only for a test feed (updates-S08); the updater refuses it for any other feed.
    key: Option<FeedKey>,
    user_agent: String,
    feed_timeout: Duration,
    package_timeout: Duration,
}

impl SignedFeedSource {
    pub fn new(location: FeedLocation, key: Option<FeedKey>, app_version: &str) -> Self {
        Self {
            location,
            key,
            user_agent: format!("ColimaDesk/{app_version}"),
            feed_timeout: Duration::from_secs(30),
            package_timeout: Duration::from_secs(600),
        }
    }

    fn agent(&self, timeout: Duration) -> ureq::Agent {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .user_agent(self.user_agent.as_str())
            .build();
        ureq::Agent::new_with_config(config)
    }

    fn http_url(base: &str, name: &str) -> String {
        format!("{}/{}", base.trim_end_matches('/'), name)
    }

    /// The bytes of a small file of the feed (the list or its signature); `Ok(None)` when it is not there.
    pub(crate) fn fetch_small(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        match &self.location {
            FeedLocation::Dir(dir) => match fs::read(dir.join(name)) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            },
            FeedLocation::Http { url } => {
                let agent = self.agent(self.feed_timeout);
                match agent.get(&Self::http_url(url, name)).call() {
                    Ok(response) => {
                        let mut body = response.into_body();
                        let bytes = body.with_config().limit(32 * 1024 * 1024).read_to_vec()?;
                        Ok(Some(bytes))
                    }
                    Err(ureq::Error::StatusCode(404)) => Ok(None),
                    Err(e) => Err(e.into()),
                }
            }
        }
    }
}

/// A package name from the feed is a plain file name: it cannot point at another folder or another server.
pub(crate) fn is_plain_name(name: &str, extension: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':', '?', '#', '\0'])
        && name.ends_with(extension)
}

fn is_plain_file_name(name: &str) -> bool {
    is_plain_name(name, ".nupkg")
}

impl SignedFeedSource {
    /// A feed file and the signature text that goes with it, checked with the key when there is one (updates-S12). `Ok` is the bytes the
    /// signature covers, and the signature text (empty when no key is set, for a test feed).
    pub(crate) fn fetch_signed(&self, file: &str) -> Result<(Vec<u8>, String), Error> {
        let bytes = self
            .fetch_small(file)?
            .ok_or_else(|| Error::Other(format!("{MARK_FEED_MISSING}: {file}")))?;
        let Some(key) = &self.key else {
            return Ok((bytes, String::new()));
        };
        let signature = self
            .fetch_small(&format!("{file}.sig"))?
            .ok_or_else(|| Error::Other(format!("{MARK_UNSIGNED}: {file}.sig")))?;
        let signature = String::from_utf8_lossy(&signature).into_owned();
        match key.verify(&bytes, &signature) {
            Ok(()) => Ok((bytes, signature)),
            Err(SignatureError::Missing) => {
                Err(Error::Other(format!("{MARK_UNSIGNED}: {file}.sig")))
            }
            Err(_) => Err(Error::Other(format!("{MARK_BAD_SIGNATURE}: {file}"))),
        }
    }

    /// Download the file `name` of the feed into `local_file`, telling `progress` 0 to 100. `size_hint` is used for the percent when the
    /// server sends no length. The caller checks size and checksum.
    pub(crate) fn download_named(
        &self,
        name: &str,
        size_hint: u64,
        local_file: &Path,
        progress: Option<Sender<i16>>,
    ) -> Result<(), Error> {
        let say = |percent: i16| {
            if let Some(progress) = &progress {
                let _ = progress.send(percent);
            }
        };
        match &self.location {
            FeedLocation::Dir(dir) => {
                say(0);
                fs::copy(dir.join(name), local_file)?;
                say(100);
                Ok(())
            }
            FeedLocation::Http { url } => {
                let agent = self.agent(self.package_timeout);
                let response = agent.get(&Self::http_url(url, name)).call()?;
                let (head, body) = response.into_parts();
                let total = head
                    .headers
                    .get("Content-Length")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .filter(|n| *n > 0)
                    .unwrap_or(size_hint.max(1));
                let mut file = fs::File::create(local_file)?;
                let mut reader = body.into_reader();
                let mut buffer = vec![0u8; 256 * 1024];
                let mut done = 0u64;
                let mut last = -1i16;
                say(0);
                loop {
                    let n = reader.read(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    file.write_all(&buffer[..n])?;
                    done += n as u64;
                    let percent = ((done * 100) / total).min(100) as i16;
                    if percent != last {
                        last = percent;
                        say(percent);
                    }
                }
                file.flush()?;
                Ok(())
            }
        }
    }
}

impl UpdateSource for SignedFeedSource {
    fn get_release_feed(
        &self,
        channel: &str,
        _app: &Manifest,
        _staged_user_id: &str,
    ) -> Result<VelopackAssetFeed, Error> {
        // `channel` is the Velopack channel the manager was given: `<os>-<channel>` (Channel::velopack_name)
        let file = format!("releases.{channel}.json");
        let (bytes, _) = self.fetch_signed(&file)?;
        let feed: VelopackAssetFeed = serde_json::from_slice(&bytes)?;
        if let Some(bad) = feed
            .Assets
            .iter()
            .find(|a| !is_plain_file_name(&a.FileName))
        {
            return Err(Error::Other(format!("{MARK_BAD_ENTRY}: {}", bad.FileName)));
        }
        Ok(feed)
    }

    fn download_release_entry(
        &self,
        asset: &VelopackAsset,
        local_file: &Path,
        progress: Option<Sender<i16>>,
    ) -> Result<(), Error> {
        if !is_plain_file_name(&asset.FileName) {
            return Err(Error::Other(format!(
                "{MARK_BAD_ENTRY}: {}",
                asset.FileName
            )));
        }
        self.download_named(&asset.FileName, asset.Size, local_file, progress)
    }
}
