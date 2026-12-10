// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Activity Monitor view: state, sort, streams and Stop live in `desk_state::monitor`.
//!
//! KIT-SWAP: the rows are drawn here with plain rows; the kit's table (`castle_kit::table`) replaces them in the fix round.
//! KIT-SWAP: the round buttons sit in a row at the top of the page; the shell's toolbar slot (`env.toolbar.set_actions`) takes them over.

use crate::runtime::EffectRunner;
use crate::settings::ui;
use crate::PageEnv;
use castle_kit::{
    charts::{format, Series, StatsCard},
    compact_menu, icon, motion, scroll_area, sheet_host,
    test_id::TestIdExt as _,
    text_style, toolbar_icon_button, CompactItem, EmptyState, Sheet, SheetButton, SheetRole,
    SheetWidth, Theme, ThemeExt as _, Tone,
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
use std::time::Duration;

use super::fixtures;

type PickFn = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The page's clock sleeps on GPUI's executor, so a test that parks the app sees the poll and the chart tick as its own tasks
/// (the system clock's timer thread would make a headless test non-deterministic).
struct GpuiClock {
    executor: gpui::BackgroundExecutor,
    start: std::time::Instant,
}

impl GpuiClock {
    fn new(cx: &App) -> Self {
        Self {
            executor: cx.background_executor().clone(),
            start: std::time::Instant::now(),
        }
    }
}

impl desk_state::deps::Clock for GpuiClock {
    fn now(&self) -> Duration {
        self.start.elapsed()
    }
    fn sleep(&self, duration: Duration) -> desk_state::effect::BoxFuture<()> {
        let timer = self.executor.timer(duration);
        Box::pin(timer)
    }
}

pub struct MonitorView {
    state: MonitorState,
    runner: EffectRunner<A>,
    scroll: ScrollHandle,
    focus: FocusHandle,
    freq_open: bool,
    other_running: Option<&'static str>,
    /// A picture draws fixed state and runs nothing.
    fixed: bool,
}

impl MonitorView {
    pub fn new(env: &PageEnv, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            state: MonitorState::new(desk_state::Shared::new(env.target.clone())),
            runner: EffectRunner::with_deps(
                desk_state::Deps::live(env.clients.clone())
                    .with_clock(Arc::new(GpuiClock::new(cx))),
            ),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            freq_open: env.state.as_deref() == Some("frequency-menu"),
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
            self.engine_off(&this, &theme, off)
        } else {
            match &st.phase {
                Phase::Loading => ui::loading("monitor.loading", "Loading machines", &theme),
                Phase::Failed(e) => ui::error_screen(
                    "monitor.error",
                    "Can't read the machines",
                    &e.message,
                    e.recovery.as_deref(),
                    send(&this, A::RetryTapped),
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
        let controls = self.controls(&this, &theme, window, cx);
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(ui::page_bg(&theme))
            .track_focus(&self.focus)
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
            .child(controls)
            .child(div().flex_1().min_h_0().child(body));
        if let Some(t) = &self.state.toast {
            root = root.child(ui::toast_overlay(t, &theme));
        }
        if self.freq_open {
            root = root.child(self.frequency_menu(&this, &theme));
        }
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
            .text("Activity Monitor")
    }
}

fn stop_sheet(p: &StopTarget, this: &Entity<MonitorView>) -> AnyElement {
    let (t1, t2) = (this.clone(), this.clone());
    Sheet::new("monitor.stop-dialog", p.title(), SheetWidth::Alert)
        .message(p.message())
        .buttons(vec![
            SheetButton::new("Stop", SheetRole::Danger, move |_, _, cx| {
                t1.update(cx, |s, cx| s.dispatch(A::StopConfirmed, cx))
            })
            .test_id("monitor.stop-confirm"),
            SheetButton::new("Cancel", SheetRole::Cancel, move |_, _, cx| {
                t2.update(cx, |s, cx| s.dispatch(A::StopCancelled, cx))
            })
            .test_id("monitor.stop-cancel"),
        ])
        .into_any_element()
}

impl MonitorView {
    // ---- the controls row -----------------------------------------------------------------------------------------------------

    fn controls(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let speed = motion(cx).speed;
        let button = |id: &'static str,
                      name: &'static str,
                      on: bool,
                      enabled: bool,
                      action: Option<A>,
                      window: &mut Window,
                      cx: &mut App| {
            let b = toolbar_icon_button(id, name, on, speed, theme, window, cx);
            let this = this.clone();
            let b = match (enabled, action) {
                (true, Some(a)) => {
                    b.on_click(move |_, _, cx| this.update(cx, |s, cx| s.dispatch(a.clone(), cx)))
                }
                _ => b.opacity(0.4),
            };
            b.test_id(id).enabled(enabled).into_any_element()
        };
        let open = button(
            "monitor.open",
            "arrow-up-right",
            false,
            st.open_request().is_some(),
            Some(A::OpenTapped),
            window,
            cx,
        );
        let refresh = button(
            "monitor.refresh",
            "refresh-cw",
            false,
            true,
            Some(A::RefreshTapped),
            window,
            cx,
        );
        let pause = button(
            "monitor.pause",
            if st.paused { "play" } else { "pause" },
            st.paused,
            true,
            Some(A::PauseToggled),
            window,
            cx,
        );
        let freq = {
            let t = this.clone();
            toolbar_icon_button(
                "monitor.frequency",
                "clock",
                self.freq_open,
                speed,
                theme,
                window,
                cx,
            )
            .on_click(move |_, _, cx| {
                t.update(cx, |s, cx| {
                    s.freq_open = !s.freq_open;
                    cx.notify()
                })
            })
            .test_id("monitor.frequency")
            .text(st.frequency.title())
            .into_any_element()
        };
        let stop = button(
            "monitor.stop",
            "circle-x",
            false,
            st.stop_target().is_some() && st.stopping.is_none(),
            Some(A::StopTapped),
            window,
            cx,
        );
        let subtitle = st.subtitle().unwrap_or_default();
        div()
            .h(px(52.0))
            .flex_none()
            .px(px(metrics::size::PAGE_MARGIN))
            .flex()
            .items_center()
            .justify_between()
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .child(subtitle.clone())
                    .test_id("monitor.subtitle")
                    .text(subtitle),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(open)
                    .child(refresh)
                    .child(pause)
                    .child(freq)
                    .child(stop),
            )
            .into_any_element()
    }

    fn frequency_menu(&self, this: &Entity<Self>, theme: &Theme) -> AnyElement {
        let items: Vec<CompactItem> = Frequency::ALL
            .iter()
            .map(|f| CompactItem::new(f.title()).checked(*f == self.state.frequency))
            .collect();
        let t = this.clone();
        let on_pick: PickFn = Rc::new(move |ix, _, cx| {
            t.update(cx, |s, cx| {
                s.freq_open = false;
                s.dispatch(A::FrequencyChosen(Frequency::ALL[ix]), cx)
            })
        });
        let hover: PickFn = Rc::new(|_, _, _| {});
        div()
            .absolute()
            .top(px(48.0))
            .right(px(metrics::size::PAGE_MARGIN + 44.0))
            .child(compact_menu(
                "monitor.frequency-menu",
                &items,
                None,
                theme,
                on_pick,
                hover,
            ))
            .test_id("monitor.frequency-menu")
            .into_any_element()
    }

    // ---- the engine-off state ---------------------------------------------------------------------------------------------------

    fn engine_off(&self, this: &Entity<Self>, _theme: &Theme, off: EngineOff) -> AnyElement {
        let tap = |t: EngineOffTap| send(this, A::EngineOffTapped(t));
        let e = match &off {
            EngineOff::NoColima => EmptyState::new("monitor.engine-off", "Colima is not installed")
                .glyph("terminal")
                .message("Install Colima with your package manager, then check again. There is no activity to show yet.")
                .action("Check Again", tap(EngineOffTap::CheckAgain)),
            EngineOff::NoMachine => EmptyState::new("monitor.engine-off", "No Colima machine yet")
                .glyph("server")
                .message("Create the default machine and its activity shows up here.")
                .action("Create Default Machine", tap(EngineOffTap::CreateDefault)),
            EngineOff::Stopped { machine, .. } => {
                let e = EmptyState::new("monitor.engine-off", format!("{machine} is stopped"))
                    .glyph("server")
                    .message(match self.other_running {
                        Some(o) => format!("Start it to see its activity. {o} is running; open Machines to look at it."),
                        None => "Start it and its containers show up here.".to_string(),
                    });
                e.action(format!("Start {machine}"), tap(EngineOffTap::Start))
            }
            EngineOff::Starting { machine } => EmptyState::new("monitor.engine-off", format!("Starting {machine}…"))
                .glyph("server")
                .message("The activity shows up when Docker is ready."),
            EngineOff::Failed { machine } => EmptyState::new("monitor.engine-off", format!("{machine} didn't start"))
                .glyph("octagon-x")
                .message("Colima stopped before Docker was running.")
                .action("Try Again", tap(EngineOffTap::Start)),
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(e)
            .test_id("monitor.engine-off")
            .into_any_element()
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
        let limit = (t.memory_limit_bytes.max(1)) as f64;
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
            .fixed_top(100.0)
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
            .fixed_top(limit)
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
                cell = cell.child(icon(
                    if s.ascending {
                        "chevron-up"
                    } else {
                        "chevron-down"
                    },
                    9.0,
                    theme.color(&color::TEXT2),
                ));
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
            if row.is_colima { "server" } else { "plug" },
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
                    .child(icon(
                        if folded {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        11.0,
                        theme.color(&color::TEXT2),
                    ))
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
                    .child(icon(glyph, 14.0, theme.color(&color::TEXT2)))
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
