// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Colima Desk Demo: the app's own window and pages on made-up engines (`desk_fakes`), with a Scenarios window (every system) and a
//! Scenarios menu (the Mac's menu bar) that switch the world while it runs. It is a program of its own, built and packaged apart from
//! Colima Desk, so the app carries none of this.
//!
//! * [`scenarios`]: the list, each a fake world and the page to open on;
//! * [`panel`]: the Scenarios window;
//! * [`run`]: starts the app on a scenario, and [`Demo::choose`] switches to another one.

pub mod panel;
pub mod scenarios;

use colima_desk::app::Ctl;
use colima_desk::root;
use colima_desk::tray_host::TrayHost;
use desk_fakes::World;
use desk_ui::{ShellEnv, WorldInfo};
use gpui::{App, KeyBinding, Menu, MenuItem, QuitMode, WindowHandle};
use panel::ScenarioPanel;
use scenarios::{Group, Host, Scenario};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// How long a step of a long fake call takes (start, stop, pull), so progress is visible.
const DEMO_DELAY: Duration = Duration::from_millis(400);

pub const HELP: &str = "colima_desk_demo [--scenario <id>] [--appearance light|dark] [--size 1280x800] [--list]

  Colima Desk on made-up engines: nothing on this computer is read or changed. A Scenarios window (and on the Mac a Scenarios menu)
  switches between them while the app runs.

  --scenario     the scenario to start on (default busy); --list prints them
  --appearance   light or dark (default light)
  --size         window size in points, at least 900x600 (default 1280x800)
environment: COLIMA_DESK_TEST_IDS=<socket path> starts the test driver on the main window, and <socket path>.scenarios on the
             Scenarios window";

#[derive(Debug)]
pub struct Args {
    pub scenario: &'static Scenario,
    pub appearance: castle_tokens::Appearance,
    pub size: (u32, u32),
}

/// `Ok(None)`: help or the list was printed.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Option<Args>, String> {
    let host = Host::current();
    let mut a = Args {
        scenario: scenarios::find(scenarios::DEFAULT, host).expect("the default scenario"),
        appearance: castle_tokens::Appearance::Light,
        size: (1280, 800),
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match arg.as_str() {
            "--scenario" => {
                let id = value("--scenario")?;
                a.scenario = scenarios::find(&id, host).ok_or_else(|| {
                    format!(
                        "No scenario \"{id}\" here; the scenarios are {}",
                        scenarios::offered(host)
                            .iter()
                            .map(|s| s.id)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })?;
            }
            "--appearance" => a.appearance = desk_ui::parse_appearance(&value("--appearance")?)?,
            "--size" => a.size = desk_ui::parse_size(&value("--size")?)?,
            "--list" => {
                for s in scenarios::offered(host) {
                    println!("{:<28} {} ({})", s.id, s.title, s.group.title());
                }
                return Ok(None);
            }
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(None);
            }
            // macOS adds -psn_… to a bundle started from the Finder on old systems.
            other if other.starts_with("-psn_") => {}
            other => return Err(format!("Unknown argument {other}")),
        }
    }
    Ok(Some(a))
}

/// What the window shows for `scenario`.
fn env_for(scenario: &'static Scenario, host: Host) -> Result<ShellEnv, String> {
    let name = scenario
        .world(host)
        .ok_or("this scenario is not offered here")?;
    let world = World::load(name)?.with_delay(DEMO_DELAY);
    Ok(ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: scenario.target.map(str::to_string),
        state: None,
    })
}

/// The demo while it runs: the app's windows, the scenario on show, the Scenarios window, and the Mac's menu bar item.
pub struct Demo {
    pub host: Host,
    ctl: Rc<Ctl>,
    current: Cell<&'static Scenario>,
    panel: RefCell<Option<WindowHandle<ScenarioPanel>>>,
    tray: RefCell<Option<gpui::Entity<TrayHost>>>,
    ids: Option<String>,
}

