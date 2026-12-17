//! `Scripts/sign-feed.py` against `desk_update::feed` (updates-S12): what the script signs the app verifies, byte for byte the same as
//! `sign_feed`, and what `sign_feed` signs the script's `--check` accepts. Both engines of the script (the `cryptography` package and the
//! pure-python Ed25519) are run; the first is skipped when the package is not installed.

use std::path::PathBuf;
use std::process::{Command, Output};

use base64::{engine::general_purpose::STANDARD, Engine};
use desk_update::feed::{sign_feed, FeedKey};

const SEED: [u8; 32] = [7; 32];

fn script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Scripts/sign-feed.py")
}

fn run(args: &[&str]) -> Output {
    Command::new("python3")
        // -I: no PYTHONPATH, no user site, no current-directory imports
        .arg("-I")
        .arg(script())
        .args(args)
        .output()
        .expect("python3 runs")
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn case_updr_27_the_sign_feed_script_and_the_app_agree() {
    let mut engines = vec!["pure", "auto"];
    let probe = run(&[
        "--engine",
        "cryptography",
        "--print-public",
        "--seed-file",
        "/nonexistent",
    ]);
    if !text(&probe).contains("cryptography package is not installed") {
        engines.push("cryptography");
    } else {
        eprintln!(
            "note: the cryptography package is not installed; only the pure-python engine was run"
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let seed_b64 = STANDARD.encode(SEED);
    let seed_file = dir.path().join("seed.txt");
    std::fs::write(
        &seed_file,
        format!("# a test key, made by the test\n{seed_b64}\n"),
    )
    .unwrap();
    let seed_arg = seed_file.to_str().unwrap();
    let key = FeedKey::of_seed(&SEED);
    for engine in engines {
        // the public key the script derives is the one the app derives
        let out = run(&[
            "--engine",
            engine,
            "--seed-file",
            seed_arg,
            "--print-public",
        ]);
        assert_eq!(text(&out).trim(), key.to_base64(), "{engine}");
        // sign two feeds: the app verifies both, and the bytes are the ones sign_feed makes
        let feeds: Vec<PathBuf> = ["releases.linux-stable.json", "linux-packages.stable.json"]
            .iter()
            .map(|name| {
                let path = dir.path().join(format!("{engine}-{name}"));
                std::fs::write(
                    &path,
                    format!(r#"{{"engine":"{engine}","Assets":[1,2,3]}}"#),
                )
                .unwrap();
                path
            })
            .collect();
        let mut args = vec!["--engine", engine, "--seed-file", seed_arg];
        args.extend(feeds.iter().map(|p| p.to_str().unwrap()));
        let out = run(&args);
        assert!(out.status.success(), "{engine}: {}", text(&out));
        assert!(!text(&out).contains(&seed_b64), "the seed is never printed");
        for feed in &feeds {
            let bytes = std::fs::read(feed).unwrap();
            let sig = std::fs::read_to_string(format!("{}.sig", feed.display())).unwrap();
            assert_eq!(
                key.verify(&bytes, &sig),
                Ok(()),
                "{engine}: the app verifies the script's signature"
            );
            assert_eq!(
                sig,
                sign_feed(&SEED, &bytes),
                "{engine}: Ed25519 is deterministic, so the two agree"
            );
        }
        // --check accepts the app's own signature, and refuses a changed feed, a wrong key and a missing signature
        let feed = dir.path().join(format!("{engine}-made-by-app.json"));
        std::fs::write(&feed, br#"{"Assets":[]}"#).unwrap();
        std::fs::write(
            format!("{}.sig", feed.display()),
            sign_feed(&SEED, br#"{"Assets":[]}"#),
        )
        .unwrap();
        let public = key.to_base64();
        let feed_arg = feed.to_str().unwrap();
        let ok = run(&["--engine", engine, "--check", "--public", &public, feed_arg]);
        assert!(ok.status.success(), "{engine}: {}", text(&ok));
        let other = FeedKey::of_seed(&[8; 32]).to_base64();
        let wrong = run(&["--engine", engine, "--check", "--public", &other, feed_arg]);
        assert_eq!(wrong.status.code(), Some(1), "{engine}");
        std::fs::write(&feed, br#"{"Assets":[1]}"#).unwrap();
        let changed = run(&["--engine", engine, "--check", "--public", &public, feed_arg]);
        assert_eq!(changed.status.code(), Some(1), "{engine}");
        std::fs::remove_file(format!("{}.sig", feed.display())).unwrap();
        let missing = run(&["--engine", engine, "--check", "--public", &public, feed_arg]);
        assert_eq!(missing.status.code(), Some(1), "{engine}");
    }
}

#[test]
fn case_updr_27_a_64_byte_key_file_is_seed_then_public_key() {
    let dir = tempfile::tempdir().unwrap();
    let key = FeedKey::of_seed(&SEED);
    let public: [u8; 32] = STANDARD
        .decode(key.to_base64())
        .unwrap()
        .try_into()
        .unwrap();
    let feed = dir.path().join("releases.linux-stable.json");
    std::fs::write(&feed, b"{}").unwrap();
    let feed_arg = feed.to_str().unwrap();
    // seed + its public key (the libsodium form): the first 32 bytes are the seed
    let good = dir.path().join("sparkle-style.txt");
    let mut both = SEED.to_vec();
    both.extend_from_slice(&public);
    std::fs::write(&good, STANDARD.encode(&both)).unwrap();
    let out = run(&[
        "--engine",
        "pure",
        "--seed-file",
        good.to_str().unwrap(),
        feed_arg,
    ]);
    assert!(out.status.success(), "{}", text(&out));
    let sig = std::fs::read_to_string(format!("{feed_arg}.sig")).unwrap();
    assert_eq!(key.verify(b"{}", &sig), Ok(()));
    // the second half is not the public key of the first: refused, nothing signed, the key not printed
    let bad = dir.path().join("mismatch.txt");
    let mut wrong = SEED.to_vec();
    wrong.extend_from_slice(&[9u8; 32]);
    std::fs::write(&bad, STANDARD.encode(&wrong)).unwrap();
    std::fs::remove_file(format!("{feed_arg}.sig")).unwrap();
    let out = run(&[
        "--engine",
        "pure",
        "--seed-file",
        bad.to_str().unwrap(),
        feed_arg,
    ]);
    assert!(!out.status.success());
    assert!(!std::path::Path::new(&format!("{feed_arg}.sig")).exists());
    assert!(!text(&out).contains(&STANDARD.encode(&wrong)));
    // other lengths and junk
    for (name, content) in [
        ("short.txt", STANDARD.encode([1u8; 16])),
        ("junk.txt", "not base64 !!".to_string()),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        let out = run(&["--seed-file", path.to_str().unwrap(), feed_arg]);
        assert!(!out.status.success(), "{name}");
    }
}
