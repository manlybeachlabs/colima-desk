// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Settings view: state, reducer and effects live in `desk_state::settings`; this file draws them.

use super::ui;
use crate::runtime::EffectRunner;
use crate::PageEnv;
use castle_kit::symbols::Weight;
use castle_kit::{
    forms::{ChoiceRow, FormRow, PathRow, Picker, PickerOption, SliderRow, ToggleRow},
    pill, scroll_area,
    test_id::TestIdExt as _,
    text_style, ButtonRole, Theme, ThemeExt as _, Tone,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{Appearance, DeskContext, DeskError, DeskSettings, ErrorCode, QuitMachines};
use desk_state::settings::{
    self, appearance_words, context_title, quit_machines_words, Delegate, Load, Pane,
    SettingsAction as A, SettingsState, UpdatesStatus, DOCKERS_CHOICE, QUIT_MACHINES_TITLE,
    REFRESH_RANGE,
};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, IntoElement, PathPromptOptions, Render,
    ScrollHandle, Window,
};
use std::time::{Duration, SystemTime};

pub const STATES: &[&str] = &[
    "general",
    "general-updates",
    "general-updates-off",
    "general-dark-choice",
    "general-start-default-off",
    "general-quit-keep-running",
    "general-quit-stop",
    "general-quit-menu",
    "general-toast",
    "loading",
    "error",
    "colima",
    "colima-missing",
    "colima-override",
    "colima-long-names",
    "colima-pinned",
    "colima-machine-menu",
    "docker",
    "docker-switched",
    "docker-empty",
    "docker-many",
];

/// A fixed "last checked" time for the pictures.
const LAST_CHECK: u64 = 1_786_000_000;

fn contexts() -> Vec<DeskContext> {
    let c = |name: &str, endpoint: &str, current: bool| DeskContext {
        name: name.into(),
        endpoint: endpoint.into(),
        is_current: current,
    };
    vec![
        c(
            "colima",
            "unix:///tmp/colima-desk-fake/default/docker.sock",
            true,
        ),
        c(
            "colima-work",
            "unix:///tmp/colima-desk-fake/work/docker.sock",
            false,
        ),
        c("default", "unix:///var/run/docker.sock", false),
    ]
}

