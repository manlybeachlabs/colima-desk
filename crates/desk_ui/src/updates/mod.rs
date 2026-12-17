// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Software Update window: Sparkle's flow, drawn here (docs/spec-updates.md, updates-S17 to updates-S22). One small fixed window
//! that is reused and never doubled; it shows what the updater says: an update found (with its notes), downloading, ready to install,
//! installing, up to date, an error, "updates are off", or a check in progress.
//!
//! `desk_ui` links no updater: the window talks to [`UpdatesPort`], a small trait of plain types that the app implements over
//! `desk_update::Updates` (`apps/colima_desk/src/updates.rs`). The app installs one [`UpdateHub`] and every entry point (the app menu, the
//! tray, Settings > General > Updates, the automatic check) calls [`show`].

mod model;
mod notes;
mod view;

pub use model::{Act, Btn, Screen};
pub use notes::{parse as parse_notes_markdown, parse_notes, Block, Span};
pub use view::UpdateView;

use async_trait::async_trait;
use gpui::{
    px, size, AnyWindowHandle, App, AppContext as _, Bounds, Global, TitlebarOptions, WindowHandle,
    WindowOptions,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The window's name.
pub const TITLE: &str = "Software Update";
/// The tall window of "update found", in points; every other screen is a small window sized to its content ([`Screen::window_size`]).
pub const WINDOW_SIZE: (f32, f32) = model::FOUND_SIZE;

/// A line of a style in points as drawn (a whole number of device pixels).
pub(crate) fn line_height(style: castle_tokens::TextStyle) -> f32 {
    castle_kit::text::line_px(style.line_height())
}

/// A release the updater found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// The notes as the packer got them (Markdown; may be empty).
    pub notes_markdown: String,
    /// The same as HTML, used only when there is no Markdown.
    pub notes_html: String,
    /// The size of the package in bytes.
    pub size: u64,
}

/// One plain sentence and what to do about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub message: String,
    pub hint: Option<String>,
}

/// Where the updater is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        release: Release,
        percent: u8,
    },
    Ready(Release),
    /// The system or the applier installs it now.
    Installing(Release),
    Failed(Problem),
}

/// What the window needs of the updater's status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub can_update: bool,
    /// Why not (a sentence without a trailing period).
    pub reason: Option<String>,
    pub current_version: String,
    /// "Download updates automatically": the window's checkbox.
    pub automatic_downloads: bool,
    /// An automatic check must not announce this release (skipped, or reminded later and not due).
    pub quiet: bool,
    /// Installing asks for the system's admin password.
    pub needs_admin: bool,
    pub stage: Stage,
}

impl Snapshot {
    /// The release of the stage, when it has one.
    pub fn release(&self) -> Option<&Release> {
        match &self.stage {
            Stage::Available(r) | Stage::Ready(r) | Stage::Installing(r) => Some(r),
            Stage::Downloading { release, .. } => Some(release),
            _ => None,
        }
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.stage, Stage::Ready(_))
    }
}

/// What the window asks of the updater. Every call that fails says so in a [`Problem`]; the status stream carries the state too.
#[async_trait]
pub trait UpdatesPort: Send + Sync {
    /// The status now; never waits for a check in progress.
    async fn status(&self) -> Snapshot;
    async fn check(&self) -> Result<Snapshot, Problem>;
    async fn download(&self) -> Result<Snapshot, Problem>;
    /// Starts the install and relaunch; the caller quits the app when this returns `Ok`.
    async fn install_and_restart(&self) -> Result<(), Problem>;
    async fn cancel_download(&self) -> Result<Snapshot, Problem>;
    async fn skip_version(&self, version: &str) -> Result<Snapshot, Problem>;
    async fn remind_later(&self) -> Result<Snapshot, Problem>;
    async fn set_automatic_downloads(&self, on: bool) -> Result<Snapshot, Problem>;
    /// Every change of the status.
    fn changes(&self) -> async_channel::Receiver<Snapshot>;
}

/// Why the window is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Check for Updates… (the app menu, the tray, Settings): the window comes forward and a check starts unless an update is already
    /// found or on its way.
    Check,
    /// An automatic check found a version: the window opens without taking the keyboard from the app in use, and starts nothing.
    Announce,
    /// The tray's "Update Ready: Install and Relaunch…": the window comes forward on what the updater has now.
    Current,
}

