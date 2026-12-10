//! The feed: where the update list is, which channel's file is read, and the Ed25519 signature that makes the list trustworthy
//! (updates-S10, S11, S12).

use std::path::PathBuf;

use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

/// Where every release copy looks for a newer version. Moving the feed means changing this one line. The feed file of a channel is
/// `<feed>/releases.<channel>.json`; packages are `<feed>/<FileName>`.
pub const DEFAULT_FEED_URL: &str =
    "https://github.com/manlybeachlabs/colima-desk/releases/latest/download";

/// The public half of the feed key (base64 of 32 bytes). Until the owner's release setup makes the key it is 32 zero bytes, which no
/// signature matches: a build that still carries it does not update itself (updates-S05).
pub const FEED_PUBLIC_KEY_BASE64: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

/// The update channel (updates-S10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Beta,
}

impl Channel {
    pub const ALL: [Channel; 2] = [Channel::Stable, Channel::Beta];

    /// The name `vpk pack --channel` gets and the middle of the feed file name.
    pub fn as_str(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Beta => "beta",
        }
    }

    /// The word Settings shows.
    pub fn label(self) -> &'static str {
        match self {
            Channel::Stable => "Stable",
            Channel::Beta => "Beta",
        }
    }

    /// `releases.stable.json`
    pub fn feed_file(self) -> String {
        format!("releases.{}.json", self.as_str())
    }

    pub fn parse(word: &str) -> Option<Channel> {
        Channel::ALL
            .into_iter()
            .find(|c| c.as_str().eq_ignore_ascii_case(word.trim()))
    }
}

/// A feed address that passed the rules of updates-S11.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedLocation {
    /// `https://…`, or `http://` on this computer (a test feed).
    Http { url: String },
    /// A folder on this computer (a test feed, or a network disk).
    Dir(PathBuf),
}

impl FeedLocation {
    /// The default feed.
    pub fn default_feed() -> Self {
        FeedLocation::Http {
            url: DEFAULT_FEED_URL.to_string(),
        }
    }

    /// Check an address the person typed (or a test passes): https, loopback http, or a folder.
    pub fn parse(input: &str) -> Result<Self, String> {
        let text = input.trim();
        if text.is_empty() {
            return Err("The feed address is empty".to_string());
        }
        if let Some(rest) = text.strip_prefix("https://") {
            return match host_of(rest) {
                Some(_) => Ok(FeedLocation::Http {
                    url: text.trim_end_matches('/').to_string(),
                }),
                None => Err("The feed address has no server name".to_string()),
            };
        }
        if let Some(rest) = text.strip_prefix("http://") {
            return match host_of(rest) {
                Some(host) if is_loopback(&host) => Ok(FeedLocation::Http {
                    url: text.trim_end_matches('/').to_string(),
                }),
                Some(_) => Err("The update feed must use https".to_string()),
                None => Err("The feed address has no server name".to_string()),
            };
        }
        if let Some(path) = text.strip_prefix("file://") {
            return dir_of(path);
        }
        if text.starts_with('/') {
            return dir_of(text);
        }
        Err("The feed address must start with https:// or be a folder".to_string())
    }

    /// A feed on this computer: the only kind a test copy may use (updates-S08).
    pub fn is_local(&self) -> bool {
        match self {
            FeedLocation::Dir(_) => true,
            FeedLocation::Http { url } => url
                .strip_prefix("http://")
                .and_then(host_of)
                .is_some_and(|host| is_loopback(&host)),
        }
    }

    /// The address as the person reads it.
    pub fn display(&self) -> String {
        match self {
            FeedLocation::Http { url } => url.clone(),
            FeedLocation::Dir(path) => path.display().to_string(),
        }
    }
}

fn dir_of(path: &str) -> Result<FeedLocation, String> {
    if path.contains("..") {
        return Err("The feed folder must not contain ..".to_string());
    }
    Ok(FeedLocation::Dir(PathBuf::from(path)))
}

/// The host of `server[:port][/path]` (after the scheme); `None` for an empty host or a user name in the address.
fn host_of(after_scheme: &str) -> Option<String> {
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split(']').next().unwrap_or("").to_string()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    };
    (!host.is_empty()).then_some(host)
}

fn is_loopback(host: &str) -> bool {
    host == "127.0.0.1" || host == "localhost" || host == "::1"
}

/// Why a feed file was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureError {
    /// No `.sig` next to the feed file.
    Missing,
    /// The `.sig` is not base64 of 64 bytes, or the key is not 32 bytes.
    Malformed,
    /// The signature does not match the bytes and the key.
    Invalid,
}

/// The public key the app trusts for feed files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedKey {
    bytes: [u8; 32],
}

impl FeedKey {
    pub fn from_base64(text: &str) -> Result<Self, SignatureError> {
        let raw = STANDARD
            .decode(text.trim())
            .map_err(|_| SignatureError::Malformed)?;
        let bytes: [u8; 32] = raw.try_into().map_err(|_| SignatureError::Malformed)?;
        Ok(Self { bytes })
    }

    /// The key this build carries.
    pub fn release() -> Self {
        Self::from_base64(FEED_PUBLIC_KEY_BASE64)
            .expect("FEED_PUBLIC_KEY_BASE64 is 32 bytes of base64")
    }

