// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Activity Monitor view: state, sort, streams and Stop live in `desk_state::monitor`.
//!
//! KIT-SWAP: the rows are drawn here with plain rows; the kit's table (`castle_kit::table`) replaces them in the fix round.
//! The round buttons and the count go to the window's toolbar (`env.toolbar.set_toolbar`, `set_subtitle`); the page draws no row of its own.

use crate::runtime::EffectRunner;
use crate::settings::ui;
use crate::PageEnv;
use castle_kit::TipExt as _;
use castle_kit::{
    charts::{format, Series, StatsCard},
    compact_menu, icon,
    popover::Popover,
    scroll_area, sheet_host,
    test_id::TestIdExt as _,
    text_style,
    toolbar::{ToolbarItem, ToolbarSpec},
    CompactItem, EmptyState, Sheet, SheetButton, SheetRole, SheetWidth, Theme, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::monitor::{
    self, Column, ContainerRow, EngineOff, EngineOffTap, Figures, Frequency, MonitorAction as A,
    MonitorState, Phase, StopTarget, TargetRow, Totals, HISTORY_SECONDS,
};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, FocusHandle, IntoElement, KeyDownEvent,
    Render, ScrollHandle, Window,
};
use std::rc::Rc;
use std::sync::Arc;

use super::fixtures;
use ui::GpuiClock;

type PickFn = Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub struct MonitorView {
    state: MonitorState,
    runner: EffectRunner<A>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    freq_open: bool,
    toolbar: crate::shell::ToolbarSlots,
    other_running: Option<&'static str>,
    /// A picture draws fixed state and runs nothing.
    fixed: bool,
}

impl MonitorView {
    pub fn new(env: &PageEnv, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            state: MonitorState::new(env.target_handle.clone()),
            runner: EffectRunner::with_deps(
                desk_state::Deps::live(env.clients.clone())
                    .with_clock(Arc::new(GpuiClock::new(cx))),
            ),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            freq_open: env.state.as_deref() == Some("frequency-menu"),
            toolbar: env.toolbar.clone(),
            other_running: None,
            fixed: false,
        };
        match env
            .state
            .as_deref()
            .and_then(|n| fixtures::named(n).map(|s| (n, s)))
        {
            Some((name, state)) => {
                this.state = state;
                this.other_running = fixtures::other_running(name);
                this.fixed = true;
            }
            None => this.dispatch(A::OnAppear, cx),
        }
        this
    }

    fn dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        let effects = monitor::reduce(&mut self.state, action);
        self.runner
            .run(effects, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }
}

/// The page goes away (the shell drops its view on every switch): the OnDisappear of the reducer, which cancels the poll, the chart
/// clock, the target watch and the streams. A view cannot send an action while it is dropped, so the runner stops them itself.
impl Drop for MonitorView {
    fn drop(&mut self) {
        self.runner.cancel_all();
    }
}

type Press = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static>;

fn send(this: &Entity<MonitorView>, action: A) -> Press {
    let this = this.clone();
    Box::new(move |_, _, cx| this.update(cx, |s, cx| s.dispatch(action.clone(), cx)))
}

const NAME_MIN: f32 = 200.0;

fn col_width(c: Column) -> Option<f32> {
    match c {
        Column::Name => None,
        Column::Cpu => Some(76.0),
        Column::Memory => Some(100.0),
        Column::Network => Some(96.0),
        Column::Disk => Some(96.0),
    }
}

fn cpu_text(v: f64) -> String {
    format!("{}%", (v * 10.0).round() / 10.0)
}
fn speed_text(v: f64) -> String {
    if v < 1.0 {
        "0 KB/s".into()
    } else {
        format::speed(v)
    }
}

