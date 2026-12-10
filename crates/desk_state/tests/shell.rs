//! The shell's cases (docs/test-cases-shell.md CASE-SHELL-60..67, docs/test-cases-targets.md CASE-TGT-01..06), on the fake worlds.

use desk_model::*;
use desk_state::shell::{
    self, dot_of, reachability_words, DotTone, ShellAction, ShellPage, ShellState, TargetGroup,
    TargetsLoad,
};
use desk_state::testing::TestStore;

fn store(world: &str) -> TestStore<ShellState, ShellAction> {
    let mut s = TestStore::new(
        ShellState::default(),
        shell::reduce,
        desk_fakes::World::load(world).unwrap().clients(),
    );
    s.send(ShellAction::Load);
    s
}

fn ssh() -> TargetId {
    TargetId::new("docker/ssh://deploy@prod-1")
}

#[test]
fn case_shell_60_the_connections_group_has_a_row_per_host_and_cluster() {
    let s = store("remote");
    let names: Vec<_> = s
        .state
        .connection_rows()
        .map(|t| t.connection.name.as_str())
        .collect();
    assert!(!names.is_empty());
    for t in s.state.connection_rows() {
        assert_ne!(TargetGroup::of(&t.connection.kind), TargetGroup::Machine);
    }
    // Every row has a dot and words; an unreachable one says why.
    let down = s
        .state
        .connection_rows()
        .find(|t| {
            !t.reachability.is_reachable() && !matches!(t.reachability, Reachability::Connecting)
        })
        .expect("the remote world has an unreachable target");
    assert_eq!(dot_of(down), DotTone::Orange);
    assert!(!reachability_words(down).is_empty());
    // The machines are not rows of the Connections group.
    assert!(s.state.in_group(TargetGroup::Machine).count() >= 1);
}

#[test]
fn case_shell_61_digits_reach_every_page_and_ctrl_comma_is_settings() {
    let mut expect = vec![
        "containers",
        "volumes",
        "images",
        "networks",
        "pods",
        "services",
        "machines",
        "connections",
        "monitor",
    ];
    for (i, id) in expect.drain(..).enumerate() {
        assert_eq!(ShellPage::for_digit(i as u8 + 1).unwrap().id(), id);
    }
    assert_eq!(ShellPage::for_digit(0), Some(ShellPage::Commands));
    assert_eq!(ShellPage::for_digit(10), None);
    let mut s = store("busy-20");
    s.send(ShellAction::ShowPage(ShellPage::Settings));
    assert_eq!(s.state.page, ShellPage::Settings);
    for p in ShellPage::NUMBERED {
        assert_eq!(ShellPage::from_id(p.id()), Some(p));
    }
}

#[test]
fn case_shell_62_the_chip_names_the_target_and_opens_a_menu_of_three_groups() {
    let mut s = store("remote");
    assert_eq!(s.state.selected_name(), Some("default"));
    assert!(!s.state.chip_open);
    s.send(ShellAction::ToggleChip);
    assert!(s.state.chip_open);
    let groups: Vec<_> = TargetGroup::ALL
        .into_iter()
        .filter(|g| s.state.in_group(*g).count() > 0)
        .collect();
    assert_eq!(
        groups,
        [
            TargetGroup::Machine,
            TargetGroup::Host,
            TargetGroup::Cluster
        ]
    );
    s.send(ShellAction::CloseChip);
    assert!(!s.state.chip_open);
}

#[test]
fn case_shell_63_switching_the_chip_changes_the_target_every_page_reads() {
    let mut s = store("remote");
    assert_eq!(s.state.target, Some(TargetId::colima("default")));
    s.send(ShellAction::ToggleChip);
    s.send(ShellAction::SelectTarget(ssh()));
    // `target` is the one field every page reads (PageEnv::target is built from it).
    assert_eq!(s.state.target, Some(ssh()));
    assert_eq!(s.state.selected_name(), Some("prod-1"));
    assert!(!s.state.chip_open, "the menu closes on a choice");
    assert_eq!(s.state.toast.as_deref(), Some("Showing prod-1"));
    // The same choice again changes nothing and says nothing new.
    let seq = s.state.toast_seq;
    s.send(ShellAction::SelectTarget(ssh()));
    assert_eq!(s.state.toast_seq, seq);
    // An id that is not a target is ignored.
    s.send(ShellAction::SelectTarget(TargetId::new(
        "docker/ssh://nope",
    )));
    assert_eq!(s.state.target, Some(ssh()));
    // A cluster gives the Docker page way to Pods; a host gives Pods way back to Containers.
    s.send(ShellAction::SelectTarget(TargetId::new("kube/kind-dev")));
    assert_eq!(s.state.page, ShellPage::Pods);
    s.send(ShellAction::SelectTarget(ssh()));
    assert_eq!(s.state.page, ShellPage::Containers);
}

