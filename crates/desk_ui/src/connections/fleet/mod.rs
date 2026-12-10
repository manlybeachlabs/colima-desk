// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Fleet actions on the Connections page (`docs/spec-connections.md`, scenarios `connections-S33` and on): selecting several
//! connections, the "Run on N connections" sheet, the progress sheet and the banners of favourites that went down or came back.
//!
//! * [`FleetHost`] keeps the feature's state and runs its effects; the page's view owns one and forwards what it needs
//!   (`fleet_dispatch`, `sync_fleet_rows`, the table's selection).
//! * `parts.rs` draws the selection bar, the banners, the checkbox of a row and the summary of a selection.
//! * `sheets.rs` draws the three overlays: Run on N connections, the question for a prod target and the progress sheet.
//! * `seed.rs` builds the named states for the pictures.
//!
//! Desktop notifications go through [`set_notifier`]: the app hands over the real one once at start; until then nothing is shown.

mod parts;
mod seed;
mod sheets;

pub(in crate::connections) use parts::{banners, selection_bar, selection_detail, with_check};
pub(in crate::connections) use sheets::overlay;

use super::view::ConnectionsView;
use crate::runtime::EffectRunner;
use crate::PageEnv;
use castle_kit::gpui_base::input::InputEvent;
use castle_kit::table::{ClickMods, TableRow};
use castle_kit::{new_single_line, FieldEditor};
use desk_model::TargetId;
use desk_model::{Notifier, NullNotifier};
use desk_state::binding;
use desk_state::connections::ConnectionsAction;
use desk_state::fleet::{ChooseAction, ChooseSheet, Delegate, FleetAction, FleetState};
use desk_state::{Deps, Reducer};
use gpui::{Context, SharedString, Subscription, Window};
use std::sync::{Arc, OnceLock};

pub use seed::state_for;

type A = FleetAction;

static NOTIFIER: OnceLock<Arc<dyn Notifier>> = OnceLock::new();

/// The app hands over the desktop notifier once, before the first window. Later calls are ignored. Without it the watch on favourites
/// still shows its banner and sends no notification.
pub fn set_notifier(notifier: Arc<dyn Notifier>) {
    let _ = NOTIFIER.set(notifier);
}

fn deps_for(env: &PageEnv) -> Deps {
    let notifier = NOTIFIER
        .get()
        .cloned()
        .unwrap_or_else(|| Arc::new(NullNotifier));
    Deps::live(env.clients.clone()).with_notifier(notifier)
}

pub struct FleetHost {
    pub(super) state: FleetState,
    runner: EffectRunner<A>,
    reducer: Arc<dyn Reducer<State = FleetState, Action = A>>,
    pub(super) reference: FieldEditor,
    pub(super) names: FieldEditor,
    pub(super) label: FieldEditor,
}

impl FleetHost {
    /// The host of a page view. `seeded` is a named state of the pictures; the watch starts only when there is none.
    pub(super) fn new(
        env: &PageEnv,
        seeded: Option<FleetState>,
        window: &mut Window,
        cx: &mut Context<ConnectionsView>,
        subs: &mut Vec<Subscription>,
    ) -> Self {
        let reference = new_single_line("nginx:1.27", window, cx);
        let names = new_single_line("web, db", window, cx);
        let label = new_single_line("tier=front", window, cx);
        let mut watch = |editor: &FieldEditor, make: fn(String) -> A, window: &mut Window| {
            let watched = editor.clone();
            if let Some(entity) = editor.single_state() {
                subs.push(cx.subscribe_in(
                    entity,
                    window,
                    move |this: &mut ConnectionsView, _, event: &InputEvent, _, cx| {
                        if matches!(event, InputEvent::Change) {
                            let text = watched.value(cx);
                            this.fleet_dispatch(make(text), cx);
                        }
                    },
                ));
            }
        };
        watch(
            &reference,
            |t| A::choose(ChooseAction::Binding(binding!(ChooseSheet, reference, t))),
            window,
        );
        watch(
            &names,
            |t| A::choose(ChooseAction::Binding(binding!(ChooseSheet, names, t))),
            window,
        );
        watch(
            &label,
            |t| A::choose(ChooseAction::Binding(binding!(ChooseSheet, label, t))),
            window,
        );
        let mut host = Self {
            state: FleetState::default(),
            runner: EffectRunner::with_deps(deps_for(env)),
            reducer: Arc::new(desk_state::fleet::reducer()),
            reference,
            names,
            label,
        };
        if let Some(state) = seeded {
            host.state = state;
        }
        host
    }
}

