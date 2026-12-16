//! The hand-over from Sparkle (updates-S14): the last Swift build's `appcast.xml` ends with one item whose enclosure is the first Rust
//! Mac build. This module writes that item and checks a whole appcast for it, so the release job and its test share one source.
//!
//! No XML library: the appcast is a small file the release job writes; the checks look at the items' tags and attributes only.

use base64::{engine::general_purpose::STANDARD, Engine};

/// The `<item>` that carries the Rust Mac app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparkleItem {
    /// `sparkle:version`: the build number; higher than every Swift build's.
    pub build: String,
    /// `sparkle:shortVersionString`: "0.3.0".
    pub version: String,
    /// The zip of the `.app` that `vpk pack` made (it holds `Contents/MacOS/UpdateMac` and `sq.version`).
    pub url: String,
    /// `sparkle:edSignature` from Sparkle's `sign_update` with the existing private key (base64 of 64 bytes).
    pub ed_signature: String,
    /// The zip's size in bytes.
    pub length: u64,
    pub minimum_system_version: String,
    pub release_notes_html: String,
    /// `pubDate`, RFC 822 ("Thu, 10 Dec 2026 13:05:00 +0700").
    pub pub_date: String,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl SparkleItem {
    /// The default notes of the hand-over.
    pub const NOTES: &'static str =
        "<p>Colima Desk 0.3 is rebuilt in Rust, for the Mac and Linux. Your machines, containers and update choices stay as they are; look over Settings once, as its other choices start from their defaults.</p>";

    /// The item, ready to append inside `<channel>` of the frozen appcast.
    pub fn to_xml(&self) -> String {
        format!(
            "    <item>\n\
             \x20     <title>Colima Desk {version}</title>\n\
             \x20     <pubDate>{date}</pubDate>\n\
             \x20     <sparkle:version>{build}</sparkle:version>\n\
             \x20     <sparkle:shortVersionString>{version}</sparkle:shortVersionString>\n\
             \x20     <sparkle:minimumSystemVersion>{min}</sparkle:minimumSystemVersion>\n\
             \x20     <description><![CDATA[{notes}]]></description>\n\
             \x20     <enclosure url=\"{url}\" type=\"application/octet-stream\" sparkle:edSignature=\"{sig}\" length=\"{length}\" />\n\
             \x20   </item>\n",
            version = escape(&self.version),
            date = escape(&self.pub_date),
            build = escape(&self.build),
            min = escape(&self.minimum_system_version),
            notes = self.release_notes_html.replace("]]>", "]]]]><![CDATA[>"),
            url = escape(&self.url),
            sig = escape(&self.ed_signature),
            length = self.length,
        )
    }
}

/// What a check found wrong with an appcast (empty means the hand-over is in place).
pub type Problems = Vec<String>;

/// `sparkle:version` text as numbers ("642", "0.3.0.1"): Sparkle compares dot-separated numbers.
fn build_numbers(text: &str) -> Option<Vec<u64>> {
    text.trim()
        .split('.')
        .map(|part| part.parse::<u64>().ok())
        .collect()
}

fn text_between<'a>(item: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = item.find(open)? + open.len();
    let end = item[start..].find(close)? + start;
    Some(item[start..end].trim())
}

fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(&tag[start..end])
}

fn items(appcast: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = appcast;
    while let Some(start) = rest.find("<item>") {
        let after = &rest[start..];
        let Some(end) = after.find("</item>") else {
            break;
        };
        found.push(&after[..end + "</item>".len()]);
        rest = &after[end + "</item>".len()..];
    }
    found
}

