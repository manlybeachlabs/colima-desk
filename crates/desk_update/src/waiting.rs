//! The package that waits to be applied, and the signed feed entry that vouches for it (updates-S33).
//!
//! The package is checked once when it is downloaded, but it then sits on disk until Install or the next start. So the signed feed that
//! named it is kept next to it ([`Pin`]), and right before the package is applied (the Install button, quitting, the start hook) the feed
//! is verified again and the package's size and SHA-256 are compared with the entry of that feed. Only the file that entry names is ever
//! applied (never "the newest package in the folder"); anything else in the folder, and any package that does not match, is deleted.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use velopack::{VelopackAsset, VelopackAssetFeed};

use crate::feed::FeedKey;
use crate::source::is_plain_name;

/// The pin's file name, in the packages folder.
pub const PIN_FILE: &str = "colima-desk-pin.json";

/// The biggest pin read: a feed file is small; anything bigger is not ours.
const MAX_PIN_BYTES: u64 = 8 * 1024 * 1024;

/// Which keys make a feed trusted.
#[derive(Debug, Clone)]
pub enum Trust {
    /// A test feed with no key (updates-S08): the feed is taken as it is.
    Unsigned,
    /// The feed must verify with one of these keys.
    Keys(Vec<FeedKey>),
}

impl Trust {
    /// The key the engine was built with (`None`: a test feed with no key).
    pub fn of_key(key: Option<&FeedKey>) -> Self {
        match key {
            Some(key) => Trust::Keys(vec![key.clone()]),
            None => Trust::Unsigned,
        }
    }

    fn accepts(&self, bytes: &[u8], signature: &str) -> bool {
        match self {
            Trust::Unsigned => true,
            Trust::Keys(keys) => keys.iter().any(|key| key.verify(bytes, signature).is_ok()),
        }
    }
}

/// What is saved when a package finished downloading: the feed bytes that were verified, their signature, and which release of that feed
/// was downloaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    /// The feed file exactly as it was read (UTF-8 JSON); the signature covers these bytes.
    pub feed: String,
    /// The text of the `.sig` file (empty for an unsigned test feed).
    pub signature: String,
    /// The version of the entry that was downloaded.
    pub version: String,
}

/// A waiting package that passed every check.
#[derive(Debug, Clone)]
pub struct Waiting {
    /// The entry of the signed feed (the asset to apply).
    pub asset: VelopackAsset,
    /// Where the package is.
    pub path: PathBuf,
}

/// Save the pin of a package that was just downloaded.
pub fn write_pin(dir: &Path, pin: &Pin) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(pin).map_err(std::io::Error::other)?;
    let name = dir.join(PIN_FILE);
    let tmp = dir.join(format!("{PIN_FILE}.tmp"));
    {
        let mut file = crate::private_dir::create_new_file(&tmp)?;
        std::io::Write::write_all(&mut file, &bytes)?;
    }
    fs::rename(tmp, name)
}

fn read_pin(dir: &Path) -> Option<Pin> {
    let path = dir.join(PIN_FILE);
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_PIN_BYTES {
        return None;
    }
    serde_json::from_slice(&fs::read(&path).ok()?).ok()
}

/// Size and SHA-256 of a regular file (never a link) against an entry of the feed.
fn file_matches(path: &Path, asset: &VelopackAsset) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() != asset.Size {
        return false;
    }
    let want = asset.SHA256.trim();
    if want.is_empty() {
        return false;
    }
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(_) => return false,
        }
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    digest.eq_ignore_ascii_case(want)
}