impl Render for MonitorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let this = cx.entity();
        let st = &self.state;
        let body: AnyElement = if let Some(off) = st.engine_off() {
            self.engine_off(&this, off, window, cx)
        } else {
            match &st.phase {
                Phase::Loading => ui::loading("monitor.loading", "Loading machines", &theme),
                Phase::Failed(e) => ui::error_screen(
                    "monitor.error",
                    "Can't read the machines",
                    &e.message,
                    e.recovery.as_deref(),
                    send(&this, A::RetryTapped),
                    window,
                    cx,
                ),
                Phase::Loaded if st.targets.is_empty() => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        EmptyState::new("monitor.empty", "Nothing is running")
                            .glyph("chart-line")
                            .message("Start a machine and its containers show up here."),
                    )
                    .test_id("monitor.empty")
                    .into_any_element(),
                Phase::Loaded => self.table(&this, &theme, window, cx),
            }
        };
        self.controls(&this, cx);
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(ui::page_bg(&theme))
            // A Tab stop: Up, Down and Return work in the list after Tab, not only after a click (finding H7).
            .track_focus(&self.focus.clone().tab_stop(true))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                let k = ev.keystroke.key.as_str();
                let m = &ev.keystroke.modifiers;
                match k {
                    "up" => this.dispatch(A::MoveSelection(-1), cx),
                    "down" => this.dispatch(A::MoveSelection(1), cx),
                    "enter" if this.state.selection.is_some() => this.dispatch(A::OpenTapped, cx),
                    "p" if m.alt && (m.platform || m.control) => this.dispatch(A::PauseToggled, cx),
                    "r" if m.alt && (m.platform || m.control) => {
                        this.dispatch(A::RefreshTapped, cx)
                    }
                    "o" if m.alt && (m.platform || m.control) => this.dispatch(A::OpenTapped, cx),
                    _ => {}
                }
            }))
            .child(div().flex_1().min_h_0().child(body))
            .child(castle_kit::focus_edge(
                "monitor-page-edge",
                self.focus.is_focused(window) && castle_kit::keyboard_navigation::is_navigating(cx),
                0.0,
                &theme,
                window,
                cx,
            ));
        if let Some(t) = &self.state.toast {
            root = root.child(ui::toast_overlay(t, &theme));
        }
        root = root.children(self.frequency_menu(&this, &theme, window, cx));
        let pending = self.state.pending_stop.clone();
        let t2 = this.clone();
        let host = sheet_host(
            "monitor.stop-host",
            pending,
            &theme,
            window,
            cx,
            move |p, _, _| stop_sheet(p, &t2),
        );
        root.children(host)
            .test_id("page.monitor")
            .focus(&self.focus)
            .text("Activity Monitor")
    }
}

/// "Stop work?": the kit alert Containers' delete question is (left-aligned, Cancel and the red action side by side), finding N11.
fn stop_sheet(p: &StopTarget, this: &Entity<MonitorView>) -> AnyElement {
    let (t1, t2) = (this.clone(), this.clone());
    Sheet::new("monitor.stop-dialog", p.title(), SheetWidth::Alert)
        .message(p.message())
        .left_aligned(true)
        .layout(castle_kit::sheet::SheetButtonLayout::Row)
        .buttons(vec![
            SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                t2.update(cx, |s, cx| s.dispatch(A::StopCancelled, cx))
            })
            .test_id("monitor.stop-cancel"),
            SheetButton::new("Stop", SheetRole::Danger, move |_, _, cx| {
                t1.update(cx, |s, cx| s.dispatch(A::StopConfirmed, cx))
            })
            .test_id("monitor.stop-confirm"),
        ])
        .into_any_element()
}

impl MonitorView {
    // ---- the controls row -----------------------------------------------------------------------------------------------------

