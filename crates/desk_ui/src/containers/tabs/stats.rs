// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Stats tab (spec `docs/spec-containers-stats-files.md`, S40 to S49): four cards (CPU, Memory, Network, Disk I/O), each with its
//! current figure and a chart of the last two minutes. The reducer (`desk_state::containers_tabs::stats`) streams the readings and works
//! out the speeds; this view draws them with the kit's `StatsCard`.

use super::{Link, TabContext};
use castle_kit::charts::{format, indeterminate_meter, Series, StatsCard};
use castle_kit::empty_state::EmptyState;
use castle_kit::log_view::error_screen;
use castle_kit::scroll_area::scroll_area;
use castle_kit::test_id::TestIdExt as _;
use castle_kit::text_fit::fit_middle;
use castle_kit::{text_style, Button, ButtonRole, ThemeExt as _};
use castle_tokens::color::Tone;
use castle_tokens::{color, metrics, TextStyle};
use desk_model::ContainerStats;
use desk_state::containers_tabs::stats::{
    reduce, Phase, StatsAction, StatsPoint, StatsState, StatsTarget, WINDOW_SECONDS,
};
use desk_state::containers_tabs::{ActiveTab, TabsAction};
use gpui::{
    div, prelude::*, px, AnyElement, AnyView, App, Context, IntoElement, Render, ScrollHandle,
    Window,
};

pub fn view(ctx: TabContext, _window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| StatsTab::new(ctx, cx)).into()
}

/// The state is the page's (`ContainersState::tabs`): the readings stop when it goes (S48). This view keeps only its scroll.
struct StatsTab {
    link: Link,
    scroll: ScrollHandle,
}

/// The words of the figures, in one place so the cards, the spoken labels and the tests agree (Swift `StatsText`).
pub mod words {
    use super::*;

    pub fn cpu(percent: f64) -> String {
        format!("{} %", format::number(percent, 1))
    }
    pub fn memory(used: i64, limit: i64) -> String {
        if limit > 0 {
            format!(
                "{} of {}",
                format::memory_in_use(used),
                format::memory_in_use(limit)
            )
        } else {
            format::memory_in_use(used)
        }
    }
    /// Memory use as a share of the limit, 0 to 100.
    pub fn memory_share(used: i64, limit: i64) -> f64 {
        if limit > 0 {
            (used as f64 / limit as f64 * 100.0).min(100.0)
        } else {
            0.0
        }
    }
    pub fn speed(bytes_per_second: f64) -> String {
        if bytes_per_second < 1.0 {
            "0 KB/s".into()
        } else {
            format::speed(bytes_per_second)
        }
    }
    pub fn network(p: &StatsPoint) -> String {
        format!("↓ {}  ↑ {}", speed(p.receive_rate), speed(p.send_rate))
    }
    pub fn disk(p: &StatsPoint) -> String {
        format!("R {}  W {}", speed(p.read_rate), speed(p.write_rate))
    }
    pub fn members(count: usize) -> String {
        if count == 1 {
            "1 container summed".into()
        } else {
            format!("{count} containers summed")
        }
    }
    pub const WAITING: &str = "Waiting for the first reading";