/// A fixed state for a named picture (no effects run): the Swift `SettingsSurfaces`.
fn named(name: &str, version: &str) -> Option<SettingsState> {
    let base = |pane: Pane| {
        let mut s = SettingsState::new(pane, version);
        s.load = Load::Loaded;
        s.detected_colima_path = Some("/usr/local/bin/colima".into());
        s.machines = vec!["default".into(), "work".into()];
        s.contexts = contexts();
        s.settings = DeskSettings {
            launch_at_login: true,
            first_run_done: true,
            ..DeskSettings::default()
        };
        s
    };
    let checked = SystemTime::UNIX_EPOCH + Duration::from_secs(LAST_CHECK);
    Some(match name {
        "general" | "general-quit-menu" => base(Pane::General),
        "general-updates" => {
            let mut s = base(Pane::General);
            s.updates.last_check = Some(checked);
            s
        }
        "general-updates-off" => {
            let mut s = base(Pane::General);
            s.updates = UpdatesStatus {
                automatic_checks: false,
                automatic_downloads: true,
                ..UpdatesStatus::available()
            };
            s
        }
        "general-dark-choice" => {
            let mut s = base(Pane::General);
            s.settings.appearance = Appearance::Dark;
            s.settings.show_menu_bar_icon = false;
            s.settings.launch_at_login = false;
            s
        }
        "general-start-default-off" => {
            let mut s = base(Pane::General);
            s.settings.start_default_machine_on_open = false;
            s
        }
        "general-quit-keep-running" => {
            let mut s = base(Pane::General);
            s.settings.quit_with_machines_running = QuitMachines::KeepRunning;
            s
        }
        "general-quit-stop" => {
            let mut s = base(Pane::General);
            s.settings.quit_with_machines_running = QuitMachines::Stop;
            s
        }
        "general-toast" => {
            let mut s = base(Pane::General);
            s.toast = Some("Could not change launch at login: Permission denied".into());
            s
        }
        "loading" => {
            let mut s = base(Pane::General);
            s.load = Load::Loading;
            s
        }
        "error" => {
            let mut s = base(Pane::General);
            s.load = Load::Failed(
                DeskError::new(
                    ErrorCode::CommandFailed,
                    "The settings file could not be read",
                )
                .with_recovery("Run with another world"),
            );
            s
        }
        "colima" | "colima-machine-menu" => base(Pane::Colima),
        "colima-missing" => {
            let mut s = base(Pane::Colima);
            s.detected_colima_path = None;
            s.machines = vec![];
            s
        }
        "colima-override" => {
            let mut s = base(Pane::Colima);
            s.settings.colima_path = Some("/opt/tools/colima-0.9/bin/colima".into());
            s.settings.refresh_seconds = 15.0;
            s
        }
        "colima-long-names" => {
            let mut s = base(Pane::Colima);
            s.machines = (0..12)
                .map(|i| format!("client-project-with-a-very-long-machine-name-{i}"))
                .collect();
            s.settings.default_machine =
                Some("client-project-with-a-very-long-machine-name-3".into());
            s.settings.colima_path = Some("/mnt/external-disk/Developer/tools/virtualisation/colima/releases/0.9.1/bin/colima".into());
            s
        }
        "colima-pinned" => {
            let mut s = base(Pane::Colima);
            s.settings.default_machine = Some("work".into());
            s
        }
        "docker" => base(Pane::Docker),
        "docker-switched" => {
            let mut s = base(Pane::Docker);
            for c in s.contexts.iter_mut() {
                c.is_current = c.name == "colima-work";
            }
            s.toast = Some("docker commands now go to work.".into());
            s
        }
        "docker-empty" => {
            let mut s = base(Pane::Docker);
            s.contexts = vec![];
            s
        }
        "docker-many" => {
            let mut s = base(Pane::Docker);
            s.contexts = (0..30)
                .map(|i| DeskContext {
                    name: format!("colima-machine-with-a-long-name-{i}"),
                    endpoint: format!(
                        "unix:///tmp/colima-desk-fake/machine-with-a-long-name-{i}/docker.sock"
                    ),
                    is_current: i == 4,
                })
                .collect();
            s
        }
        _ => return None,
    })
}

pub struct SettingsView {
    state: SettingsState,
    runner: EffectRunner<A>,
    scroll: ScrollHandle,
    /// A picture holds a menu open.
    forced_menu: Option<&'static str>,
}

