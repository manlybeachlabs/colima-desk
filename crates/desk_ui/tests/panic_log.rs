//! A panic leaves a trace in the app's log (docs/test-cases-mac.md CASE-MAC-19). Its own test binary: the panic hook is global to the
//! process, so no other test shares it.

use desk_ui::applog::{install_panic_hook, AppLog, FILE};

#[test]
fn case_mac_19_a_panic_writes_its_message_place_and_backtrace_to_the_log() {
    let dir = std::env::temp_dir().join(format!("desk-panic-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    install_panic_hook(AppLog::new(&dir));
    let outcome = std::thread::Builder::new()
        .name("crasher".into())
        .spawn(|| panic!("the test's own panic"))
        .unwrap()
        .join();
    assert!(outcome.is_err());
    let text = std::fs::read_to_string(dir.join(FILE)).unwrap();
    let first = text.lines().next().unwrap();
    assert!(
        first.contains(" crashed: the test's own panic at "),
        "{first}"
    );
    assert!(first.contains("panic_log.rs:"), "{first}");
    assert!(first.ends_with("(thread crasher)"), "{first}");
    // The backtrace follows, indented (its frames depend on the build; there is at least one).
    assert!(
        text.lines().nth(1).is_some_and(|l| l.starts_with("  ")),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