/// What the app does when the window opens or comes forward: its handle, and whether it took the keyboard.
pub type OnOpen = Rc<dyn Fn(AnyWindowHandle, bool, &mut App)>;

struct HubInner {
    port: Arc<dyn UpdatesPort>,
    window: RefCell<Option<WindowHandle<UpdateView>>>,
    /// What leaves the app after Install and Relaunch started the installer (the app's quit).
    quit: Rc<dyn Fn(&mut App)>,
    /// Told whenever the window opens or is brought forward, and whether it took the keyboard (the app points its test driver at it).
    on_open: OnOpen,
}

/// The app's one updater and its one window. Installed once by the app ([`install`]).
#[derive(Clone)]
pub struct UpdateHub(Rc<HubInner>);

impl Global for UpdateHub {}

impl UpdateHub {
    pub fn port(&self) -> Arc<dyn UpdatesPort> {
        self.0.port.clone()
    }

    /// The window, when it is open.
    pub fn window(&self, cx: &App) -> Option<WindowHandle<UpdateView>> {
        let handle = (*self.0.window.borrow())?;
        cx.windows()
            .iter()
            .any(|w| w.window_id() == handle.window_id())
            .then_some(handle)
    }
}

/// Installs the updater. `quit` leaves the app once an install has started (`cx.quit()` in the app).
pub fn install(
    port: Arc<dyn UpdatesPort>,
    quit: Rc<dyn Fn(&mut App)>,
    on_open: OnOpen,
    cx: &mut App,
) {
    cx.set_global(UpdateHub(Rc::new(HubInner {
        port,
        window: RefCell::new(None),
        quit,
        on_open,
    })));
}

/// Whether an updater is installed (a picture or a test of another page has none).
pub fn is_installed(cx: &App) -> bool {
    cx.has_global::<UpdateHub>()
}