/// Check that `appcast` ends with the hand-over item: the last item has the highest build, an https zip, an EdDSA signature of 64
/// bytes and a length, and the version `expected_version` ("0.3.0").
pub fn check_appcast(appcast: &str, expected_version: &str) -> Problems {
    let mut problems = Vec::new();
    let all = items(appcast);
    let Some(last) = all.last() else {
        return vec!["the appcast has no item".to_string()];
    };
    let build_of = |item: &str| {
        text_between(item, "<sparkle:version>", "</sparkle:version>").and_then(build_numbers)
    };
    match build_of(last) {
        None => problems.push("the last item has no readable sparkle:version".to_string()),
        Some(last_build) => {
            for item in &all[..all.len() - 1] {
                if let Some(other) = build_of(item) {
                    if other >= last_build {
                        problems.push(
                            "an earlier item has a build number as high as the last item's"
                                .to_string(),
                        );
                        break;
                    }
                }
            }
        }
    }
    match text_between(
        last,
        "<sparkle:shortVersionString>",
        "</sparkle:shortVersionString>",
    ) {
        Some(v) if v == expected_version => {}
        Some(v) => problems.push(format!(
            "the last item is version {v}, not {expected_version}"
        )),
        None => problems.push("the last item has no sparkle:shortVersionString".to_string()),
    }
    match last
        .find("<enclosure")
        .map(|i| &last[i..])
        .and_then(|t| t.split("/>").next())
    {
        None => problems.push("the last item has no enclosure".to_string()),
        Some(tag) => {
            match attribute(tag, "url") {
                Some(url) if url.starts_with("https://") && url.ends_with(".zip") => {}
                Some(_) => {
                    problems.push("the enclosure must be an https address of a .zip".to_string())
                }
                None => problems.push("the enclosure has no url".to_string()),
            }
            match attribute(tag, "sparkle:edSignature") {
                Some(sig) if STANDARD.decode(sig).is_ok_and(|raw| raw.len() == 64) => {}
                Some(_) => {
                    problems.push("sparkle:edSignature is not base64 of 64 bytes".to_string())
                }
                None => problems.push("the enclosure has no sparkle:edSignature".to_string()),
            }
            match attribute(tag, "length").and_then(|l| l.parse::<u64>().ok()) {
                Some(n) if n > 0 => {}
                _ => problems.push("the enclosure has no length".to_string()),
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> SparkleItem {
        SparkleItem {
            build: "700".into(),
            version: "0.3.0".into(),
            url: "https://github.com/manlybeachlabs/colima-desk/releases/download/v0.3.0/ColimaDesk-0.3.0-osx-Portable.zip".into(),
            ed_signature: STANDARD.encode([5u8; 64]),
            length: 48_000_000,
            minimum_system_version: "14.0".into(),
            release_notes_html: SparkleItem::NOTES.into(),
            pub_date: "Thu, 10 Dec 2026 13:05:00 +0700".into(),
        }
    }

    fn swift_item(build: &str) -> String {
        format!(
            "    <item>\n      <sparkle:version>{build}</sparkle:version>\n      <sparkle:shortVersionString>0.2.{build}</sparkle:shortVersionString>\n      \
             <enclosure url=\"https://example.org/old-{build}.dmg\" sparkle:edSignature=\"{}\" length=\"1000\" />\n    </item>\n",
            STANDARD.encode([1u8; 64])
        )
    }

    fn appcast(items: &[String]) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<rss version=\"2.0\" xmlns:sparkle=\"http://www.andymatuschak.org/xml-namespaces/sparkle\">\n  <channel>\n{}  </channel>\n</rss>\n",
            items.concat()
        )
    }

    #[test]
    fn case_updr_15_sparkle_hand_over() {
        let xml = item().to_xml();
        assert!(xml.contains("<sparkle:version>700</sparkle:version>"));
        assert!(xml.contains("sparkle:edSignature=\""));
        assert!(xml.contains("length=\"48000000\""));
        assert!(
            xml.contains("<![CDATA[<p>Colima Desk 0.3 is rebuilt in Rust, for the Mac and Linux.")
        );
        // a good appcast: the old Swift items, then the Rust build with the highest number
        let good = appcast(&[swift_item("641"), swift_item("642"), xml.clone()]);
        assert_eq!(check_appcast(&good, "0.3.0"), Vec::<String>::new());
        // the build number is not higher than a Swift build's
        let low = appcast(&[swift_item("642"), swift_item("700"), xml.clone()]);
        assert!(check_appcast(&low, "0.3.0")
            .iter()
            .any(|p| p.contains("build number")));
        // not the last item
        let wrong_order = appcast(&[xml.clone(), swift_item("642")]);
        assert!(!check_appcast(&wrong_order, "0.3.0").is_empty());
        // damaged enclosure: no signature, http, a .dmg
        let mut bad = item();
        bad.ed_signature = "short".into();
        assert!(
            check_appcast(&appcast(&[swift_item("642"), bad.to_xml()]), "0.3.0")
                .iter()
                .any(|p| p.contains("edSignature"))
        );
        let mut http = item();
        http.url = "http://example.org/x.zip".into();
        assert!(check_appcast(&appcast(&[http.to_xml()]), "0.3.0")
            .iter()
            .any(|p| p.contains("https")));
        let mut dmg = item();
        dmg.url = "https://example.org/x.dmg".into();
        assert!(!check_appcast(&appcast(&[dmg.to_xml()]), "0.3.0").is_empty());
        // another version, an empty appcast
        assert!(check_appcast(&good, "0.4.0")
            .iter()
            .any(|p| p.contains("0.3.0, not 0.4.0") || p.contains("is version 0.3.0")));
        assert_eq!(
            check_appcast("<rss></rss>", "0.3.0"),
            vec!["the appcast has no item".to_string()]
        );
        // escaping: a stray & or quote in a url never breaks the attribute
        let mut odd = item();
        odd.url = "https://example.org/a&b\".zip".into();
        assert!(odd.to_xml().contains("a&amp;b&quot;.zip"));
    }
}