/// Delete every package and partial download in the folder except the file named `keep`, and the pin when `drop_pin`.
fn purge(dir: &Path, keep: Option<&str>, drop_pin: bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let ours = name.ends_with(".nupkg")
            || name.ends_with(".partial")
            || name == format!("{PIN_FILE}.tmp")
            || (drop_pin && name == PIN_FILE);
        if ours && keep != Some(name.as_str()) {
            // remove_file on a link removes the link, never what it points at
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Delete everything an update left in the folder (a cancelled or replaced download).
pub fn clear(dir: &Path) {
    purge(dir, None, true);
}

/// The waiting package of `dir`, or `None` after the folder was cleaned of everything that is not it: the pin must be there and its feed
/// must verify with `trust`; the feed must name a full package of the pinned version with a plain file name and a SHA-256; the file must be
/// a regular file of exactly that size and SHA-256. Anything else (a package nobody vouched for, one changed since, one a link) is deleted.
pub fn verify(dir: &Path, trust: &Trust) -> Option<Waiting> {
    let found = (|| {
        let pin = read_pin(dir)?;
        if !trust.accepts(pin.feed.as_bytes(), &pin.signature) {
            return None;
        }
        let feed: VelopackAssetFeed = serde_json::from_str(&pin.feed).ok()?;
        let asset = feed.Assets.into_iter().find(|a| {
            a.Version == pin.version
                && a.Type.eq_ignore_ascii_case("Full")
                && is_plain_name(&a.FileName, ".nupkg")
        })?;
        let path = dir.join(&asset.FileName);
        file_matches(&path, &asset).then_some(Waiting { asset, path })
    })();
    match &found {
        Some(waiting) => purge(dir, Some(&waiting.asset.FileName), false),
        None => purge(dir, None, true),
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feed::sign_feed;

    const SEED: [u8; 32] = [7; 32];

    fn feed_json(file: &str, size: u64, sha: &str) -> String {
        format!(
            r#"{{"Assets":[{{"PackageId":"X","Version":"1.1.0","Type":"Full","FileName":"{file}","SHA1":"","SHA256":"{sha}","Size":{size},"NotesMarkdown":"","NotesHtml":""}}]}}"#
        )
    }

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn rig(content: &[u8]) -> (tempfile::TempDir, Trust) {
        let dir = tempfile::tempdir().unwrap();
        let feed = feed_json("X-1.1.0-full.nupkg", content.len() as u64, &sha(content));
        let pin = Pin {
            signature: sign_feed(&SEED, feed.as_bytes()),
            feed,
            version: "1.1.0".into(),
        };
        fs::write(dir.path().join("X-1.1.0-full.nupkg"), content).unwrap();
        write_pin(dir.path(), &pin).unwrap();
        (dir, Trust::Keys(vec![FeedKey::of_seed(&SEED)]))
    }

    #[test]
    fn case_updr_50_the_package_the_signed_entry_names_is_the_waiting_one() {
        let (dir, trust) = rig(b"the real package");
        let waiting = verify(dir.path(), &trust).expect("verified");
        assert_eq!(waiting.asset.Version, "1.1.0");
        assert_eq!(waiting.path, dir.path().join("X-1.1.0-full.nupkg"));
    }

    #[test]
    fn case_updr_50_a_swapped_package_is_deleted_and_never_applied() {
        let (dir, trust) = rig(b"the real package");
        // same name and the same size, other bytes: the hash check after the download is long past
        fs::write(dir.path().join("X-1.1.0-full.nupkg"), b"the evil package").unwrap();
        assert!(verify(dir.path(), &trust).is_none());
        assert!(!dir.path().join("X-1.1.0-full.nupkg").exists());
        assert!(!dir.path().join(PIN_FILE).exists());
    }

    #[test]
    fn case_updr_50_an_unsigned_package_nobody_vouched_for_is_deleted() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("X-9.9.9-full.nupkg"), b"planted").unwrap();
        fs::write(dir.path().join("X-9.9.9-full.partial"), b"half").unwrap();
        assert!(verify(dir.path(), &Trust::Keys(vec![FeedKey::of_seed(&SEED)])).is_none());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn case_updr_50_a_pin_with_the_wrong_signature_is_not_trusted() {
        let (dir, _) = rig(b"the real package");
        let other = Trust::Keys(vec![FeedKey::of_seed(&[8; 32])]);
        assert!(verify(dir.path(), &other).is_none());
        assert!(!dir.path().join("X-1.1.0-full.nupkg").exists());
    }

    #[test]
    fn case_updr_50_only_the_named_package_stays_when_others_lie_beside_it() {
        let (dir, trust) = rig(b"the real package");
        fs::write(dir.path().join("X-9.9.9-full.nupkg"), b"newer, planted").unwrap();
        fs::write(dir.path().join("X-1.1.0-full.partial"), b"half").unwrap();
        let waiting = verify(dir.path(), &trust).unwrap();
        assert_eq!(waiting.asset.FileName, "X-1.1.0-full.nupkg");
        assert!(!dir.path().join("X-9.9.9-full.nupkg").exists());
        assert!(!dir.path().join("X-1.1.0-full.partial").exists());
    }

    #[test]
    fn case_updr_50_a_link_in_place_of_the_package_is_refused() {
        let (dir, trust) = rig(b"the real package");
        let elsewhere = tempfile::NamedTempFile::new().unwrap();
        fs::write(elsewhere.path(), b"the real package").unwrap();
        fs::remove_file(dir.path().join("X-1.1.0-full.nupkg")).unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), dir.path().join("X-1.1.0-full.nupkg"))
            .unwrap();
        assert!(verify(dir.path(), &trust).is_none());
        assert!(
            elsewhere.path().exists(),
            "the file behind the link is not deleted"
        );
    }
}