/// Opens the window, or brings the one that is open forward (never two). `None` when no updater is installed.
pub fn show(how: Show, cx: &mut App) -> Option<AnyWindowHandle> {
    let hub = cx.try_global::<UpdateHub>()?.clone();
    let focus = how != Show::Announce;
    if let Some(handle) = hub.window(cx) {
        // From the window itself it is borrowed and in front already.
        let _ = handle.update(cx, |view, window, cx| {
            if focus {
                window.activate_window();
            }
            if how == Show::Check {
                view.start_check(cx);
            }
        });
        if focus {
            cx.activate(true);
        }
        (hub.0.on_open)(handle.into(), focus, cx);
        return Some(handle.into());
    }
    // The screen the window opens on decides its size; the view measures its text and corrects it at the first frame.
    let first = {
        let snap = futures_lite::future::block_on(hub.port().status());
        let settled = matches!(snap.stage, Stage::Idle | Stage::UpToDate | Stage::Failed(_));
        let checking = how == Show::Check && snap.can_update && settled;
        Screen::of(&snap, checking, None)
    };
    let (w, h) = first.window_size(&model::estimated_lines);
    let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
    let options = WindowOptions {
        window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
        is_resizable: false,
        is_minimizable: false,
        // A window that announces an update never takes the keyboard from what the person is doing.
        focus,
        titlebar: Some(TitlebarOptions {
            title: Some(TITLE.into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        app_id: Some(crate::APP_ID.to_string()),
        icon: crate::window_icon(),
        ..Default::default()
    };
    let port = hub.port();
    let quit = hub.0.quit.clone();
    let opened = cx.open_window(options, move |window, cx| {
        cx.new(|cx| UpdateView::new(port, quit, how == Show::Check, window, cx))
    });
    match opened {
        Ok(handle) => {
            *hub.0.window.borrow_mut() = Some(handle);
            if focus {
                cx.activate(true);
            }
            (hub.0.on_open)(handle.into(), focus, cx);
            Some(handle.into())
        }
        Err(e) => {
            eprintln!("colima_desk: the Software Update window did not open: {e:#}");
            None
        }
    }
}

// ---- pictures ----

/// The names `castle_render --page update --state <name>` accepts.
pub const STATES: &[&str] = &[
    "found",
    "found-auto-download",
    "found-long-notes",
    "checking",
    "downloading",
    "ready",
    "ready-admin",
    "installing",
    "up-to-date",
    "error",
    "error-download",
    "off",
];

fn sample_release() -> Release {
    Release {
        version: "0.3.2".into(),
        notes_markdown: "## What's new\n\n- A faster Containers page\n- Updates through Velopack\n- The tray menu works on GNOME again\n- Fixes: [the release notes](https://github.com/manlybeachlabs/colima-desk/releases) open in your browser".into(),
        notes_html: String::new(),
        size: 18_900_000,
    }
}

/// The status a named state of the window shows (`None`: no such state).
pub fn sample_snapshot(state: &str) -> Option<Snapshot> {
    let release = sample_release();
    let base = |stage| Snapshot {
        can_update: true,
        reason: None,
        current_version: "0.3.1".into(),
        automatic_downloads: false,
        quiet: false,
        needs_admin: false,
        stage,
    };
    Some(match state {
        "found" => base(Stage::Available(release)),
        "found-auto-download" => Snapshot {
            automatic_downloads: true,
            ..base(Stage::Available(release))
        },
        "found-long-notes" => {
            let mut r = release;
            r.notes_markdown = (0..=2)
                .rev()
                .map(|n| {
                    format!(
                        "## Colima Desk 0.3.{n}\n\n- A faster Containers page\n- Updates through Velopack\n- The tray menu works on GNOME again\n- Fixes the Images page filter\n"
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            base(Stage::Available(r))
        }
        "checking" => base(Stage::Checking),
        "downloading" => base(Stage::Downloading {
            release,
            percent: 22,
        }),
        "ready" => base(Stage::Ready(release)),
        "ready-admin" => Snapshot {
            needs_admin: true,
            ..base(Stage::Ready(release))
        },
        "installing" => base(Stage::Installing(release)),
        "up-to-date" => base(Stage::UpToDate),
        "error" => base(Stage::Failed(Problem {
            message: "Could not reach the update server".into(),
            hint: Some("Check your connection and try again".into()),
        })),
        "error-download" => base(Stage::Failed(Problem {
            message: "The downloaded update is damaged".into(),
            hint: Some(
                "It was deleted and not installed. Check for updates to download it again".into(),
            ),
        })),
        "off" => Snapshot {
            can_update: false,
            reason: Some("This copy of Colima Desk does not update itself".into()),
            ..base(Stage::Idle)
        },
        _ => return None,
    })
}

/// A port that shows one status and does nothing (pictures).
struct StillPort(Snapshot);

#[async_trait]
impl UpdatesPort for StillPort {
    async fn status(&self) -> Snapshot {
        self.0.clone()
    }
    async fn check(&self) -> Result<Snapshot, Problem> {
        Ok(self.0.clone())
    }
    async fn download(&self) -> Result<Snapshot, Problem> {
        Ok(self.0.clone())
    }
    async fn install_and_restart(&self) -> Result<(), Problem> {
        Ok(())
    }
    async fn cancel_download(&self) -> Result<Snapshot, Problem> {
        Ok(self.0.clone())
    }
    async fn skip_version(&self, _: &str) -> Result<Snapshot, Problem> {
        Ok(self.0.clone())
    }
    async fn remind_later(&self) -> Result<Snapshot, Problem> {
        Ok(self.0.clone())
    }
    async fn set_automatic_downloads(&self, _: bool) -> Result<Snapshot, Problem> {
        Ok(self.0.clone())
    }
    fn changes(&self) -> async_channel::Receiver<Snapshot> {
        async_channel::unbounded().1
    }
}

/// The window's content in a named state, for the picture tool.
pub fn picture_view(
    state: &str,
    window: &mut gpui::Window,
    cx: &mut App,
) -> Option<gpui::Entity<UpdateView>> {
    let snap = sample_snapshot(state)?;
    let port: Arc<dyn UpdatesPort> = Arc::new(StillPort(snap));
    Some(cx.new(|cx| UpdateView::new(port, Rc::new(|_| {}), false, window, cx)))
}