    /// The quiet line in the header. A container that is not running says so once, in the empty state below, so the header says nothing
    /// then (review L-new 8: "Not running" and "This container is not running" under each other).
    pub fn subtitle(phase: &super::Phase, group: bool, members: usize) -> Option<String> {
        use super::Phase;
        Some(match phase {
            Phase::Paused => "Paused · last 2 minutes".to_string(),
            Phase::Live if group => format!("Last 2 minutes · {}", self::members(members)),
            Phase::Live => "Last 2 minutes".into(),
            Phase::Loading | Phase::Idle => WAITING.into(),
            Phase::NotRunning => return None,
            Phase::Failed(_) => "Could not read".into(),
        })
    }
    pub const NOT_RUNNING_TITLE: &str = "This container is not running";
    pub const NOT_RUNNING: &str = "Start it to see CPU, memory, network and disk activity.";
    pub const GROUP_NOT_RUNNING: &str =
        "Start a member to see the group's CPU, memory, network and disk activity.";

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn s46_a_container_that_is_not_running_says_so_once_not_in_the_header() {
            use super::super::Phase;
            assert_eq!(subtitle(&Phase::NotRunning, false, 0), None);
            assert_eq!(subtitle(&Phase::NotRunning, true, 3), None);
            assert_eq!(
                subtitle(&Phase::Live, true, 2).as_deref(),
                Some("Last 2 minutes · 2 containers summed")
            );
            assert_eq!(
                subtitle(&Phase::Idle, false, 0).as_deref(),
                Some(words::WAITING)
            );
        }

        #[test]
        fn s41_memory_is_in_mb_below_one_gb() {
            assert_eq!(memory(48 << 20, 8 << 30), "48 MB of 8 GB");
            assert_eq!(memory(1536 << 20, 8 << 30), "1.5 GB of 8 GB");
            assert_eq!(memory(300 << 20, 0), "300 MB");
        }

        #[test]
        fn s41_speeds_and_cpu() {
            assert_eq!(speed(0.0), "0 KB/s");
            assert_eq!(speed(2048.0), "2 KB/s");
            assert_eq!(cpu(3.25), "3.3 %");
            assert_eq!(members(1), "1 container summed");
            assert_eq!(members(20), "20 containers summed");
            assert_eq!(memory_share(1 << 29, 1 << 30), 50.0);
        }
    }
}

impl StatsTab {
    fn new(ctx: TabContext, cx: &mut Context<Self>) -> Self {
        let link = Link::new(&ctx);
        let tab = Self {
            link,
            scroll: ScrollHandle::new(),
        };
        tab.link.listen(cx, |_: &mut Self, a, cx| {
            if matches!(a, TabsAction::Stats(_)) {
                cx.notify();
            }
        });
        match tab.link.picture.clone() {
            Some(name) => super::later(cx, move |this: &mut Self, cx| this.draw_state(&name, cx)),
            None => tab
                .link
                .send_later(TabsAction::Stats(StatsAction::OnAppear), cx),
        }
        tab
    }

    fn send(&self, action: StatsAction, cx: &mut Context<Self>) {
        self.link.send(TabsAction::Stats(action), cx);
    }

    /// A picture: two minutes of invented readings (smooth, never flat), no stream.
    fn draw_state(&mut self, name: &str, cx: &mut Context<Self>) {
        let name = name.to_string();
        self.link.draw(
            move |t| {
                if let ActiveTab::Stats(state) = &mut t.tab {
                    draw(state, &name);
                }
            },
            cx,
        );
        cx.notify();
    }
}