    /// The key of a test: the public half of `seed`.
    pub fn of_seed(seed: &[u8; 32]) -> Self {
        Self {
            bytes: SigningKey::from_bytes(seed).verifying_key().to_bytes(),
        }
    }

    /// 32 zero bytes: the key of a build that has not been through the release setup.
    pub fn is_placeholder(&self) -> bool {
        self.bytes == [0u8; 32]
    }

    pub fn to_base64(&self) -> String {
        STANDARD.encode(self.bytes)
    }

    /// Check `signature_base64` (the text of the `.sig` file) over `feed_bytes`.
    pub fn verify(&self, feed_bytes: &[u8], signature_base64: &str) -> Result<(), SignatureError> {
        let raw = STANDARD
            .decode(signature_base64.trim())
            .map_err(|_| SignatureError::Malformed)?;
        let signature = Signature::from_slice(&raw).map_err(|_| SignatureError::Malformed)?;
        let key = VerifyingKey::from_bytes(&self.bytes).map_err(|_| SignatureError::Invalid)?;
        key.verify_strict(feed_bytes, &signature)
            .map_err(|_| SignatureError::Invalid)
    }
}

/// Sign `feed_bytes` with the private seed (the release job; `examples/feed_sign.rs`). Returns the text of the `.sig` file.
pub fn sign_feed(seed: &[u8; 32], feed_bytes: &[u8]) -> String {
    let signature = SigningKey::from_bytes(seed).sign(feed_bytes);
    STANDARD.encode(signature.to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_updr_03_feed_address() {
        let ok = |s: &str| FeedLocation::parse(s).unwrap_or_else(|e| panic!("{s}: {e}"));
        assert_eq!(
            ok("https://example.org/colima-desk/"),
            FeedLocation::Http {
                url: "https://example.org/colima-desk".into()
            }
        );
        assert!(!ok(DEFAULT_FEED_URL).is_local());
        assert!(ok("http://127.0.0.1:8080").is_local());
        assert!(ok("http://localhost:9/updates").is_local());
        assert!(ok("http://[::1]:9").is_local());
        assert_eq!(ok("/tmp/feed"), FeedLocation::Dir("/tmp/feed".into()));
        assert_eq!(
            ok("file:///tmp/feed"),
            FeedLocation::Dir("/tmp/feed".into())
        );
        assert!(ok("/tmp/feed").is_local());
        // refused
        let err = |s: &str| FeedLocation::parse(s).unwrap_err();
        assert_eq!(
            err("http://example.org/feed"),
            "The update feed must use https"
        );
        assert_eq!(
            err("http://127.0.0.1.evil.org/feed"),
            "The update feed must use https"
        );
        assert_eq!(
            err(&format!("http://localhost{}evil.org/", '@')),
            "The feed address has no server name"
        );
        assert_eq!(err("https:///feed"), "The feed address has no server name");
        assert_eq!(err("   "), "The feed address is empty");
        assert_eq!(
            err("ftp://example.org"),
            "The feed address must start with https:// or be a folder"
        );
        assert_eq!(
            err("relative/dir"),
            "The feed address must start with https:// or be a folder"
        );
        assert_eq!(err("/tmp/../etc"), "The feed folder must not contain ..");
        for message in [
            "The update feed must use https",
            "The feed address is empty",
        ] {
            assert!(!message.ends_with('.'));
        }
    }

    #[test]
    fn case_updr_04_channels() {
        assert_eq!(Channel::default(), Channel::Stable);
        assert_eq!(Channel::Stable.feed_file(), "releases.stable.json");
        assert_eq!(Channel::Beta.feed_file(), "releases.beta.json");
        assert_eq!(Channel::Beta.label(), "Beta");
        assert_eq!(Channel::parse(" Beta "), Some(Channel::Beta));
        assert_eq!(Channel::parse("nightly"), None);
        assert_eq!(serde_json::to_string(&Channel::Beta).unwrap(), "\"beta\"");
    }

    #[test]
    fn case_updr_11_feed_signature() {
        let seed = [7u8; 32];
        let other = [9u8; 32];
        let feed = br#"{"Assets":[]}"#;
        let key = FeedKey::of_seed(&seed);
        let good = sign_feed(&seed, feed);
        assert_eq!(key.verify(feed, &good), Ok(()));
        // an altered feed
        assert_eq!(
            key.verify(br#"{"Assets":[1]}"#, &good),
            Err(SignatureError::Invalid)
        );
        // another key's signature
        assert_eq!(
            key.verify(feed, &sign_feed(&other, feed)),
            Err(SignatureError::Invalid)
        );
        // malformed
        assert_eq!(
            key.verify(feed, "not base64 !!"),
            Err(SignatureError::Malformed)
        );
        assert_eq!(key.verify(feed, "AAAA"), Err(SignatureError::Malformed));
        assert_eq!(key.verify(feed, ""), Err(SignatureError::Malformed));
        // the placeholder carried by a build before the release setup matches nothing
        let placeholder = FeedKey::release();
        assert!(placeholder.is_placeholder());
        assert_ne!(placeholder.verify(feed, &good), Ok(()));
        assert!(FeedKey::from_base64("AAAA").is_err());
        assert_eq!(FeedKey::from_base64(&key.to_base64()), Ok(key));
    }
}