impl Demo {
    pub fn current(&self) -> &'static Scenario {
        self.current.get()
    }

    /// Shows `scenario`: a fresh fake world; every window closes and the Connection Manager opens on it where the window stood (ia-S40;
    /// Start Again is the same scenario chosen again: every change made in the demo is gone).
    pub fn choose(self: &Rc<Self>, scenario: &'static Scenario, cx: &mut App) {
        let env = match env_for(scenario, self.host) {
            Ok(env) => env,
            Err(e) => {
                eprintln!("colima_desk_demo: {}: {e}", scenario.id);
                return;
            }
        };
        self.current.set(scenario);
        self.ctl.replace_world(env, scenario.page, cx);
        self.restart_tray(cx);
        self.set_menus(cx);
        if let Some(panel) = self.panel_window(cx) {
            let _ = panel.update(cx, |_, _, cx| cx.notify());
        }
    }

    fn panel_window(&self, cx: &App) -> Option<WindowHandle<ScenarioPanel>> {
        let handle = (*self.panel.borrow())?;
        cx.windows()
            .iter()
            .any(|w| w.window_id() == handle.window_id())
            .then_some(handle)
    }

    /// Opens the Scenarios window beside the main one, or brings it forward.
    pub fn show_panel(self: &Rc<Self>, cx: &mut App) {
        if let Some(handle) = self.panel_window(cx) {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
            return;
        }
        let beside = match self.ctl.main_window(cx) {
            Some(m) => m.update(cx, |_, window, _| window.bounds()).ok(),
            None => self
                .ctl
                .manager_window(cx)
                .and_then(|m| m.update(cx, |_, window, _| window.bounds()).ok()),
        };
        match panel::open(Rc::downgrade(self), beside, cx) {
            Ok(handle) => {
                *self.panel.borrow_mut() = Some(handle);
                if let Some(path) = &self.ids {
                    colima_desk::ids_socket::start(&format!("{path}.scenarios"), handle, cx);
                }
            }
            Err(e) => eprintln!("colima_desk_demo: the Scenarios window did not open: {e}"),
        }
    }

    /// The Mac's menu bar item shows the world's machines: a new world needs a new item. Other systems have none in the demo.
    fn restart_tray(self: &Rc<Self>, cx: &mut App) {
        if self.host != Host::Mac {
            return;
        }
        self.tray.borrow_mut().take();
        let command = {
            let ctl = self.ctl.clone();
            Rc::new(move |c, cx: &mut App| ctl.command(c, cx))
        };
        let clients = self.ctl.env.borrow().clients.clone();
        let tray = TrayHost::start(clients, command, self.ctl.tray.clone(), false, cx);
        *self.tray.borrow_mut() = Some(tray);
    }

    /// The app's menu bar with a Scenarios menu before Help, its current scenario checked (the Mac; nothing elsewhere).
    fn set_menus(&self, cx: &mut App) {
        if self.host != Host::Mac {
            return;
        }
        let mut menus = colima_desk::menus::menus();
        let at = menus
            .iter()
            .position(|m| m.name.as_ref() == "Help")
            .unwrap_or(menus.len());
        menus.insert(at, scenario_menu(self.host, self.current().id));
        cx.set_menus(menus);
    }
}

/// A scenario item of the Mac's Scenarios menu.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = colima_desk_demo, no_json)]
pub struct ChooseScenario {
    pub id: &'static str,
}

gpui::actions!(colima_desk_demo, [ShowScenarios, StartAgain]);

/// The Scenarios menu: Show Scenarios Window, Start Again, then every scenario by group.
pub fn scenario_menu(host: Host, current: &str) -> Menu {
    let mut items = vec![
        MenuItem::action("Show Scenarios Window", ShowScenarios),
        MenuItem::action("Start Again", StartAgain),
    ];
    for group in Group::ALL {
        let list: Vec<_> = scenarios::offered(host)
            .into_iter()
            .filter(|s| s.group == group)
            .collect();
        if list.is_empty() {
            continue;
        }
        items.push(MenuItem::separator());
        items.push(MenuItem::Action {
            name: group.title().into(),
            action: Box::new(ShowScenarios),
            os_action: None,
            checked: false,
            disabled: true,
        });
        for s in list {
            items.push(MenuItem::Action {
                name: s.title.into(),
                action: Box::new(ChooseScenario { id: s.id }),
                os_action: None,
                checked: s.id == current,
                disabled: false,
            });
        }
    }
    Menu::new("Scenarios").items(items)
}

/// The keys of the demo: Show Scenarios Window (⇧⌘D, Ctrl+Shift+D elsewhere) and Start Again (⇧⌘R is the app's; ⌥⌘R here).
fn bind_keys(host: Host, cx: &mut App) {
    let (show, again) = match host {
        Host::Mac => ("cmd-shift-d", "cmd-alt-r"),
        Host::Linux => ("ctrl-shift-d", "ctrl-alt-r"),
    };
    cx.bind_keys([
        KeyBinding::new(show, ShowScenarios, None),
        KeyBinding::new(again, StartAgain, None),
    ]);
}