/// A picture's state: two minutes of invented readings.
fn draw(state: &mut StatsState, name: &str) {
    {
        let id = match &state.target {
            StatsTarget::Container { id, .. } => id.clone(),
            StatsTarget::Group { .. } => String::new(),
        };
        let base = 1_795_000_000_i64;
        let reading = |t: i64| {
            let x = t as f64;
            ContainerStats {
                container_id: id.clone(),
                time: desk_model::Timestamp::from_timestamp(base + t, 0).unwrap(),
                cpu_percent: 22.0 + (x / 7.0).sin() * 12.0 + (x / 3.0).sin() * 4.0,
                memory_bytes: ((300.0 + (x / 11.0).sin() * 24.0 + x * 0.4) * 1_048_576.0) as i64,
                memory_limit_bytes: 8 << 30,
                network_rx_bytes: (x * 18_000.0 + (1.0 - (x / 9.0).cos()) * 90_000.0) as i64,
                network_tx_bytes: (x * 7_000.0 + (1.0 - (x / 13.0).cos()) * 40_000.0) as i64,
                block_read_bytes: (x * 52_000.0 + (1.0 - (x / 5.0).cos()) * 120_000.0) as i64,
                block_write_bytes: (x * 33_000.0 + (1.0 - (x / 7.0).cos()) * 210_000.0) as i64,
                pids: 6,
            }
        };
        match name {
            "stats-loading" => {
                let _ = reduce(state, StatsAction::OnAppear);
            }
            "stats-not-running" => {
                state.running = false;
                let _ = reduce(state, StatsAction::OnAppear);
            }
            "stats-error" => {
                let _ = reduce(state, StatsAction::OnAppear);
                let e = desk_model::DeskError::new(
                    desk_model::ErrorCode::CommandFailed,
                    "The engine stopped answering",
                )
                .with_recovery("Check that Docker is running");
                let _ = reduce(state, StatsAction::Failed(e));
            }
            _ => {
                if name == "stats-long-name" {
                    state.target = StatsTarget::Container {
                        id: id.clone(),
                        name: "shop-checkout-service-with-a-very-long-container-name-for-the-eu-west-region-1".into(),
                    };
                }
                let _ = reduce(state, StatsAction::OnAppear);
                for t in 0..=118 {
                    let _ = reduce(state, StatsAction::Readings(vec![reading(t)]));
                }
                if name == "stats-paused" {
                    let _ = reduce(state, StatsAction::TogglePause);
                }
            }
        }
    }
}

impl StatsTab {
    fn header(&self, s: &StatsState, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let subtitle = words::subtitle(&s.phase, s.target.is_group(), s.members);
        // The name is cut in the middle (S49): the room is what is left of the window beside the list and the button.
        let room = (f32::from(window.viewport_size().width) - 640.0).max(160.0);
        let title = fit_middle(window, s.target.title(), TextStyle::CalloutSemibold, room);
        let mut row = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(metrics::S8))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    // A container's name is in the pane's header above the tab bar: the tab says it once, for a group only.
                    .when(s.target.is_group(), |d| {
                        d.child(
                            text_style(div(), TextStyle::CalloutSemibold)
                                .text_color(theme.color(&color::TEXT))
                                .whitespace_nowrap()
                                .child(title.clone())
                                .test_id("containers-stats-title")
                                .text(s.target.title().to_string()),
                        )
                    })
                    .children(subtitle.map(|subtitle| {
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .truncate()
                            .child(subtitle.clone())
                            .test_id("containers-stats-subtitle")
                            .text(subtitle)
                    })),
            );
        if matches!(s.phase, Phase::Live | Phase::Loading | Phase::Paused) {
            let label = if s.phase == Phase::Paused {
                "Resume"
            } else {
                "Pause"
            };
            let view = cx.entity();
            row = row.child(
                Button::new("containers-stats-pause", ButtonRole::Secondary)
                    .label(label)
                    .on_click(move |_, _, cx| {
                        view.update(cx, |t, cx| t.send(StatsAction::TogglePause, cx))
                    })
                    .build(window, cx)
                    .test_id("containers-stats-pause")
                    .text(label),
            );
        }
        row.into_any_element()
    }

    fn cards(&self, s: &StatsState, cx: &App) -> AnyElement {
        let latest = s.latest();
        let dash = || "–".to_string();
        let series = |name: &str, tone: Tone, f: &dyn Fn(&StatsPoint) -> f64| {
            Series::from_points(
                name.to_string(),
                tone,
                s.points.iter().map(|p| (p.time, f(p))),
            )
        };
        let cpu = series("CPU", Tone::Accent, &|p| p.cpu_percent);
        let mem = series("Memory", Tone::Accent, &|p| {
            words::memory_share(p.memory_bytes, p.memory_limit_bytes)
        });
        let rx = series("Receive", Tone::Accent, &|p| p.receive_rate);
        let tx = series("Send", Tone::Orange, &|p| p.send_rate);
        let rd = series("Read", Tone::Accent, &|p| p.read_rate);
        let wr = series("Write", Tone::Orange, &|p| p.write_rate);
        let cpu_card = StatsCard::new(
            "containers-stats",
            "cpu",
            "CPU",
            latest
                .map(|p| words::cpu(p.cpu_percent))
                .unwrap_or_else(dash),
            WINDOW_SECONDS,
            cx,
        )
        .series(&cpu)
        .minimum_top(100.0)
        .axis_label(format::percent)
        .build();
        let mem_card = StatsCard::new(
            "containers-stats",
            "memory",
            "Memory",
            latest
                .map(|p| words::memory(p.memory_bytes, p.memory_limit_bytes))
                .unwrap_or_else(dash),
            WINDOW_SECONDS,
            cx,
        )
        .series(&mem)
        .fixed_top(100.0)
        .axis_label(format::percent)
        .build();
        let net_card = StatsCard::new(
            "containers-stats",
            "network",
            "Network",
            latest.map(words::network).unwrap_or_else(dash),
            WINDOW_SECONDS,
            cx,
        )
        .series(&rx)
        .series(&tx)
        .minimum_top(1_000.0)
        .axis_label(words::speed)
        .build();
        let disk_card = StatsCard::new(
            "containers-stats",
            "disk",
            "Disk I/O",
            latest.map(words::disk).unwrap_or_else(dash),
            WINDOW_SECONDS,
            cx,
        )
        .series(&rd)
        .series(&wr)
        .minimum_top(1_000.0)
        .axis_label(words::speed)
        .build();
        let cell = |el: AnyElement| div().flex_1().min_w_0().child(el);
        let row = |a: AnyElement, b: AnyElement| {
            div()
                .flex()
                .flex_row()
                .gap(px(metrics::S12))
                .child(cell(a))
                .child(cell(b))
        };
        scroll_area(
            "containers-stats-scroll",
            &self.scroll,
            None,
            [div()
                .flex()
                .flex_col()
                .gap(px(metrics::S12))
                .child(row(cpu_card, mem_card))
                .child(row(net_card, disk_card))
                .into_any_element()],
        )
        .flex_1()
        .min_h_0()
        .into_any_element()
    }
}

