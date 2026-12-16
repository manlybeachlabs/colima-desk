// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The composition root: chooses the engines (live clients by default, a fake world with `--backend fake`), starts the kit, opens the
//! window with the shell, and wires the parts that live outside the window: the tray and its panel, start at login, notifications, the
//! update check, the one-process socket and the test driver.
//!
//! Job U1 owned this file for the demo; job M1 (wire) made the live backend and the parts around the window.

use crate::alerts;
use crate::app::Ctl;
use crate::args::{Args, BackendKind};
use crate::env::AppEnv;
use crate::live;
use crate::single::{self, Claim, Wish};
use crate::state;
use crate::tray_host::TrayHost;
use crate::updates;
use crate::watch::Watcher;
use castle_kit::Assets;
use desk_core::backend::Spawner;
use desk_fakes::World;
use desk_model::DeskClients;
use desk_platform::host::{Desktop, Options};
use desk_ui::{PageId, ShellEnv, WorldInfo};
use gpui::{prelude::*, App, QuitMode};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// How long a step of a long fake call takes in the demo (start, stop, pull), so progress is visible.
const DEMO_DELAY: Duration = Duration::from_millis(400);

/// What the app runs on, decided before the window opens.
enum Mode {
    Fake {
        clients: DeskClients,
        world: WorldInfo,
    },
    Live {
        env: AppEnv,
        wishes: async_channel::Receiver<Wish>,
    },
}

pub fn run(args: Args) -> Result<(), String> {
    let mode = match args.backend {
        BackendKind::Fake => {
            let world = World::load(&args.world)?.with_delay(DEMO_DELAY);
            Mode::Fake {
                clients: world.clients(),
                world: WorldInfo {
                    name: world.name().to_string(),
                    summary: world.summary(),
                },
            }
        }
        BackendKind::Live => {
            let env = AppEnv::from_process()?;
            let wishes = match single::claim(&env.runtime_dir) {
                Claim::First(wishes) => wishes,
                // Another Colima Desk runs: it has been asked to come forward, and this process has nothing more to do.
                Claim::Forwarded => return Ok(()),
                Claim::Unguarded(why) => {
                    eprintln!("colima_desk: no one-process guard: {why}");
                    async_channel::unbounded().1
                }
            };
            Mode::Live { env, wishes }
        }
    };
    let ids = std::env::var("COLIMA_DESK_TEST_IDS")
        .ok()
        .filter(|v| !v.is_empty());
    if ids.is_some() {
        castle_kit::test_id::enable();
    }
    let appearance = args.appearance;
    let app = gpui_platform::application()
        .with_assets(Assets)
        // The app decides what the last window closing does (stay in the tray, or quit): `Ctl::window_closed`.
        .with_quit_mode(QuitMode::Explicit);
    // The Mac's Dock icon pressed while no window is open (`applicationShouldHandleReopen`): the start's window opens (ia-S71). The
    // controller exists only once the app runs, so the handler finds it here.
    let reopen_ctl: Rc<std::cell::RefCell<Option<Rc<crate::app::Ctl>>>> = Rc::default();
    {
        let reopen_ctl = reopen_ctl.clone();
        app.on_reopen(move |cx| {
            let ctl = reopen_ctl.borrow().clone();
            if let Some(ctl) = ctl {
                ctl.reopen(cx);
            }
        });
    }
    app.run(move |cx: &mut App| {
        if !prepare(appearance, cx) {
            return;
        }
        let ctl = match mode {
            Mode::Fake { clients, world } => fake_ctl(&args, clients, world, cx),
            Mode::Live { env, wishes } => live_ctl(&args, env, wishes, cx),
        };
        *reopen_ctl.borrow_mut() = Some(ctl.clone());
        // The test driver acts on the window opened or brought forward last (the manager, then a connection's window).
        if let Some(target) = &ids {
            crate::ids_socket::start_following(target, ctl.driven.clone(), cx);
        }
        {
            let ctl = ctl.clone();
            cx.set_global(desk_ui::manager::ConnectionOpener(Rc::new(
                move |ask, cx| ctl.ask(ask, cx),
            )));
        }
        {
            let ctl = ctl.clone();
            cx.on_window_closed(move |cx, _window| ctl.window_closed(cx))
                .detach();
        }
        // The Mac's menu bar (About, Settings…, Quit, Edit, View, Window); other systems have none to fill.
        crate::menus::install(&ctl, cx);
        // On the Mac Settings is a window of its own (650 x 640), as the Swift app's; elsewhere it stays a page of the window. A run
        // with the test id socket keeps it a page too: the socket reads the main window only, and the flows press Settings there.
        if castle_kit::key_chord::Platform::current().is_mac() && ids.is_none() {
            let ctl = ctl.clone();
            cx.set_global(desk_ui::settings::SettingsWindowOpener(Rc::new(
                move |cx| {
                    ctl.open_settings(cx);
                },
            )));
        }
        // ia-S38: `--page`, `--target` or `--state` opens that connection's window; else the manager (or the last connection).
        ctl.start(
            args.page_given || args.target.is_some() || args.state.is_some(),
            cx,
        );
    });
    Ok(())
}