impl SettingsView {
    pub fn new(env: &PageEnv, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let version = crate::about::app_version().to_string();
        let mut this = Self {
            state: SettingsState::new(Pane::General, version.clone()),
            runner: EffectRunner::new(env.clients.clone()),
            scroll: ScrollHandle::new(),
            forced_menu: None,
        };
        match env
            .state
            .as_deref()
            .and_then(|n| named(n, &version).map(|s| (n, s)))
        {
            Some((name, state)) => {
                this.state = state;
                this.forced_menu = match name {
                    "general-quit-menu" => Some("quit"),
                    "colima-machine-menu" => Some("machine"),
                    _ => None,
                };
            }
            None => this.dispatch(A::OnAppear, cx),
        }
        // The Software Update window changes the updater (a check, the download box): the Updates rows read it again.
        if let Some(hub) = cx.try_global::<crate::updates::UpdateHub>().cloned() {
            let rx = hub.port().changes();
            cx.spawn(async move |this, cx| {
                while let Ok(next) = rx.recv().await {
                    if matches!(
                        next.stage,
                        crate::updates::Stage::Checking
                            | crate::updates::Stage::Downloading { .. }
                    ) {
                        continue;
                    }
                    if this
                        .update(cx, |s, cx| s.dispatch(A::RefreshUpdates, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        this
    }

    /// The Check for Updates… menu item: the same press as the button of General > Updates.
    pub fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        self.dispatch(A::SelectPane(Pane::General), cx);
        self.dispatch(A::CheckForUpdatesTapped, cx);
    }

    fn dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        if let A::Delegate(d) = &action {
            match d {
                Delegate::SettingsChanged(s) => apply_appearance(s.appearance, cx),
            }
        }
        let effects = settings::reduce(&mut self.state, action);
        self.runner
            .run(effects, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }
}

/// The window draws the chosen appearance at once; System keeps what the platform said at start-up.
fn apply_appearance(appearance: Appearance, cx: &mut App) {
    let current = cx.theme();
    let next = match appearance {
        Appearance::Light => Some(castle_tokens::Appearance::Light),
        Appearance::Dark => Some(castle_tokens::Appearance::Dark),
        Appearance::System => None,
    };
    if let Some(a) = next {
        if current.appearance != a {
            cx.set_global(Theme::new(a));
            cx.refresh_windows();
        }
    }
}

type Press = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static>;

/// Check for Updates…: the Software Update window opens and checks; a world with no updater keeps the page's own check.
fn check_press(this: &Entity<SettingsView>) -> Press {
    let this = this.clone();
    Box::new(move |_, _, cx| {
        if crate::updates::is_installed(cx) {
            crate::updates::show(crate::updates::Show::Check, cx);
        } else {
            this.update(cx, |s, cx| s.dispatch(A::CheckForUpdatesTapped, cx))
        }
    })
}

fn send(this: &Entity<SettingsView>, action: A) -> Press {
    let this = this.clone();
    Box::new(move |_, _, cx| this.update(cx, |s, cx| s.dispatch(action.clone(), cx)))
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let this = cx.entity();
        let sidebar = self.sidebar(&this, &theme);
        let title = self.state.pane.title();
        let content = match &self.state.load {
            Load::Loading => ui::loading("settings.loading", "Loading settings…", &theme),
            Load::Failed(e) => ui::error_screen(
                "settings.error",
                "Settings could not be loaded",
                &e.message,
                e.recovery.as_deref(),
                send(&this, A::Reload),
                window,
                cx,
            ),
            Load::Loaded => {
                let pane = match self.state.pane {
                    Pane::General => self.general(&this, &theme, window, cx),
                    Pane::Colima => self.colima(&this, &theme, window, cx),
                    Pane::Docker => self.docker(&this, &theme, window, cx),
                };
                let page_bg = ui::page_bg(&theme);
                div()
                    .size_full()
                    .child(scroll_area(
                        "settings.scroll",
                        &self.scroll,
                        Some(page_bg),
                        [div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(metrics::S16))
                            .px(px(20.0))
                            .pb(px(20.0))
                            .child(pane)
                            .test_id(format!("settings.pane.{}", self.state.pane.id()))
                            .into_any_element()],
                    ))
                    .into_any_element()
            }
        };
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .flex_row()
            .bg(ui::page_bg(&theme))
            .child(sidebar)
            .child(
                div()
                    .h_full()
                    .w(px(metrics::size::HAIRLINE))
                    .flex_none()
                    .bg(theme.color(&color::SEP)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(52.0))
                            .flex_none()
                            .px(px(20.0))
                            .flex()
                            .items_center()
                            .child(
                                text_style(div(), TextStyle::Title)
                                    .text_color(theme.color(&color::TEXT))
                                    .child(title)
                                    .test_id("settings.title")
                                    .text(title),
                            ),
                    )
                    .child(div().flex_1().min_h_0().child(content)),
            );
        if let Some(t) = &self.state.toast {
            root = root.child(ui::toast_overlay(t, &theme));
        }
        root.test_id("page.settings").text("Settings")
    }
}

impl SettingsView {
    fn sidebar(&self, this: &Entity<Self>, theme: &Theme) -> AnyElement {
        let mut col = div()
            .w(px(150.0))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(metrics::S8))
            .pt(px(52.0))
            .bg(theme.color(&color::SIDEBAR));
        for pane in Pane::ALL {
            let selected = pane == self.state.pane;
            let id = format!("settings.show-{}", pane.id());
            let this = this.clone();
            col = col.child(
                div()
                    .id(id.clone())
                    .h(px(metrics::size::SIDEBAR_ROW))
                    .px(px(metrics::S8))
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .when(selected, |d| d.bg(theme.color(&color::ACCENT_FILL)))
                    // The selected row keeps its green under the pointer (the Swift list does).
                    .when(!selected, |d| {
                        d.hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                    })
                    .cursor_pointer()
                    // SidebarRow: the callout size, regular. Docker's symbol is Swift's `SettingsFeature.Pane.symbol`.
                    .child(
                        castle_kit::icon(
                            match pane {
                                Pane::Docker => "plug:externaldrive.connected.to.line.below",
                                _ => pane.icon(),
                            },
                            16.0,
                            theme.color(if selected {
                                &color::ACCENT_INK
                            } else {
                                &color::ACCENT
                            }),
                        )
                        .point(15.0)
                        .weight(Weight::Regular),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .when(selected, |d| d.font_weight(gpui::FontWeight::SEMIBOLD))
                            .text_color(theme.color(if selected {
                                &color::ACCENT_INK
                            } else {
                                &color::TEXT
                            }))
                            .child(pane.title()),
                    )
                    .on_click(move |_, _, cx| {
                        this.update(cx, |s, cx| s.dispatch(A::SelectPane(pane), cx))
                    })
                    .test_id(id)
                    .text(pane.title()),
            );
        }
        col.test_id("settings.tabs").into_any_element()
    }

    // ---- General --------------------------------------------------------------------------------------------------------------

    fn general(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let s = &self.state.settings;
        let on = |a: fn(bool) -> A| {
            let this = this.clone();
            move |v: bool, _: &mut Window, cx: &mut App| {
                this.update(cx, |s, cx| s.dispatch(a(v), cx))
            }
        };
        let startup = ui::group(
            "Startup",
            theme,
            vec![
                ToggleRow::new(
                    "settings.launch-at-login",
                    self.state.launch_at_login_title(),
                    s.launch_at_login,
                )
                .help("Starts Colima Desk when you log in")
                .divider(false)
                .on_change(on(A::SetLaunchAtLogin))
                .build(window, cx),
                ToggleRow::new(
                    "settings.start-default",
                    "Start the default machine when Colima Desk opens",
                    s.start_default_machine_on_open,
                )
                .help(
                    "docker commands work as soon as the app opens. Turn off to start it yourself.",
                )
                .on_change(on(A::SetStartDefaultMachine))
                .build(window, cx),
            ],
        );
        let choices = [
            QuitMachines::Ask,
            QuitMachines::Stop,
            QuitMachines::KeepRunning,
        ];
        let selected = choices
            .iter()
            .position(|c| *c == s.quit_with_machines_running)
            .unwrap_or(0);
        let quit = {
            let this = this.clone();
            ui::group(
                "Quitting",
                theme,
                vec![Picker::new(
                    "settings.quit-machines",
                    QUIT_MACHINES_TITLE,
                    choices.map(|c| PickerOption::new(quit_machines_words(c))),
                    selected,
                )
                .help("What Quit does when machines run. Ask every time shows the question.")
                .divider(false)
                .forced_open(self.forced_menu == Some("quit"))
                .on_change(move |ix, _, cx| {
                    this.update(cx, |s, cx| {
                        s.dispatch(A::SetQuitWithMachines(choices[ix]), cx)
                    })
                })
                .build(window, cx)],
            )
        };
        let appearances = [Appearance::System, Appearance::Light, Appearance::Dark];
        let look = {
            let (t1, t2) = (this.clone(), this.clone());
            ui::group(
                "Look",
                theme,
                vec![
                    ChoiceRow::new(
                        "settings.appearance",
                        "Appearance",
                        appearances.map(appearance_words),
                        appearances
                            .iter()
                            .position(|a| *a == s.appearance)
                            .unwrap_or(0),
                    )
                    .segment_ids([
                        "settings.appearance-system",
                        "settings.appearance-light",
                        "settings.appearance-dark",
                    ])
                    .divider(false)
                    .on_change(move |ix, _, cx| {
                        t1.update(cx, |s, cx| {
                            s.dispatch(A::SetAppearance(appearances[ix]), cx)
                        })
                    })
                    .build(window, cx),
                    ToggleRow::new(
                        "settings.menu-bar-icon",
                        self.state.tray_icon_title(),
                        s.show_menu_bar_icon,
                    )
                    .help("Machines and containers one click away")
                    .on_change(move |v, _, cx| {
                        t2.update(cx, |s, cx| s.dispatch(A::SetMenuBarIcon(v), cx))
                    })
                    .build(window, cx),
                ],
            )
        };
        let updates = self.updates(this, theme, window, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::S16))
            .child(startup)
            .child(quit)
            .child(look)
            .child(updates)
            .children(Self::logs(theme, window, cx))
            .into_any_element()
    }