impl Render for StatsTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        // The page's child, cloned for this frame (two minutes of readings, no more).
        let Some(state) = self.link.state(cx).and_then(|t| t.stats()).cloned() else {
            return div().size_full().into_any_element();
        };
        let header = self.header(&state, window, cx);
        let view = cx.entity();
        let body: AnyElement = match &state.phase {
            Phase::Idle | Phase::Loading if state.latest().is_none() => div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(metrics::S12))
                .child(div().w(px(160.0)).child(indeterminate_meter(
                    "containers-stats-meter",
                    4.0,
                    &theme,
                )))
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT2))
                        .child(words::WAITING),
                )
                .test_id("containers-stats-loading")
                .into_any_element(),
            Phase::NotRunning => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new("containers-stats-not-running", words::NOT_RUNNING_TITLE)
                        .glyph("chart-line:tray")
                        .message(if state.target.is_group() {
                            words::GROUP_NOT_RUNNING
                        } else {
                            words::NOT_RUNNING
                        }),
                )
                .into_any_element(),
            Phase::Failed(why) => div()
                .flex_1()
                .flex()
                .flex_col()
                .child(error_screen(
                    "containers-stats-error",
                    "Could not read the stats",
                    why.clone(),
                    None,
                    move |_, cx| view.update(cx, |t, cx| t.send(StatsAction::Retry, cx)),
                    window,
                    cx,
                ))
                .into_any_element(),
            _ => self.cards(&state, cx),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(metrics::S12))
            .p(px(metrics::size::PAGE_MARGIN))
            .child(header)
            .child(body)
            .test_id("containers-stats")
            .into_any_element()
    }
}