/// What every start does before its first window: the kit and its look, the Mac's glass and symbols, and the desktop's text font and
/// size. `false` when the kit could not start (the app has quit). Shared by the app and the demo app.
pub fn prepare(appearance: castle_tokens::Appearance, cx: &mut App) -> bool {
    if let Err(e) = desk_ui::init(cx, appearance) {
        eprintln!("colima_desk: {e}");
        cx.quit();
        return false;
    }
    // The Mac's Liquid Glass under the round buttons (nothing elsewhere).
    crate::glass::install(cx);
    // The Mac's own symbols for the icons (nothing elsewhere: Linux keeps Lucide).
    crate::symbols::install();
    // The text follows the desktop's UI font and its size (Ubuntu Sans 11 pt on Ubuntu, SF Pro on the Mac); Inter at the
    // design's size when the desktop names none. `COLIMA_DESK_FONT=<family>` asks for a family by name and
    // `COLIMA_DESK_TEXT_SCALE=<n>` for a scale (a picture of another font, a desktop that names none).
    let desktop = desk_platform::font::desktop_ui_font();
    let by_name = std::env::var("COLIMA_DESK_FONT")
        .ok()
        .filter(|f| !f.trim().is_empty());
    let wanted = by_name
        .clone()
        .or(desktop.as_ref().map(|f| f.family.clone()));
    let chosen = castle_kit::use_text_family(cx.text_system(), wanted.as_deref());
    let follows_desktop = by_name.is_none() && desktop.as_ref().is_some_and(|f| f.family == chosen);
    let scale = std::env::var(castle_tokens::TEXT_SCALE_ENV)
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .or_else(|| {
            follows_desktop
                .then(|| desktop.as_ref().and_then(|f| f.body_px()))
                .flatten()
                .map(castle_tokens::scale_for_desktop_body)
        })
        .unwrap_or(1.0);
    castle_tokens::set_text_scale(scale);
    true
}

pub fn fake_ctl(args: &Args, clients: DeskClients, world: WorldInfo, cx: &mut App) -> Rc<Ctl> {
    let env = ShellEnv {
        clients,
        world,
        target: args.target.clone(),
        state: args.state.clone(),
    };
    let ctl = Ctl::new(env, args.page, args.size, None);
    // The Mac's menu bar item shows on the fake world as well (the Swift app's fake world has it): the machines are the world's. Other
    // systems keep the demo without a tray, so a Linux demo does not register an item with the desktop.
    if castle_kit::key_chord::Platform::current().is_mac() {
        let command = {
            let ctl = ctl.clone();
            Rc::new(move |c, cx: &mut App| ctl.command(c, cx))
        };
        let tray = TrayHost::start(
            ctl.env.borrow().clients.clone(),
            command,
            ctl.tray.clone(),
            false,
            cx,
        );
        ctl.keep.borrow_mut().push(Box::new(tray));
    }
    ctl
}

fn spawner(cx: &App) -> Spawner {
    let executor = cx.background_executor().clone();
    Arc::new(move |future| executor.spawn(future).detach())
}

/// The command that starts the app at login: the AppImage when running from one (its path is stable), else this executable.
fn start_command() -> Vec<String> {
    std::env::var("APPIMAGE")
        .ok()
        .filter(|p| !p.is_empty())
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().to_string())
        })
        .into_iter()
        .collect()
}