    fn updates(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::Div {
        let u = &self.state.updates;
        let (t1, t2) = (this.clone(), this.clone());
        let term = if self.state.app_version.is_empty() {
            "Colima Desk".to_string()
        } else {
            format!("Colima Desk {}", self.state.app_version)
        };
        let help = if u.can_update {
            format!("Last checked: {}", last_checked(u.last_check))
        } else {
            u.reason.clone().unwrap_or_default()
        };
        let check = ui::small_button(
            "settings.updates-check",
            if u.checking {
                "Checking…"
            } else {
                "Check for Updates…"
            },
            ButtonRole::Secondary,
            window,
            cx,
            check_press(this),
        );
        ui::group(
            "Updates",
            theme,
            vec![
                ToggleRow::new(
                    "settings.updates-auto-check",
                    "Check for updates automatically",
                    u.automatic_checks,
                )
                .help("Colima Desk looks for a new version now and then, and tells you")
                .divider(false)
                .disabled(!u.can_update)
                .on_change(move |v, _, cx| {
                    t1.update(cx, |s, cx| s.dispatch(A::SetAutomaticChecks(v), cx))
                })
                .build(window, cx),
                ToggleRow::new(
                    "settings.updates-auto-download",
                    "Download updates automatically",
                    u.automatic_downloads,
                )
                .help("The update is ready when you want it")
                .disabled(!u.can_update || !u.automatic_checks)
                .on_change(move |v, _, cx| {
                    t2.update(cx, |s, cx| s.dispatch(A::SetAutomaticDownloads(v), cx))
                })
                .build(window, cx),
                // The row's words are readable by id (E6): "Colima Desk <the app version>".
                div()
                    .child(
                        FormRow::new("settings.updates-version", term.clone())
                            .help(help)
                            .control(check)
                            .build(cx),
                    )
                    .test_id("settings.updates-version")
                    .text(term)
                    .into_any_element(),
            ],
        )
    }

    /// The app's log on every system (Linux has no Help menu): where it is, and Show Logs to open its folder. Only when the app keeps
    /// a log (the live app; not the fake world).
    fn logs(theme: &Theme, window: &mut Window, cx: &mut App) -> Option<gpui::Div> {
        let folder = cx
            .try_global::<crate::applog::AppLog>()?
            .folder()
            .display()
            .to_string();
        let show = ui::small_button(
            "settings.show-logs",
            "Show Logs",
            ButtonRole::Secondary,
            window,
            cx,
            |_, _, cx| crate::applog::reveal(cx),
        );
        Some(ui::group(
            "Troubleshooting",
            theme,
            vec![FormRow::new("settings.logs", "Colima Desk log")
                .divider(false)
                .help(format!(
                    "{folder}. A crash writes its details here; attach the file to a bug report"
                ))
                .control(show)
                .build(cx)],
        ))
    }

    // ---- Colima ---------------------------------------------------------------------------------------------------------------

    fn colima(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let mut col = div().flex().flex_col().gap(px(metrics::S16));
        if !st.colima_found() {
            col = col.child(self.missing_notice(this, theme, window, cx));
        }
        let help = if st.settings.colima_path.is_none() {
            if st.detected_colima_path.is_none() {
                "Looked on the PATH and in the usual folders"
            } else {
                "Found automatically"
            }
        } else {
            "Chosen by you"
        };
        let this_choose = this.clone();
        let mut program = vec![PathRow::new(
            "settings.colima-path",
            "Colima program",
            st.effective_colima_path().unwrap_or("").to_string(),
        )
        .placeholder("Not found")
        .help(help)
        .divider(false)
        .on_choose(move |window, cx| {
            let paths = cx.prompt_for_paths(PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: Some("Choose the colima program".into()),
            });
            let this = this_choose.clone();
            window
                .spawn(cx, async move |cx| {
                    if let Ok(Ok(Some(paths))) = paths.await {
                        if let Some(p) = paths.first() {
                            let p = p.to_string_lossy().to_string();
                            this.update(cx, |s, cx| s.dispatch(A::SetColimaPath(p), cx));
                        }
                    }
                })
                .detach();
        })
        .build(window, cx)];
        if st.settings.colima_path.is_some() {
            let detected = st
                .detected_colima_path
                .as_ref()
                .map(|p| format!("Detected: {p}"))
                .unwrap_or_else(|| "Nothing was detected".into());
            let button = ui::small_button(
                "settings.colima-path-reset",
                "Use Detected Path",
                ButtonRole::Secondary,
                window,
                cx,
                send(this, A::ResetColimaPath),
            );
            program.push(
                FormRow::new("settings.colima-path-detected", "Use the detected program")
                    .help(detected)
                    .control(button)
                    .build(cx),
            );
        }
        col = col.child(ui::group("Colima", theme, program));
        // Machines
        let mut options = vec![PickerOption::new(DOCKERS_CHOICE)];
        options.extend(st.machines.iter().map(|m| PickerOption::new(m.clone())));
        let selected = st
            .settings
            .default_machine
            .as_ref()
            .and_then(|d| st.machines.iter().position(|m| m == d))
            .map(|i| i + 1)
            .unwrap_or(0);
        let machines = st.machines.clone();
        let (t1, t2) = (this.clone(), this.clone());
        let refresh = st.settings.refresh_seconds;
        col = col.child(ui::group(
            "Machines",
            theme,
            vec![
                Picker::new(
                    "settings.default-machine",
                    "Machine shown when the app opens",
                    options,
                    selected,
                )
                .help("Docker and Kubernetes pages show it first")
                .divider(false)
                .forced_open(self.forced_menu == Some("machine"))
                .on_change(move |ix, _, cx| {
                    let name = (ix > 0).then(|| machines[ix - 1].clone());
                    t1.update(cx, |s, cx| s.dispatch(A::SetDefaultMachine(name), cx))
                })
                .build(window, cx),
                SliderRow::new(
                    "settings.refresh",
                    "Refresh every",
                    refresh,
                    REFRESH_RANGE.0..=REFRESH_RANGE.1,
                )
                .step(1.0)
                .help("How often machine state is checked")
                .format(|v| format!("{} s", v as i64))
                .on_change(move |v, _, cx| {
                    t2.update(cx, |s, cx| s.dispatch(A::SetRefreshSeconds(v), cx))
                })
                .build(window, cx),
            ],
        ));
        col.into_any_element()
    }