pub fn run(args: Args) -> Result<(), String> {
    let host = Host::current();
    let first = env_for(args.scenario, host)?;
    let ids = std::env::var("COLIMA_DESK_TEST_IDS")
        .ok()
        .filter(|v| !v.is_empty());
    if ids.is_some() {
        castle_kit::test_id::enable();
    }
    let appearance = args.appearance;
    gpui_platform::application()
        .with_assets(castle_kit::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            if !root::prepare(appearance, cx) {
                return;
            }
            let ctl = Ctl::new(first, args.scenario.page, args.size, None);
            // The test driver acts on the window opened or brought forward last (the manager, then a connection's window).
            if let Some(path) = &ids {
                colima_desk::ids_socket::start_following(path, ctl.driven.clone(), cx);
            }
            {
                let ctl = ctl.clone();
                cx.set_global(desk_ui::manager::ConnectionOpener(Rc::new(
                    move |ask, cx| ctl.ask(ask, cx),
                )));
            }
            let demo = Rc::new(Demo {
                host,
                ctl: ctl.clone(),
                current: Cell::new(args.scenario),
                panel: RefCell::new(None),
                tray: RefCell::new(None),
                ids: ids.clone(),
            });
            // The last main window closing quits the demo (the Scenarios window alone is not a way into it); closing the Scenarios
            // window leaves the app as it is.
            {
                let ctl = ctl.clone();
                cx.on_window_closed(move |cx, _| {
                    ctl.window_closed_demo(cx);
                    if ctl.main_window(cx).is_none() && ctl.manager_window(cx).is_none() {
                        cx.quit();
                    }
                })
                .detach();
            }
            colima_desk::menus::install(&ctl, cx);
            bind_keys(host, cx);
            {
                let demo = demo.clone();
                cx.on_action(move |a: &ChooseScenario, cx: &mut App| {
                    if let Some(s) = scenarios::find(a.id, demo.host) {
                        let (demo, s) = (demo.clone(), s);
                        cx.defer(move |cx| demo.choose(s, cx));
                    }
                });
            }
            {
                let demo = demo.clone();
                cx.on_action(move |_: &ShowScenarios, cx: &mut App| {
                    let demo = demo.clone();
                    cx.defer(move |cx| demo.show_panel(cx));
                });
            }
            {
                let demo = demo.clone();
                cx.on_action(move |_: &StartAgain, cx: &mut App| {
                    let demo = demo.clone();
                    cx.defer(move |cx| demo.choose(demo.current(), cx));
                });
            }
            // On the Mac Settings is a window of its own, as in the app (a run with the test driver keeps it a page).
            if host == Host::Mac && ids.is_none() {
                let ctl = ctl.clone();
                cx.set_global(desk_ui::settings::SettingsWindowOpener(Rc::new(
                    move |cx| {
                        ctl.open_settings(cx);
                    },
                )));
            }
            demo.set_menus(cx);
            demo.restart_tray(cx);
            // The demo starts on the Connection Manager (ia-S38, ia-S40).
            ctl.open_manager(cx);
            if ctl.manager.borrow().is_none() {
                cx.quit();
                return;
            }
            demo.show_panel(cx);
        });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Option<Args>, String> {
        parse(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn case_demo_04_scenario_flag_takes_known_ids_only() {
        let a = args(&[]).unwrap().unwrap();
        assert_eq!(a.scenario.id, scenarios::DEFAULT);
        let a = args(&["--scenario", "kubernetes"]).unwrap().unwrap();
        assert_eq!(a.scenario.id, "kubernetes");
        let e = args(&["--scenario", "nope"]).unwrap_err();
        assert!(
            e.contains("No scenario \"nope\"") && e.contains("busy"),
            "{e}"
        );
        assert!(args(&["--what"]).is_err());
    }

    #[test]
    fn case_demo_05_the_scenarios_menu_checks_the_current_one() {
        let menu = scenario_menu(Host::Mac, "migrate");
        assert_eq!(menu.name.as_ref(), "Scenarios");
        let rows: Vec<(String, bool, bool)> = menu
            .items
            .iter()
            .filter_map(|i| match i {
                MenuItem::Action {
                    name,
                    checked,
                    disabled,
                    ..
                } => Some((name.to_string(), *checked, *disabled)),
                _ => None,
            })
            .collect();
        assert_eq!(rows[0].0, "Show Scenarios Window");
        assert_eq!(rows[1].0, "Start Again");
        let checked: Vec<_> = rows.iter().filter(|r| r.1).collect();
        assert_eq!(checked.len(), 1);
        assert_eq!(checked[0].0, "Docker Desktop running");
        // The group titles are greyed headings, one per group with a scenario on the Mac.
        let headings = rows.iter().filter(|r| r.2).count();
        assert_eq!(
            headings,
            Group::ALL
                .iter()
                .filter(|g| scenarios::offered(Host::Mac).iter().any(|s| s.group == **g))
                .count()
        );
    }
}