fn live_ctl(
    args: &Args,
    env: AppEnv,
    wishes: async_channel::Receiver<Wish>,
    cx: &mut App,
) -> Rc<Ctl> {
    let desktop = Desktop::current(Options {
        command: start_command(),
        ..Options::default()
    });
    // Links the pages open (a container's port, a project's page) go through the desktop's own opener.
    {
        let open = desktop.open.clone();
        cx.set_global(desk_ui::LinkOpener(Rc::new(move |url| open.open_url(url))));
    }
    // The app's own log (Help > Show Logs): the Mac keeps it where the Swift app does (`~/Library/Logs/Colima Desk`, of the run's HOME),
    // other systems in the config folder; the first line says what started.
    {
        let folder = if std::env::consts::OS == "macos" {
            env.home.join("Library/Logs/Colima Desk")
        } else {
            env.config_dir.join("logs")
        };
        let log = desk_ui::applog::AppLog::new(folder);
        log.append(&format!(
            "Colima Desk {} started",
            desk_ui::about::app_version()
        ));
        // A panic from here on leaves its message and backtrace in this log (and on stderr) before the app ends.
        desk_ui::applog::install_panic_hook(log.clone());
        desk_ui::applog::provide(log, cx);
    }
    let updates = updates::real(&env);
    let live = live::build(&env, &desktop, Some(updates.clone()), spawner(cx));
    live.backend.start();

    // First run: shown when no engine was chosen yet (the settings say it was not finished) and no page was asked for.
    let settings_done = live::settings::AppSettings::read(&env.config_dir)
        .map(|s| s.first_run_done)
        .unwrap_or(true);
    let page = if settings_done || args.page_given {
        args.page
    } else {
        PageId::FirstRun
    };
    let saved = state::load(&env.config_dir);
    let shell_env = ShellEnv {
        clients: live.clients.clone(),
        world: WorldInfo {
            name: "live".into(),
            summary: "Your engines".into(),
        },
        target: args.target.clone().or(saved.last_target),
        state: args.state.clone(),
    };
    let ctl = Ctl::new(shell_env, page, args.size, Some(live.backend.clone()));

    // The target the pages show is kept, so the next start opens on it (the first run's choice, and every later switch).
    {
        let config_dir = env.config_dir.clone();
        *ctl.on_window.borrow_mut() = Some(Box::new(move |handle, cx| {
            let Ok(shell) = handle.entity(cx) else {
                return;
            };
            let last = std::cell::RefCell::new(None::<String>);
            let config_dir = config_dir.clone();
            cx.observe(&shell, move |shell, cx| {
                if let Some(target) = shell.read(cx).target() {
                    let mut last = last.borrow_mut();
                    if last.as_deref() != Some(target.as_str()) {
                        state::remember_target(&config_dir, target.as_str());
                        *last = Some(target.as_str().to_string());
                    }
                }
            })
            .detach();
        }));
    }

    // The tray and its launcher panel start with the app; the window can close and the app stays while a tray host exists.
    let tray = {
        let command = {
            let ctl = ctl.clone();
            Rc::new(move |c, cx: &mut App| ctl.command(c, cx))
        };
        TrayHost::start(live.clients.clone(), command, ctl.tray.clone(), false, cx)
    };

    // A second launch (the desktop file, the launcher) brings a window forward; with every window closed it opens the start's window,
    // as the Dock icon does on the Mac (ia-S71).
    {
        let ctl = ctl.clone();
        cx.spawn(async move |cx| {
            while let Ok(Wish::Raise) = wishes.recv().await {
                let ctl = ctl.clone();
                cx.update(move |cx| ctl.reopen(cx));
            }
        })
        .detach();
    }

    // News: a machine that stopped or a connection that stopped answering, as a desktop notification while no window is active.
    {
        let ctl = ctl.clone();
        let clients = live.clients.clone();
        let desktop = desktop.clone();
        cx.spawn(async move |cx| {
            let mut watcher = Watcher::default();
            loop {
                let (list, active) = (
                    clients.clone(),
                    cx.update({
                        let ctl = ctl.clone();
                        move |cx| ctl.window_active(cx)
                    }),
                );
                let (found, back) = cx
                    .background_spawn(async move {
                        let mut watcher = watcher;
                        let alerts = alerts::tick(&list, &mut watcher).await;
                        (alerts, watcher)
                    })
                    .await;
                watcher = back;
                if !active && !found.is_empty() {
                    let (tx, rx) = async_channel::unbounded();
                    let log = cx.update(|cx| cx.try_global::<desk_ui::applog::AppLog>().cloned());
                    alerts::deliver_logged(
                        &desktop,
                        found,
                        Arc::new(move |key| {
                            let _ = tx.send_blocking(key);
                        }),
                        log,
                    );
                    let ctl = ctl.clone();
                    cx.spawn(async move |cx| {
                        while let Ok(key) = rx.recv().await {
                            let page = alerts::page_of(&key);
                            let ctl = ctl.clone();
                            cx.update(move |cx| ctl.open_main(page, cx));
                        }
                    })
                    .detach();
                }
                cx.background_executor().timer(alerts::EVERY).await;
            }
        })
        .detach();
    }

    // Updates: the daily check (the updater says when one is due; asked at the start and every hour).
    {
        let updates = updates.clone();
        let desktop = desktop.clone();
        cx.spawn(async move |cx| loop {
            let updates = updates.clone();
            let found = cx
                .background_spawn(async move { updates.check_if_due().await })
                .await;
            if let Ok(Some(status)) = found {
                if let desk_update::UpdateState::Available(release)
                | desk_update::UpdateState::Ready(release) = &status.state
                {
                    let alert = desk_platform::host::Alert::new(
                        desk_update::words::available(&release.version),
                        "Open Settings to install it.",
                    )
                    .with_action("settings", "Open");
                    let _ = alerts::deliver(&desktop, vec![alert], Arc::new(|_| {}));
                }
            }
            cx.background_executor().timer(updates::ASK_EVERY).await;
        })
        .detach();
    }

    // Quit: the backend stops, and an update that was downloaded is handed to the applier.
    {
        let backend = live.backend.clone();
        cx.on_app_quit(move |_| {
            backend.stop();
            let updates = updates.clone();
            async move {
                let _ = updates.apply_on_quit().await;
            }
        })
        .detach();
    }
    ctl.keep.borrow_mut().push(Box::new(tray));
    ctl
}