#[test]
fn case_shell_64_loading_failing_and_empty_target_lists_have_a_state() {
    let st = ShellState::default();
    assert_eq!(st.load, TargetsLoad::Loading);
    assert_eq!(st.selected_name(), None);
    // A failed list keeps its error and Try Again loads again.
    let mut st = ShellState::default();
    let e = DeskError::colima_not_installed();
    shell::reduce(&mut st, ShellAction::Loaded(Err(e.clone())));
    assert_eq!(st.load, TargetsLoad::Failed(e));
    let effects = shell::reduce(&mut st, ShellAction::Load);
    assert_eq!(st.load, TargetsLoad::Loading);
    assert_eq!(effects.len(), 1);
    // No target at all: the chip does not open.
    let mut st = ShellState::default();
    shell::reduce(&mut st, ShellAction::Loaded(Ok(vec![])));
    shell::reduce(&mut st, ShellAction::ToggleChip);
    assert!(!st.chip_open);
    assert_eq!(st.target, None);
}

#[test]
fn case_shell_65_a_connection_row_chooses_the_target_and_its_start_page() {
    let mut s = store("remote");
    s.send(ShellAction::OpenTarget(TargetId::new("kube/kind-dev")));
    assert_eq!(s.state.target, Some(TargetId::new("kube/kind-dev")));
    assert_eq!(s.state.page, ShellPage::Pods);
    s.send(ShellAction::OpenTarget(ssh()));
    assert_eq!(s.state.page, ShellPage::Containers);
}

#[test]
fn case_shell_66_the_sidebar_folds_and_comes_back_and_dims_what_the_target_cannot_show() {
    let mut s = store("remote");
    assert!(s.state.sidebar_open);
    s.send(ShellAction::ToggleSidebar);
    assert!(!s.state.sidebar_open);
    s.send(ShellAction::ToggleSidebar);
    assert!(s.state.sidebar_open);
    assert!(!s.state.page_dimmed(ShellPage::Containers));
    assert!(s.state.page_dimmed(ShellPage::Pods) || s.state.capabilities().unwrap().kubernetes);
    s.send(ShellAction::SelectTarget(ssh()));
    assert!(
        s.state.page_dimmed(ShellPage::Machines),
        "a host has no machine life cycle"
    );
    assert!(s.state.page_dimmed(ShellPage::Pods));
    assert!(!s.state.page_dimmed(ShellPage::Settings));
}

#[test]
fn case_shell_67_a_toast_goes_after_its_time_and_a_new_one_replaces_it() {
    let mut s = store("remote");
    s.send(ShellAction::SelectTarget(ssh()));
    let first = s.state.toast_seq;
    s.send(ShellAction::SelectTarget(TargetId::colima("default")));
    assert_eq!(s.state.toast.as_deref(), Some("Showing default"));
    // The first toast's timer fires late: the second stays.
    s.send(ShellAction::DismissToast(first));
    assert!(s.state.toast.is_some());
    s.send(ShellAction::DismissToast(s.state.toast_seq));
    assert_eq!(s.state.toast, None);
}

#[test]
fn case_tgt_01_the_window_opens_on_default_when_it_answers_else_the_first_that_does() {
    assert_eq!(
        store("busy-20").state.target,
        Some(TargetId::colima("default"))
    );
    let s = store("all-stopped");
    assert!(
        s.state.target.is_some(),
        "with every machine stopped the first target is chosen"
    );
    assert_eq!(store("empty").state.load, TargetsLoad::Loaded);
}

#[test]
fn case_tgt_02_a_target_chosen_before_stays_chosen_when_the_list_loads_again() {
    let mut s = store("remote");
    s.send(ShellAction::SelectTarget(ssh()));
    s.send(ShellAction::Load);
    assert_eq!(s.state.target, Some(ssh()));
}

#[test]
fn case_tgt_03_an_unreachable_target_says_why_in_words() {
    let s = store("remote");
    let words: Vec<_> = s
        .state
        .targets
        .iter()
        .filter(|t| matches!(t.reachability, Reachability::Unreachable { .. }))
        .map(reachability_words)
        .collect();
    assert!(!words.is_empty());
    for w in words {
        assert!(!w.is_empty() && !w.contains("::"), "{w}");
    }
}

#[test]
fn case_tgt_04_the_error_world_leaves_a_state_the_shell_can_draw() {
    let s = store("error");
    // Either the list failed (Try Again) or it loaded with something to show; never an empty, silent state.
    assert!(matches!(
        s.state.load,
        TargetsLoad::Failed(_) | TargetsLoad::Loaded
    ));
}

#[test]
fn case_tgt_05_a_page_is_available_by_what_the_target_can_do() {
    let host = Capabilities::for_kind(&TargetKind::Docker {
        endpoint: DockerEndpoint::parse("ssh://prod-1").unwrap(),
    });
    assert!(ShellPage::Containers.available(&host));
    assert!(!ShellPage::Machines.available(&host));
    assert!(!ShellPage::Pods.available(&host));
    let kube = Capabilities::for_kind(&TargetKind::Kube {
        kubeconfig: DEFAULT_KUBECONFIG.into(),
        context: "x".into(),
        namespace: None,
    });
    assert!(ShellPage::Pods.available(&kube) && !ShellPage::Containers.available(&kube));
}

#[test]
fn case_tgt_06_the_ids_of_pages_round_trip() {
    for p in ShellPage::NUMBERED {
        assert_eq!(ShellPage::from_id(p.id()), Some(p));
    }
    assert_eq!(ShellPage::from_id("first_run"), Some(ShellPage::FirstRun));
    assert_eq!(ShellPage::from_id("nope"), None);
}
