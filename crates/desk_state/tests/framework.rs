//! Tests of the shared state pieces, run against the fake worlds. Case ids are in `docs/test-cases-fakes.md`.

use desk_model::*;
use desk_state::app::{self, AppAction, AppState, Page};
use desk_state::testing::TestStore;
use desk_state::{Effect, Selection, Sort, SortDir};

fn store(world: &str) -> TestStore<AppState, AppAction> {
    TestStore::new(
        AppState::default(),
        app::reduce,
        desk_fakes::World::load(world).unwrap().clients(),
    )
}

#[test]
fn case_state_01_load_runs_the_effect_and_selects_the_first_reachable_target() {
    let mut s = store("remote");
    s.send(AppAction::Load);
    assert_eq!(s.ran, ["load targets"]);
    assert_eq!(s.state.targets.len(), 9);
    assert_eq!(s.state.target, Some(TargetId::colima("default")));
    assert_eq!(s.state.selected().unwrap().connection.name, "default");
}

#[test]
fn case_state_02_a_page_the_target_cannot_show_gives_way() {
    let mut s = store("remote");
    s.send(AppAction::Load);
    s.send(AppAction::ShowPage(Page::Machines));
    assert_eq!(s.state.page, Page::Machines);
    s.send(AppAction::SelectTarget(TargetId::new(
        "docker/ssh://deploy@prod-1",
    )));
    assert_eq!(
        s.state.page,
        Page::Containers,
        "a remote host has no machine life cycle"
    );
    s.send(AppAction::SelectTarget(TargetId::new("kube/kind-dev")));
    assert_eq!(s.state.page, Page::Kubernetes);
    s.send(AppAction::SelectTarget(TargetId::new("nowhere")));
    assert_eq!(
        s.state.target,
        Some(TargetId::new("kube/kind-dev")),
        "an unknown target is ignored"
    );
}

#[test]
fn case_state_03_a_failed_load_keeps_the_error_for_the_shell() {
    let mut s = store("error");
    s.send(AppAction::Load);
    assert_eq!(
        s.state.error.as_ref().unwrap().code,
        ErrorCode::CommandFailed
    );
    assert!(s.state.targets.is_empty());
}

#[test]
fn case_state_04_page_ids_round_trip() {
    for p in Page::ALL {
        assert_eq!(Page::from_id(p.id()), Some(p));
    }
    assert_eq!(Page::from_id("nope"), None);
}

#[test]
fn case_state_05_selection_click_toggle_range_and_refresh() {
    let order: Vec<u32> = (1..=6).collect();
    let mut s = Selection::default();
    s.select_only(2);
    assert_eq!(s.single(), Some(&2));
    s.toggle(4);
    assert_eq!(s.ids(), [2, 4]);
    assert!(s.single().is_none());
    s.extend_to(6, &order);
    assert_eq!(s.ids(), [4, 5, 6], "a range from the anchor");
    s.retain_existing(&[5, 6]);
    assert_eq!(s.ids(), [5, 6]);
    s.select_all(&order);
    assert_eq!(s.len(), 6);
    s.clear();
    assert!(s.is_empty());
}

#[test]
fn case_state_06_sort_clicks_flip_and_apply_stably() {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Col {
        Name,
        Size,
    }
    let mut rows = vec![("b", 2), ("a", 2), ("c", 1)];
    let mut sort = Sort::new(Col::Size);
    sort.apply(&mut rows, |k, a, b| match k {
        Col::Name => a.0.cmp(b.0),
        Col::Size => a.1.cmp(&b.1),
    });
    assert_eq!(
        rows,
        [("c", 1), ("b", 2), ("a", 2)],
        "equal rows keep their order"
    );
    sort.click(Col::Size);
    assert_eq!(sort.dir, SortDir::Descending);
    sort.click(Col::Name);
    assert_eq!(
        (sort.dir, sort.key == Col::Name),
        (SortDir::Ascending, true)
    );
}

#[test]
fn case_state_07_effect_streams_are_read_with_pump_and_cancelled() {
    #[derive(Debug, PartialEq)]
    enum A {
        Open,
        Line(String),
        Stop,
    }
    fn reduce(lines: &mut Vec<String>, a: A) -> Vec<Effect<A>> {
        match a {
            A::Open => vec![Effect::stream("logs", |c| async move {
                let rx = c
                    .logs
                    .container(
                        &TargetId::colima("default"),
                        "shop-web-1",
                        LogOptions {
                            tail: Some(3),
                            follow: false,
                            since: None,
                            timestamps: true,
                        },
                    )
                    .await
                    .unwrap();
                let (tx, out) = async_channel::unbounded();
                while let Ok(Ok(l)) = rx.recv().await {
                    tx.send(A::Line(l.text)).await.unwrap();
                }
                out
            })],
            A::Line(t) => {
                lines.push(t);
                vec![]
            }
            A::Stop => vec![Effect::cancel("logs")],
        }
    }
    let mut s = TestStore::new(
        Vec::new(),
        reduce,
        desk_fakes::World::load("busy-20").unwrap().clients(),
    );
    s.send(A::Open);
    assert_eq!(s.open_streams(), ["logs"]);
    assert_eq!(s.pump("logs", 10), 3);
    assert_eq!(s.state.len(), 3);
    s.send(A::Stop);
    assert!(s.open_streams().is_empty());
    let effects = s.send_no_run(A::Open);
    assert_eq!(effects[0].name(), "logs");
}

#[test]
fn case_state_08_effect_map_wraps_the_actions_of_a_child_page() {
    let e: Effect<u32> = Effect::run_one("one", |_| async { 7 });
    let mapped = e.map(|n| format!("n={n}"));
    let clients = desk_fakes::World::load("empty").unwrap().clients();
    let Effect::Run { run, .. } = mapped else {
        panic!("a run effect")
    };
    assert_eq!(futures_lite::future::block_on(run(clients)), ["n=7"]);
}
