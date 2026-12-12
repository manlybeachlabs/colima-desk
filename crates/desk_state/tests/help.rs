//! The Help menu in the window's reducer (docs/test-cases-mac.md CASE-MAC-09..11): links go to the host, Show Logs asks the host for the log
//! folder, Copy Diagnostics reads the fake world's versions and machines, copies the text and says so in a toast.

use desk_state::app::{root_reducer, RootAction, RootState};
use desk_state::help::{HelpItem, COPIED};
use desk_state::shell::{ShellAction, TOAST_SECONDS};
use desk_state::{Deps, HostRequest, RecordingHost, TcaStore};
use std::time::Duration;

fn store(world: &str, host: &RecordingHost) -> TcaStore<RootState, RootAction> {
    let clients = desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients();
    let mut state = RootState::default();
    state.shell.app_version = "0.3.0".into();
    state.shell.system_version = "macos aarch64".into();
    TcaStore::with_reducer(
        state,
        root_reducer(),
        Deps::test()
            .with_clients(clients)
            .with_test_clock()
            .with_host(std::sync::Arc::new(host.clone())),
    )
}

#[test]
fn case_mac_09_the_help_links_open_in_the_browser_with_the_help_tag() {
    let host = RecordingHost::new();
    let mut s = store("busy-20", &host);
    for item in [
        HelpItem::Help,
        HelpItem::ColimaDocs,
        HelpItem::ReportBug,
        HelpItem::RequestFeature,
    ] {
        s.send(RootAction::Shell(ShellAction::HelpTapped(item)), |_| {});
    }
    s.finish();
    let opened = host.opened();
    assert_eq!(opened.len(), 4);
    assert!(opened[0].contains("utm_campaign=help"));
    assert_eq!(opened[1], desk_state::about::COLIMA_DOCS);
    assert!(opened[2].contains("labels=bug"));
    assert!(opened[3].contains("labels=enhancement"));
}

#[test]
fn case_mac_10_show_logs_asks_the_host_for_the_log_folder() {
    let host = RecordingHost::new();
    let mut s = store("busy-20", &host);
    s.send(
        RootAction::Shell(ShellAction::HelpTapped(HelpItem::ShowLogs)),
        |_| {},
    );
    s.finish();
    assert_eq!(host.requests(), vec![HostRequest::ShowLogs]);
}

#[test]
fn case_mac_11_copy_diagnostics_copies_versions_and_machines_and_says_so() {
    let host = RecordingHost::new();
    let mut s = store("busy-20", &host);
    s.send(
        RootAction::Shell(ShellAction::HelpTapped(HelpItem::CopyDiagnostics)),
        |_| {},
    );
    s.receive_where(
        |a| matches!(a, RootAction::Shell(ShellAction::DiagnosticsReady(_))),
        |s| s.shell.toast = Some(COPIED.into()),
    );
    s.advance(Duration::from_secs(TOAST_SECONDS));
    s.receive(RootAction::Shell(ShellAction::DismissToast), |s| {
        s.shell.toast = None
    });
    s.finish();
    let copied = host.copied();
    assert_eq!(copied.len(), 1);
    let text = &copied[0];
    assert!(
        text.starts_with("Colima Desk 0.3.0\nmacos aarch64\nColima "),
        "{text}"
    );
    assert!(text.contains("\nMachine default: running, "), "{text}");
    assert!(
        !text.contains("/Users") && !text.contains("/home"),
        "{text}"
    );
}