    /// The round buttons and the subtitle go to the window's toolbar (`env.toolbar`); the page draws no row of its own.
    fn controls(&self, this: &Entity<Self>, cx: &mut App) {
        let st = &self.state;
        let item = |id: &'static str,
                    name: &'static str,
                    label: String,
                    on: bool,
                    enabled: bool,
                    action: A| {
            let this = this.clone();
            ToolbarItem::icon(id, name, label, move |_, _, cx| {
                this.update(cx, |s, cx| s.dispatch(action.clone(), cx))
            })
            .on(on)
            .enabled(enabled)
        };
        let freq = {
            let t = this.clone();
            ToolbarItem::icon(
                "monitor.frequency",
                // Swift: `ToolbarMenuLabel("clock.arrow.circlepath")`.
                "clock:clock.arrow.circlepath",
                st.frequency.title().to_string(),
                move |_, _, cx| {
                    // A press on the button closed the open menu already; the click that follows must not open it again.
                    if castle_kit::popover::closed_by_press_just_now("monitor.frequency-pop") {
                        return;
                    }
                    t.update(cx, |s, cx| {
                        s.freq_open = !s.freq_open;
                        cx.notify()
                    })
                },
            )
            .on(self.freq_open)
        };
        let bar = ToolbarSpec::new()
            .lead_item(item(
                "monitor.refresh",
                "refresh-cw",
                "Refresh".into(),
                false,
                true,
                A::RefreshTapped,
            ))
            .lead_item(item(
                "monitor.pause",
                // Swift `MonitorView.controls`: `play.fill` / `pause.fill`.
                if st.paused {
                    "play:play.fill"
                } else {
                    "pause:pause.fill"
                },
                if st.paused { "Resume" } else { "Pause" }.into(),
                st.paused,
                true,
                A::PauseToggled,
            ))
            .lead_item(freq)
            .lead_item(item(
                "monitor.stop",
                // Swift: `xmark.circle` (the id's own is the filled one).
                "circle-x:xmark.circle",
                "Stop".into(),
                false,
                st.stop_target().is_some() && st.stopping.is_none(),
                A::StopTapped,
            ))
            .lead_item(item(
                "monitor.open",
                // Swift: `arrow.up.forward.app`.
                "square-arrow-out-up-right:arrow.up.forward.app",
                "Open".into(),
                false,
                st.open_request().is_some(),
                A::OpenTapped,
            ));
        self.toolbar.set_toolbar("monitor", bar, cx);
        self.toolbar.set_subtitle(st.subtitle(), cx);
    }

    /// The frequency menu: the kit's popover and compact menu, so the keyboard goes into it when it opens (Down and Up move, Return or a
    /// row's letter picks, Escape closes and gives the keyboard back to the button).
    fn frequency_menu(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let items: Vec<CompactItem> = Frequency::ALL
            .iter()
            .map(|f| CompactItem::new(f.title()).checked(*f == self.state.frequency))
            .collect();
        let (t, close) = (this.clone(), this.clone());
        let on_pick: PickFn = Rc::new(move |ix, _, cx| {
            t.update(cx, |s, cx| {
                s.freq_open = false;
                s.dispatch(A::FrequencyChosen(Frequency::ALL[ix]), cx)
            })
        });
        let menu = compact_menu(
            "monitor.frequency-menu",
            &items,
            None,
            theme,
            on_pick,
            Rc::new(|_, _, _| {}),
            window,
            cx,
        )
        .test_id("monitor.frequency-menu");
        let popover = Popover::new("monitor.frequency-pop", self.freq_open)
            .padding(0.0)
            .on_close(move |_, _, cx| {
                close.update(cx, |s, cx| {
                    s.freq_open = false;
                    cx.notify()
                })
            })
            .content(menu)
            .build(theme, window, cx)?;
        // A zero-size anchor where the button's menu hangs (just under the toolbar, from the button's left edge).
        Some(
            div()
                .absolute()
                .top(px(-2.0))
                .left(px(castle_kit::list_detail::list_width() + 4.0 + 2.0 * 48.0))
                .w(px(0.0))
                .h(px(0.0))
                .child(popover)
                .into_any_element(),
        )
    }

    // ---- the engine-off state ---------------------------------------------------------------------------------------------------

    /// Nothing runs: the app's one full-page screen (`crate::screens`), the same words, icon and button order as Containers and Images.
    fn engine_off(
        &self,
        this: &Entity<Self>,
        off: EngineOff,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        use crate::screens::{self, Go};
        let id = "monitor.engine-off";
        let sc = match &off {
            EngineOff::NoColima => screens::no_colima(id),
            EngineOff::NoMachine => screens::no_machine(id),
            EngineOff::Stopped { machine, .. } => screens::stopped(
                id,
                machine,
                &match self.other_running {
                    Some(o) => format!("Start it to see its activity. {o} is running; open Machines to look at it."),
                    None => "Start it and its containers show up here.".to_string(),
                },
            ),
            EngineOff::Starting { machine } => screens::starting(id, machine),
            EngineOff::Failed { machine } => screens::start_failed(id, machine),
        };
        screens::draw(sc, "monitor.engine-off", window, cx, &|g| {
            let tap = match g {
                Go::Start | Go::Restart => EngineOffTap::Start,
                Go::Machines if matches!(off, EngineOff::NoMachine) => EngineOffTap::CreateDefault,
                Go::Machines => EngineOffTap::Machines,
                Go::CheckAgain | Go::Reload => EngineOffTap::CheckAgain,
                Go::New
                | Go::Copy(_)
                | Go::Nothing
                | Go::InstallColima
                | Go::SwitchHost
                | Go::EnableKubernetes
                | Go::ShowPods
                | Go::AddCluster => return Rc::new(|_, _, _| {}),
            };
            let click = send(this, A::EngineOffTapped(tap));
            Rc::new(move |e, w, a| click(e, w, a))
        })
    }