    fn missing_notice(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let copy = ui::small_button(
            "settings.install-copy",
            "Copy",
            ButtonRole::Secondary,
            window,
            cx,
            send(this, A::CopyInstallCommand),
        );
        let again = ui::small_button(
            "settings.check-again",
            if self.state.is_checking_colima {
                "Checking…"
            } else {
                "Check Again"
            },
            ButtonRole::Secondary,
            window,
            cx,
            send(this, A::CheckColimaAgain),
        );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .p(px(metrics::S12))
            .rounded(px(metrics::RADIUS_CARD))
            .bg(theme.color(&color::ORANGE_BG))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .child(castle_kit::icon(
                        "triangle-alert-fill",
                        16.0,
                        theme.color(&color::ORANGE),
                    ))
                    .child(
                        text_style(div(), TextStyle::BodySemibold)
                            .text_color(theme.color(&color::TEXT))
                            .child("Colima was not found"),
                    ),
            )
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .child(self.state.colima_missing_hint()),
            )
            .child({
                // A Mac offers Homebrew's command to copy; Linux has no command to copy, only Check Again.
                let mut row = div().flex().items_center().gap(px(metrics::S8));
                if let Some(command) = self.state.install_command() {
                    row = row
                        .child(
                            text_style(div(), TextStyle::Mono)
                                .text_color(theme.color(&color::TEXT))
                                .child(command)
                                .test_id("settings.install-command")
                                .text(command),
                        )
                        .child(copy);
                }
                row.child(again)
            })
            .test_id("settings.colima-missing")
            .into_any_element()
    }

    // ---- Docker ---------------------------------------------------------------------------------------------------------------

    fn docker(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let st = &self.state;
        let mut col = div().flex().flex_col().gap(px(metrics::S16)).child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child("docker commands in Terminal go to one place at a time.")
                .test_id("settings.docker-header"),
        );
        let rows = st.colima_contexts();
        if rows.is_empty() && !st.docker_not_colima() {
            col = col.child(
                ui::quiet_note(
                    "Nothing to choose yet. Start a machine and Colima adds it here.",
                    theme,
                )
                .test_id("settings.docker-empty"),
            );
        } else {
            let mut list = vec![];
            if st.docker_not_colima() {
                // A context that is not Colima's: one read-only row, "Not Colima", and the help names the engine.
                let help = match st.docker_engine_name() {
                    Some(engine) => format!(
                        "docker commands in Terminal go to {engine}, not Colima. Use a machine below."
                    ),
                    None => "docker commands in Terminal don't use Colima. Use a machine below."
                        .to_string(),
                };
                let badge = pill("In use", Tone::Gray, None, theme)
                    .test_id("settings.docker-current")
                    .text("In use");
                list.push(
                    FormRow::new("settings.docker-row-not-colima", "Not Colima")
                        .help(help)
                        .divider(false)
                        .control(badge)
                        .build(cx),
                );
            }
            for (i, c) in rows.iter().enumerate() {
                let control: AnyElement = if c.is_current {
                    pill("In use", Tone::Green, None, theme)
                        .test_id("settings.docker-current")
                        .text("In use")
                        .into_any_element()
                } else {
                    let name = c.name.clone();
                    let this = this.clone();
                    ui::small_button(
                        format!("settings.docker-use-{}", c.name),
                        "Use",
                        ButtonRole::Secondary,
                        window,
                        cx,
                        move |_, _, cx| {
                            this.update(cx, |s, cx| {
                                s.dispatch(A::UseDockerContext(name.clone()), cx)
                            })
                        },
                    )
                };
                list.push(
                    FormRow::new(
                        format!("settings.docker-row-{}", c.name),
                        context_title(&c.name),
                    )
                    .help(c.endpoint.clone())
                    .divider(i > 0 || st.docker_not_colima())
                    .control(control)
                    .build(cx),
                );
            }
            col = col.child(ui::group("docker commands go to", theme, list));
        }
        col.test_id("settings.docker-list").into_any_element()
    }
}

/// "Never", or the time of the last check ("12 Oct 2026, 14:03", UTC: the world has no time zone).
fn last_checked(at: Option<SystemTime>) -> String {
    let Some(at) = at else { return "Never".into() };
    let secs = at
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // civil from days (Howard Hinnant)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!(
        "{d} {} {y}, {:02}:{:02}",
        MONTHS[(m - 1) as usize],
        rem / 3600,
        (rem % 3600) / 60
    )
}
