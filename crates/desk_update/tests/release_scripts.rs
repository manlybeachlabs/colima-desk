//! The release scripts' rule of updates-S10: a pre-release version never goes on the stable channel unless the build is marked a test
//! build. The refusals come before any build, container or tool is needed, so these run anywhere; the scripts are run for real.

use std::path::PathBuf;
use std::process::{Command, Output};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(script: &str, args: &[&str]) -> Output {
    Command::new("bash")
        .arg(root().join(script))
        .args(args)
        .current_dir(root())
        .output()
        .expect("bash runs")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn case_updr_57_the_version_rule_itself() {
    let check = |version: &str, channel: &str, test: &str| {
        run(
            "Scripts/check-release-version.sh",
            &[version, channel, test],
        )
        .status
        .success()
    };
    // a release goes on stable
    assert!(check("0.3.1", "stable", "0"));
    assert!(check("0.3.1", "linux-stable", "0"));
    assert!(check("0.3.1", "osx-stable", "0"));
    // a pre-release does not, whichever name the channel has
    assert!(!check("0.3.1-beta.1", "stable", "0"));
    assert!(!check("0.3.1-local.5", "linux-stable", "0"));
    assert!(!check("0.3.1-test.1", "osx-stable", "0"));
    // unless it is a test build
    assert!(check("0.3.1-test.1", "stable", "1"));
    assert!(check("0.3.1-test.1", "osx-stable", "1"));
    // and a beta channel takes it
    assert!(check("0.3.1-beta.1", "beta", "0"));
    assert!(check("0.3.1-beta.1", "osx-beta", "0"));
}

#[test]
fn case_updr_57_package_linux_refuses_a_pre_release_on_stable() {
    let out = run("Scripts/package-linux.sh", &["--version", "0.3.1-beta.1"]);
    assert!(!out.status.success());
    let text = said(&out);
    assert!(
        text.contains("pre-release") && text.contains("stable"),
        "{text}"
    );
    // a bad channel name stays a plain error
    let out = run(
        "Scripts/package-linux.sh",
        &["--version", "0.3.1-beta.1", "--channel", "nightly"],
    );
    assert!(said(&out).contains("--channel is stable or beta"));
}

#[test]
fn case_updr_57_release_linux_refuses_a_pre_release_on_stable_before_it_touches_docker() {
    let out = run("Scripts/release-linux.sh", &["--version", "0.3.1-local.5"]);
    assert!(!out.status.success());
    let text = said(&out);
    assert!(
        text.contains("pre-release") && text.contains("stable"),
        "{text}"
    );
    assert!(
        !text.contains("== release-linux"),
        "nothing was started: {text}"
    );
    // --channel is passed through and checked
    let out = run(
        "Scripts/release-linux.sh",
        &["--version", "0.3.1", "--channel", "nightly"],
    );
    assert!(said(&out).contains("--channel is stable or beta"));
}

#[test]
fn case_updr_57_the_scripts_name_the_test_option() {
    for (script, option) in [
        ("Scripts/package-linux.sh", "--test-version"),
        ("Scripts/release-linux.sh", "--test-version"),
        ("Scripts/package-mac.sh", "--test-version"),
        ("Scripts/package-mac.sh", "--test-id"),
    ] {
        let source = std::fs::read_to_string(root().join(script)).unwrap();
        assert!(source.contains(&format!("{option})")), "{script} {option}");
    }
    let release = std::fs::read_to_string(root().join("Scripts/release-linux.sh")).unwrap();
    assert!(release.contains("--channel)"));
    // no AppImage from appimagetool any more: the published one is vpk's (updates-S34)
    let package = std::fs::read_to_string(root().join("Scripts/package-linux.sh")).unwrap();
    assert!(!package.contains("APPIMAGETOOL=") && !package.contains("\"$APPIMAGETOOL\""));
    assert!(package.contains("vpk pack"));
    // the Mac script asks the same rule
    let mac = std::fs::read_to_string(root().join("Scripts/package-mac.sh")).unwrap();
    assert!(mac.contains("check-release-version.sh"));
}