    // ---- the table --------------------------------------------------------------------------------------------------------------

    fn table(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let mut rows = div().w_full().flex().flex_col();
        for row in st.rows() {
            rows = rows.child(self.machine_rows(this, theme, &row));
        }
        if st.running_count() == 0 {
            rows = rows.child(
                div()
                    .px(px(metrics::size::PAGE_MARGIN))
                    .py(px(metrics::S12))
                    .child(ui::quiet_note(
                        "Nothing is running. Start a machine and its containers show up here.",
                        theme,
                    ))
                    .test_id("monitor.all-stopped"),
            );
        }
        let sep = || {
            div()
                .w_full()
                .h(px(metrics::size::HAIRLINE))
                .flex_none()
                .bg(theme.color(&color::SEP))
        };
        let bg = ui::page_bg(theme);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.charts(theme, window, cx))
            .child(self.header(this, theme))
            .child(sep())
            .child(div().flex_1().min_h_0().child(scroll_area(
                "monitor.scroll",
                &self.scroll,
                Some(bg),
                [rows.into_any_element()],
            )))
            .child(sep())
            .child(self.totals(theme, &st.totals()))
            .into_any_element()
    }

    /// Live charts of the totals: CPU, memory, network and disk over the last two minutes.
    fn charts(&self, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
        let _ = window;
        let st = &self.state;
        let now = st.history.last().map(|p| p.at).unwrap_or(0.0);
        let make = |name: &str, f: &dyn Fn(&monitor::HistoryPoint) -> f64| {
            let mut s = Series::new(name.to_string(), Tone::Accent, HISTORY_SECONDS);
            for p in &st.history {
                s.push(p.at, f(p));
            }
            s
        };
        let t = st.totals();
        let cpu = make("CPU", &|p| p.cpu);
        let mem = make("Memory", &|p| p.memory_bytes as f64);
        let net = make("Network", &|p| p.network);
        let disk = make("Disk", &|p| p.disk);
        let tops = st.chart_tops();
        let cards = [
            StatsCard::new(
                "monitor",
                "cpu",
                "CPU",
                cpu_text(t.cpu),
                HISTORY_SECONDS,
                cx,
            )
            .series(&cpu)
            .fixed_top(tops.cpu)
            .now(now)
            .axis_label(format::percent)
            .build(),
            StatsCard::new(
                "monitor",
                "memory",
                "Memory",
                format::memory_in_use(t.memory_bytes),
                HISTORY_SECONDS,
                cx,
            )
            .series(&mem)
            .fixed_top(tops.memory_bytes as f64)
            .now(now)
            .axis_label(|v| format::memory_in_use(v as i64))
            .build(),
            StatsCard::new(
                "monitor",
                "network",
                "Network",
                speed_text(t.network_bytes_per_second),
                HISTORY_SECONDS,
                cx,
            )
            .series(&net)
            .now(now)
            .axis_label(|v| {
                if v <= 0.0 {
                    "0 KB/s".to_string()
                } else {
                    format::speed(v)
                }
            })
            .build(),
            StatsCard::new(
                "monitor",
                "disk",
                "Disk",
                speed_text(t.disk_bytes_per_second),
                HISTORY_SECONDS,
                cx,
            )
            .series(&disk)
            .now(now)
            .axis_label(|v| {
                if v <= 0.0 {
                    "0 KB/s".to_string()
                } else {
                    format::speed(v)
                }
            })
            .build(),
        ];
        let mut row = div()
            .w_full()
            .flex_none()
            .flex()
            .gap(px(metrics::S12))
            .px(px(metrics::size::PAGE_MARGIN))
            .pb(px(metrics::S12));
        for c in cards {
            row = row.child(div().flex_1().min_w_0().child(c));
        }
        let _ = theme;
        row.test_id("monitor.charts").into_any_element()
    }

    fn header(&self, this: &Entity<Self>, theme: &Theme) -> AnyElement {
        let mut row = div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .px(px(metrics::size::PAGE_MARGIN))
            .py(px(metrics::S8));
        for c in Column::ALL {
            let sorted = self.state.sort.filter(|s| s.column == c);
            let t = this.clone();
            let id = format!("monitor.header-{}", c.id());
            let mut cell = div()
                .id(id.clone())
                .flex()
                .items_center()
                .gap(px(3.0))
                .cursor_pointer()
                .when(c == Column::Name, |d| d.flex_1().min_w(px(NAME_MIN)))
                .when(c != Column::Name, |d| d.justify_end())
                .child(
                    text_style(div(), TextStyle::CaptionSemibold)
                        .text_color(theme.color(if sorted.is_some() {
                            &color::TEXT
                        } else {
                            &color::TEXT2
                        }))
                        .child(c.title()),
                );
            if let Some(w) = col_width(c) {
                cell = cell.w(px(w));
            }
            if let Some(s) = sorted {
                // Swift: `.font(.system(size: CastleScale.caption - 2, weight: .bold))`.
                cell = cell.child(
                    icon(
                        if s.ascending {
                            "chevron-up"
                        } else {
                            "chevron-down"
                        },
                        9.0,
                        theme.color(&color::TEXT2),
                    )
                    .point(9.0)
                    .weight(castle_kit::symbols::Weight::Bold),
                );
            }
            row = row.child(
                cell.on_click(move |_, _, cx| {
                    t.update(cx, |s, cx| s.dispatch(A::HeaderTapped(c), cx))
                })
                .test_id(id)
                .text(c.title()),
            );
        }
        row.into_any_element()
    }

    fn machine_rows(&self, this: &Entity<Self>, theme: &Theme, row: &TargetRow) -> AnyElement {
        let folded = self.state.folded.contains(&row.id);
        let mut col = div().w_full().flex().flex_col();
        col = col.child(self.figure_row(
            this,
            theme,
            monitor::machine_row_id(&row.id),
            format!("machine-{}", row.name),
            &row.name,
            0,
            // Swift draws `server.rack` for every machine row.
            if row.is_colima {
                "server"
            } else {
                "plug:server.rack"
            },
            row.figures,
            !row.running(),
            (!row.containers.is_empty()).then_some(folded),
            Some(row.id.clone()),
        ));
        if !folded {
            for c in &row.containers {
                col = col.child(self.container_row(this, theme, row, c));
            }
        }
        col.into_any_element()
    }

    fn container_row(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        row: &TargetRow,
        c: &ContainerRow,
    ) -> AnyElement {
        self.figure_row(
            this,
            theme,
            monitor::container_row_id(&row.id, &c.id),
            format!(
                "container-{}-{}",
                row.name,
                c.id.chars().take(12).collect::<String>()
            ),
            &c.name,
            1,
            "box",
            Some(c.figures),
            false,
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn figure_row(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        id: String,
        suffix: String,
        name: &str,
        indent: usize,
        glyph: &'static str,
        figures: Option<Figures>,
        quiet: bool,
        chevron: Option<bool>,
        fold: Option<desk_model::TargetId>,
    ) -> AnyElement {
        let selected = self.state.selection.as_deref() == Some(id.as_str());
        let ink = if quiet { &color::TEXT3 } else { &color::TEXT };
        let fig = |c: Column, text: Option<String>| {
            let mut d = div()
                .flex()
                .justify_end()
                .w(px(col_width(c).unwrap_or(80.0)));
            let none = text.is_none();
            d = d.child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(if none { &color::TEXT3 } else { ink }))
                    .whitespace_nowrap()
                    .child(text.unwrap_or_else(|| "–".into())),
            );
            d
        };
        let t = this.clone();
        let row_id = id.clone();
        let fold_btn: AnyElement = match (chevron, fold) {
            (Some(folded), Some(target)) => {
                let t = this.clone();
                div()
                    .id(format!(
                        "monitor.fold-{}",
                        suffix.trim_start_matches("machine-")
                    ))
                    .w(px(16.0))
                    .h(px(20.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        t.update(cx, |s, cx| s.dispatch(A::FoldToggled(target.clone()), cx))
                    })
                    .tip(if folded { "Expand" } else { "Collapse" })
                    // Swift `FigureRow`: chevron.right / chevron.down at caption 11 semibold.
                    .child(
                        icon(
                            if folded {
                                "chevron-right"
                            } else {
                                "chevron-down"
                            },
                            11.0,
                            theme.color(&color::TEXT2),
                        )
                        .point(11.0)
                        .weight(castle_kit::symbols::Weight::Semibold),
                    )
                    .test_id(format!(
                        "monitor.fold-{}",
                        suffix.trim_start_matches("machine-")
                    ))
                    .into_any_element()
            }
            _ => div().w(px(16.0)).h(px(20.0)).into_any_element(),
        };
        div()
            .id(format!("monitor.row-{suffix}"))
            .w_full()
            .min_h(px(32.0))
            .flex()
            .items_center()
            .px(px(metrics::size::PAGE_MARGIN))
            .cursor_pointer()
            .relative()
            .when(selected, |d| d.bg(theme.color(&color::ROW_SELECTED)))
            .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
            .on_click(move |ev, _, cx| {
                let id = row_id.clone();
                let double = ev.click_count() >= 2;
                t.update(cx, |s, cx| {
                    s.dispatch(A::RowSelected(Some(id)), cx);
                    if double {
                        s.dispatch(A::OpenTapped, cx)
                    }
                })
            })
            .child(div().w(px(indent as f32 * 24.0)).flex_none())
            .child(fold_btn)
            .child(
                div()
                    .flex_1()
                    .min_w(px(NAME_MIN))
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    // Swift `FigureRow`: `.font(.system(size: CastleScale.body))` in an 18 pt frame.
                    .child(
                        icon(glyph, 14.0, theme.color(&color::TEXT2))
                            .point(13.0)
                            .weight(castle_kit::symbols::Weight::Regular),
                    )
                    .child(
                        div().min_w_0().overflow_hidden().child(
                            text_style(
                                div(),
                                if indent == 0 {
                                    TextStyle::BodyMedium
                                } else {
                                    TextStyle::Body
                                },
                            )
                            .text_color(theme.color(ink))
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(name.to_string()),
                        ),
                    ),
            )
            .child(fig(Column::Cpu, figures.map(|f| cpu_text(f.cpu))))
            .child(fig(
                Column::Memory,
                figures.map(|f| format::memory_in_use(f.memory_bytes)),
            ))
            .child(fig(
                Column::Network,
                figures.map(|f| speed_text(f.network_bytes_per_second)),
            ))
            .child(fig(
                Column::Disk,
                figures.map(|f| speed_text(f.disk_bytes_per_second)),
            ))
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(3.0))
                        .bg(theme.color(&color::ACCENT)),
                )
            })
            .test_id(format!("monitor.row-{suffix}"))
            .text(name.to_string())
            .into_any_element()
    }

    fn totals(&self, theme: &Theme, t: &Totals) -> AnyElement {
        let item = |title: &str, value: String| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT3))
                        .child(title.to_string()),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT))
                        .child(value),
                )
        };
        let mem = if t.memory_limit_bytes > 0 {
            format!(
                "{} of {}",
                format::memory_in_use(t.memory_bytes),
                format::memory_in_use(t.memory_limit_bytes)
            )
        } else {
            format::memory_in_use(t.memory_bytes)
        };
        div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(metrics::S16))
            .px(px(metrics::size::PAGE_MARGIN))
            .py(px(metrics::S8))
            .child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .text_color(theme.color(&color::TEXT2))
                    .child("Total"),
            )
            .child(div().flex_1())
            .child(item("CPU", cpu_text(t.cpu)))
            .child(item("Memory", mem))
            .child(item("Network", speed_text(t.network_bytes_per_second)))
            .child(item("Disk", speed_text(t.disk_bytes_per_second)))
            .test_id("monitor.totals")
            .into_any_element()
    }
}