impl ConnectionsView {
    /// Sends an action to the fleet feature and carries out its effects. A finished run asks the page to read its list again.
    pub(super) fn fleet_dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        let reload = matches!(&action, A::Delegate(Delegate::RunFinished));
        let reducer = self.fleet.reducer.clone();
        let effect = reducer.reduce(&mut self.fleet.state, action);
        self.fleet
            .runner
            .run_effect(effect, cx, |this, action, cx| {
                this.fleet_dispatch(action, cx)
            });
        if reload {
            self.dispatch(ConnectionsAction::Load, cx);
        }
        self.sync_selection_to_table(cx);
        self.sync_table(cx);
        cx.notify();
    }

    /// The list's rows as the table keys them (the name of a connection), in sections.
    pub(super) fn table_rows(&self) -> Vec<TableRow> {
        self.state
            .sections()
            .into_iter()
            .flat_map(|(title, rows)| {
                rows.into_iter()
                    .map(move |r| TableRow::new(r.connection.name.clone()).group(title.clone()))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// While selecting, the table shows the fleet's ticks (a checkbox, Select All and Done change them from outside the table).
    fn sync_selection_to_table(&mut self, cx: &mut Context<Self>) {
        if !self.fleet.state.selecting {
            return;
        }
        let rows = self.table_rows();
        let want: Vec<SharedString> = self
            .fleet
            .state
            .selected
            .iter()
            .filter_map(|id| self.state.rows.iter().find(|r| &r.connection.id() == id))
            .map(|r| SharedString::from(r.connection.name.clone()))
            .collect();
        let table = self.table.clone();
        let have = table.read(cx).selection().keys_in(&rows);
        if have.len() == want.len() && want.iter().all(|k| have.contains(k)) {
            return;
        }
        table.update(cx, |t, cx| {
            t.clear_selection(cx);
            for (i, key) in want.iter().enumerate() {
                if i == 0 {
                    t.select(key, cx);
                } else {
                    t.click_row(
                        key,
                        ClickMods {
                            toggle: true,
                            ..Default::default()
                        },
                        &rows,
                        cx,
                    );
                }
            }
        });
    }

    /// The table's selection changed. Returns true when the fleet took it (two or more rows, or the checkbox column shows).
    pub(super) fn fleet_takes_table_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let rows = self.table_rows();
        let keys = self.table.read(cx).selection().keys_in(&rows);
        if keys.len() < 2 && !self.fleet.state.selecting {
            return false;
        }
        let ids: Vec<TargetId> = keys
            .iter()
            .filter_map(|k| self.state.rows.iter().find(|r| r.connection.name == **k))
            .map(|r| r.connection.id())
            .collect();
        let same = ids.len() == self.fleet.state.selected.len()
            && ids.iter().all(|i| self.fleet.state.selected.contains(i));
        if !same {
            self.fleet_dispatch(A::SelectionSet(ids), cx);
        }
        true
    }

    /// The page's list changed: the fleet reads the same rows (names, tags, favourites for the sheets and the selection).
    pub(super) fn sync_fleet_rows(&mut self, cx: &mut Context<Self>) {
        if self.fleet.state.rows != self.state.rows {
            let rows = self.state.rows.clone();
            self.fleet_dispatch(A::RowsRefreshed(rows), cx);
        }
    }

    /// "Run on N connections": the sheet opens with empty fields.
    pub(super) fn open_run(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_fleet_fields(window, cx);
        self.fleet_dispatch(A::RunOnPressed, cx);
    }

    /// A seeded sheet shows the words it was seeded with.
    pub(super) fn fill_fleet_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sheet) = self.fleet.state.choose.as_ref() {
            let (r, n, l) = (
                sheet.reference.clone(),
                sheet.names.clone(),
                sheet.label.clone(),
            );
            self.fleet.reference.set_value(&r, window, cx);
            self.fleet.names.set_value(&n, window, cx);
            self.fleet.label.set_value(&l, window, cx);
        }
    }

    /// The text fields of the Run sheet start empty each time it opens.
    pub(super) fn clear_fleet_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for f in [
            self.fleet.reference.clone(),
            self.fleet.names.clone(),
            self.fleet.label.clone(),
        ] {
            f.set_value("", window, cx);
        }
    }
}
