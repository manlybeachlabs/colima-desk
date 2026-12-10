//! Tests of the TCA pieces themselves: the exhaustive test store and its failure messages, cancellation, debounce and throttle on the
//! test clock, composition (Scope, if_let, for_each, Presents), shared state, bindings, the real `Store`. Case ids are in
//! `docs/test-cases-state.md`.

use desk_state::deps::{ConstantDate, IncrementingUuid};
use desk_state::{
    binding, case_path, BindingAction, BindingReducer, Deps, Effect, Exhaustivity, IdAction,
    Identified, PresentationAction, Presents, Reduce, Reducer, ReducerExt, Scope, Shared, Store,
    TcaStore, ThreadSpawn,
};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

// ---- a small feature: a counter with a timer, a search that debounces ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Default)]
struct Counter {
    count: i32,
    log: Vec<String>,
    name: String,
}

#[derive(Clone, Debug, PartialEq)]
enum CounterAction {
    Increment,
    StartTimer,
    StopTimer,
    Tick,
    Query(String),
    Searched(String),
    Fire,
    Fired(u32),
    Binding(BindingAction<Counter>),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum Id {
    Timer,
    Search,
    Throttle,
}

fn counter(state: &mut Counter, action: CounterAction) -> Effect<CounterAction> {
    match action {
        CounterAction::Increment => {
            state.count += 1;
            Effect::none()
        }
        CounterAction::StartTimer => Effect::run_with("timer", |deps, send| async move {
            loop {
                deps.clock.sleep(Duration::from_secs(1)).await;
                send.send(CounterAction::Tick);
            }
        })
        .cancellable(Id::Timer, true),
        CounterAction::StopTimer => Effect::cancel(Id::Timer),
        CounterAction::Tick => {
            state.count += 1;
            Effect::none()
        }
        CounterAction::Query(q) => Effect::run_with("search", move |_, send| async move {
            send.send(CounterAction::Searched(q));
        })
        .debounce(Id::Search, Duration::from_millis(300)),
        CounterAction::Searched(q) => {
            state.log.push(q);
            Effect::none()
        }
        CounterAction::Fire => {
            let n = state.count as u32;
            state.count += 1;
            Effect::run_with("fire", move |_, send| async move {
                send.send(CounterAction::Fired(n))
            })
            .throttle(Id::Throttle, Duration::from_secs(1), true)
        }
        CounterAction::Fired(n) => {
            state.log.push(format!("fired {n}"));
            Effect::none()
        }
        CounterAction::Binding(b) => {
            b.apply(state);
            Effect::none()
        }
    }
}

fn clock_deps() -> Deps {
    Deps::test().with_test_clock()
}

fn counter_store() -> TcaStore<Counter, CounterAction> {
    TcaStore::new(Counter::default(), counter, clock_deps())
}

// ---- the exhaustive store and its messages -------------------------------------------------------------------------------------------

#[test]
fn case_tca_10_send_asserts_the_state_change() {
    let mut store = counter_store();
    store.send(CounterAction::Increment, |s| s.count = 1);
    store.finish();
}

#[test]
#[should_panic(expected = "does not match the expectation")]
fn case_tca_11_a_wrong_expectation_fails_with_a_diff() {
    let mut store = counter_store();
    store.send(CounterAction::Increment, |s| s.count = 2); // planted: the real count is 1
}

#[test]
#[should_panic(expected = "not handled")]
fn case_tca_12_an_unreceived_action_fails() {
    let mut store = counter_store();
    store.send(CounterAction::StartTimer, |_| {});
    store.advance(Duration::from_secs(1)); // a Tick is now queued and nobody receives it
    store.skip_in_flight();
    store.finish();
}

#[test]
#[should_panic(expected = "still running")]
fn case_tca_13_an_effect_still_running_fails() {
    let mut store = counter_store();
    store.send(CounterAction::StartTimer, |_| {});
    store.finish();
}

#[test]
fn case_tca_14_skip_in_flight_and_skip_received_are_the_ways_out() {
    let mut store = counter_store();
    store.send(CounterAction::StartTimer, |_| {});
    store.advance(Duration::from_secs(3));
    store.skip_received();
    assert_eq!(store.state().count, 3);
    store.skip_in_flight();
    store.finish();
}

#[test]
fn case_tca_15_exhaustivity_off_allows_unasserted_changes_and_actions() {
    let mut store = counter_store();
    store.exhaustivity(Exhaustivity::Off);
    store.send(CounterAction::StartTimer, |_| {});
    store.advance(Duration::from_secs(3));
    store.receive(CounterAction::Tick, |_| {}); // skips the earlier ticks (and processes them)
    assert!(store.state().count >= 1);
}

#[test]
fn case_tca_16_a_timer_ticks_once_per_interval_and_cancel_stops_it() {
    let mut store = counter_store();
    store.send(CounterAction::StartTimer, |_| {});
    store.advance(Duration::from_secs(2));
    store.receive(CounterAction::Tick, |s| s.count = 1);
    store.receive(CounterAction::Tick, |s| s.count = 2);
    store.send(CounterAction::StopTimer, |_| {});
    store.advance(Duration::from_secs(5));
    store.finish();
}

#[test]
fn case_tca_17_cancel_in_flight_keeps_the_latest_run_only() {
    let mut store = counter_store();
    store.send(CounterAction::StartTimer, |_| {});
    store.send(CounterAction::StartTimer, |_| {}); // replaces the first
    store.advance(Duration::from_secs(1));
    store.receive(CounterAction::Tick, |s| s.count = 1);
    store.skip_in_flight();
}

#[test]
fn case_tca_18_debounce_runs_the_last_query_after_the_quiet_time() {
    let mut store = counter_store();
    store.send(CounterAction::Query("d".into()), |_| {});
    store.advance(Duration::from_millis(200));
    store.send(CounterAction::Query("do".into()), |_| {});
    store.advance(Duration::from_millis(200));
    assert!(store.state().log.is_empty());
    store.advance(Duration::from_millis(100));
    store.receive(CounterAction::Searched("do".into()), |s| {
        s.log.push("do".into())
    });
    store.finish();
}

#[test]
fn case_tca_19_throttle_runs_the_first_at_once_and_the_latest_at_the_end() {
    let mut store = counter_store();
    store.send(CounterAction::Fire, |s| s.count = 1);
    store.receive(CounterAction::Fired(0), |s| s.log.push("fired 0".into()));
    store.send(CounterAction::Fire, |s| s.count = 2); // inside the second: waits
    store.send(CounterAction::Fire, |s| s.count = 3); // replaces the waiting one
    store.advance(Duration::from_secs(1));
    store.receive(CounterAction::Fired(2), |s| s.log.push("fired 2".into()));
    store.finish();
}

#[test]
#[should_panic(expected = "dependency `clock` was used in a test but never set")]
fn case_tca_20_an_unset_dependency_fails_loudly() {
    let mut store = TcaStore::new(Counter::default(), counter, Deps::test());
    store.send(CounterAction::StartTimer, |_| {});
}

#[test]
fn case_tca_21_test_dependencies_are_overridable() {
    let deps = Deps::test()
        .with_uuid(Arc::new(IncrementingUuid::new()))
        .with_date(Arc::new(ConstantDate(SystemTime::UNIX_EPOCH)));
    assert_eq!(
        deps.uuid.make().to_string(),
        "00000000-0000-0000-0000-000000000000"
    );
    assert_eq!(
        deps.uuid.make().to_string(),
        "00000000-0000-0000-0000-000000000001"
    );
    assert_eq!(deps.date.now(), SystemTime::UNIX_EPOCH);
}

// ---- composition ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
struct Row {
    id: u32,
    ticks: u32,
}
impl Identified for Row {
    type Id = u32;
    fn id(&self) -> u32 {
        self.id
    }
}
#[derive(Clone, Debug, PartialEq)]
enum RowAction {
    Start,
    Tick,
}
fn row(state: &mut Row, action: RowAction) -> Effect<RowAction> {
    match action {
        RowAction::Start => Effect::run_with("row timer", |deps, send| async move {
            loop {
                deps.clock.sleep(Duration::from_secs(1)).await;
                send.send(RowAction::Tick);
            }
        }),
        RowAction::Tick => {
            state.ticks += 1;
            Effect::none()
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Sheet {
    seconds: u32,
}
#[derive(Clone, Debug, PartialEq)]
enum SheetAction {
    Start,
    Tick,
}
fn sheet(state: &mut Sheet, action: SheetAction) -> Effect<SheetAction> {
    match action {
        SheetAction::Start => Effect::run_with("sheet timer", |deps, send| async move {
            loop {
                deps.clock.sleep(Duration::from_secs(1)).await;
                send.send(SheetAction::Tick);
            }
        }),
        SheetAction::Tick => {
            state.seconds += 1;
            Effect::none()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
struct Parent {
    rows: Vec<Row>,
    detail: Option<Row>,
    sheet: Presents<Sheet>,
}
#[derive(Clone, Debug, PartialEq)]
enum ParentAction {
    Row(IdAction<u32, RowAction>),
    Detail(RowAction),
    Sheet(PresentationAction<SheetAction>),
    Remove(u32),
    CloseDetail,
    OpenSheet,
    CloseSheet,
}

fn parent_reducer() -> impl Reducer<State = Parent, Action = ParentAction> {
    Reduce::new(|state: &mut Parent, action: ParentAction| {
        match action {
            ParentAction::Remove(id) => state.rows.retain(|r| r.id != id),
            ParentAction::CloseDetail => state.detail = None,
            ParentAction::OpenSheet => state.sheet.present(Sheet { seconds: 0 }),
            ParentAction::CloseSheet => state.sheet.dismiss(),
            _ => {}
        }
        Effect::none()
    })
    .for_each(
        |s| &mut s.rows,
        case_path!(ParentAction::Row),
        Reduce::new(row),
    )
    .if_let(
        |s| &mut s.detail,
        case_path!(ParentAction::Detail),
        Reduce::new(row),
    )
    .presents(
        |s| &mut s.sheet,
        case_path!(ParentAction::Sheet),
        Reduce::new(sheet),
    )
}

fn parent_store(state: Parent) -> TcaStore<Parent, ParentAction> {
    TcaStore::with_reducer(state, parent_reducer(), clock_deps())
}

#[test]
fn case_tca_22_for_each_routes_to_the_row_and_removal_cancels_its_effects() {
    let rows = vec![Row { id: 1, ticks: 0 }, Row { id: 2, ticks: 0 }];
    let mut store = parent_store(Parent {
        rows,
        ..Default::default()
    });
    store.send(
        ParentAction::Row(IdAction {
            id: 2,
            action: RowAction::Start,
        }),
        |_| {},
    );
    store.advance(Duration::from_secs(1));
    store.receive(
        ParentAction::Row(IdAction {
            id: 2,
            action: RowAction::Tick,
        }),
        |s| s.rows[1].ticks = 1,
    );
    store.send(ParentAction::Remove(2), |s| s.rows.truncate(1));
    store.advance(Duration::from_secs(3));
    store.finish(); // the removed row's timer was cancelled: nothing queued, nothing running
}

#[test]
fn case_tca_23_if_let_routes_to_the_child_and_nil_cancels_its_effects() {
    let mut store = parent_store(Parent {
        detail: Some(Row { id: 9, ticks: 0 }),
        ..Default::default()
    });
    store.send(ParentAction::Detail(RowAction::Start), |_| {});
    store.advance(Duration::from_secs(1));
    store.receive(ParentAction::Detail(RowAction::Tick), |s| {
        s.detail.as_mut().unwrap().ticks = 1
    });
    store.send(ParentAction::CloseDetail, |s| s.detail = None);
    store.advance(Duration::from_secs(2));
    store.finish();
}

#[test]
#[should_panic(expected = "child state is None")]
fn case_tca_24_a_child_action_for_a_missing_child_is_reported() {
    let mut store = parent_store(Parent::default());
    store.send(ParentAction::Detail(RowAction::Tick), |_| {});
}

#[test]
fn case_tca_25_dismissing_a_presented_child_cancels_its_effects() {
    let mut store = parent_store(Parent::default());
    store.send(ParentAction::OpenSheet, |s| {
        s.sheet = Presents::some(Sheet { seconds: 0 })
    });
    store.send(
        ParentAction::Sheet(PresentationAction::Presented(SheetAction::Start)),
        |_| {},
    );
    store.advance(Duration::from_secs(1));
    store.receive(
        ParentAction::Sheet(PresentationAction::Presented(SheetAction::Tick)),
        |s| s.sheet.as_mut().unwrap().seconds = 1,
    );
    store.send(ParentAction::Sheet(PresentationAction::Dismiss), |s| {
        s.sheet = Presents::none()
    });
    store.advance(Duration::from_secs(5));
    store.finish();
}

#[test]
fn case_tca_26_the_parent_closing_a_sheet_cancels_it_too() {
    let mut store = parent_store(Parent::default());
    store.send(ParentAction::OpenSheet, |s| {
        s.sheet = Presents::some(Sheet { seconds: 0 })
    });
    store.send(
        ParentAction::Sheet(PresentationAction::Presented(SheetAction::Start)),
        |_| {},
    );
    store.send(ParentAction::CloseSheet, |s| s.sheet = Presents::none());
    store.advance(Duration::from_secs(5));
    store.finish();
}

#[test]
fn case_tca_27_scope_runs_the_child_reducer_on_part_of_the_state() {
    #[derive(Clone, Debug, PartialEq, Default)]
    struct Outer {
        inner: Counter,
    }
    #[derive(Clone, Debug, PartialEq)]
    enum OuterAction {
        Inner(CounterAction),
    }
    let reducer = Scope::new(
        |s: &mut Outer| &mut s.inner,
        case_path!(OuterAction::Inner),
        Reduce::new(counter),
    );
    let mut store = TcaStore::with_reducer(Outer::default(), reducer, clock_deps());
    store.send(OuterAction::Inner(CounterAction::Increment), |s| {
        s.inner.count = 1
    });
    store.finish();
}

// ---- shared state, bindings, the real store -----------------------------------------------------------------------------------------------

#[test]
fn case_tca_28_an_effect_observes_a_shared_value_written_elsewhere() {
    #[derive(Clone, Debug, PartialEq)]
    struct S {
        target: Shared<String>,
        seen: Vec<String>,
    }
    #[derive(Clone, Debug, PartialEq)]
    enum A {
        Watch,
        Changed(String),
    }
    let target = Shared::new("default".to_string());
    let t = target.clone();
    let mut store = TcaStore::new(
        S {
            target: target.clone(),
            seen: vec![],
        },
        |s: &mut S, a: A| match a {
            A::Watch => Effect::observe_shared("watch target", &s.target, A::Changed)
                .cancellable("watch", true),
            A::Changed(v) => {
                s.seen.push(v);
                Effect::none()
            }
        },
        Deps::test(),
    );
    store.send(A::Watch, |_| {});
    t.set("remote".into()); // the shell writes it
    store.receive(A::Changed("remote".into()), |s| {
        s.seen.push("remote".into())
    });
    store.send(A::Watch, |_| {}); // watching again replaces the first watcher
    store.skip_in_flight();
    store.finish();
}

#[test]
fn case_tca_29_a_binding_action_sets_a_field_and_compares_by_field_and_value() {
    let reducer = BindingReducer::new(|a: &CounterAction| match a {
        CounterAction::Binding(b) => Some(b),
        _ => None,
    });
    let mut store = TcaStore::with_reducer(Counter::default(), reducer, Deps::test());
    store.send(
        CounterAction::Binding(binding!(Counter, name, "web".to_string())),
        |s| s.name = "web".into(),
    );
    assert_eq!(
        binding!(Counter, name, "a".to_string()),
        binding!(Counter, name, "a".to_string())
    );
    assert_ne!(
        binding!(Counter, name, "a".to_string()),
        binding!(Counter, name, "b".to_string())
    );
    store.finish();
}

#[test]
fn case_tca_30_the_real_store_runs_effects_and_tells_subscribers() {
    let store = Store::from_fn(
        Counter::default(),
        counter,
        Deps::test().with_test_clock(),
        Arc::new(ThreadSpawn),
    );
    let (tx, rx) = std::sync::mpsc::channel();
    let _sub = store.subscribe(move || {
        let _ = tx.send(());
    });
    store.send(CounterAction::Query("x".into()));
    // The debounce waits on the test clock: advance it from here.
    let clock = store.deps().test_clock();
    for _ in 0..200 {
        if clock.sleepers() > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    clock.advance(Duration::from_millis(300));
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while store.with_state(|s| s.log.is_empty()) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(store.state().log, ["x"]);
    assert!(rx.try_recv().is_ok());
}
