//! `desk_state`: app state as one-way data flow, no GPUI (decision D-052; the pattern is in `docs/state-conventions.md`).
//!
//! * One **state** struct and one **action** enum per page, in `src/<page>.rs`.
//! * A pure `reduce(&mut State, Action) -> Vec<Effect<Action>>`: it never touches a process, a socket, a file or the clock.
//! * An [`Effect`] says what the app must do (call a client trait, open a stream); the app runs it and sends the answer back as an
//!   action. Tests run effects against `desk_fakes` with [`testing::TestStore`].
//! * Shared pieces: [`effect`], [`select`] (selection and sort), [`app`] (the app-wide state) and [`testing`].
//!
//! Page jobs add their code to their own file; this file never changes (every page is declared below).

pub mod app;
pub mod binding;
pub mod compose;
pub mod deps;
pub mod effect;
pub mod host;
pub mod select;
pub mod shared;
pub mod store;
pub mod testing;

pub mod about;
pub mod commands;
pub mod connections;
pub mod containers;
pub mod containers_tabs;
pub mod first_run;
pub mod fleet;
pub mod help;
pub mod images;
pub mod install;
pub mod jobs;
pub mod kube;
pub mod kube_more;
pub mod machines;
pub mod manager;
pub mod menubar;
pub mod migrate;
pub mod monitor;
pub mod networks;
pub mod overview;
pub mod permissions;
pub mod pods;
pub mod services;
pub mod settings;
pub mod shell;
pub mod sign_in;
pub mod volumes;

pub use app::{AppAction, AppState, Page};
pub use binding::{BindingAction, BindingReducer};
pub use compose::{
    report_issue, AlertButton, AlertState, ButtonRole, CasePath, Empty, IdAction, Identified,
    PresentationAction, Presents, Reduce, Reducer, ReducerExt, Scope,
};
pub use deps::{
    Clock, ConstantDate, DateClient, Dep, Deps, IncrementingUuid, NavigationRequest, Navigator,
    RandomUuid, SystemClock, SystemDate, TestClock, Uuid, UuidClient,
};
pub use effect::{CancelId, Effect, Sender};
pub use host::{DetachedHost, FnHost, HostClient, HostRequest, RecordingHost, Reply};
pub use jobs::{Job, JobId, JobKind, JobPage, JobPhase, Jobs, JobsAction, JobsState};
pub use select::{Selection, Sort, SortDir};
pub use shared::Shared;
pub use store::{Engine, Spawn, Store, Subscription, ThreadSpawn};
pub use testing::{Exhaustivity, TcaStore};
