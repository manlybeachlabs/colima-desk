// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The full-page screens of the Swift Containers page (`ContainersView` surfaces): no containers yet, no machine, the machine stopped or
//! starting, Colima missing, the machines unreadable. Each is a tile, a title, a line, buttons and a quiet foot line.
//!
//! The list's own empty state ("No containers on default") is real: the reducer reaches it. The rest depend on what the machines page and the
//! engine know, which is outside this page's contract (`docs/rust-page-contract.md`): they are drawn for pictures (`--state`) and the buttons
//! go where the reducer can take them (New Container) or to the shell's navigator (Machines).

use super::page::ContainersView;
use crate::screens::{self, Go, Screen};
use desk_state::containers::*;
use gpui::{div, prelude::*, AnyElement, Context, Window};
use std::rc::Rc;

fn screen_of(name: &str, target: &str) -> Option<Screen> {
    let s =
        |id: &'static str, glyph, title: &str, line: &str| Screen::plain(id, glyph, title, line);
    Some(match name {
        "empty" => Screen {
            primary: Some(("New Container".into(), Go::New)),
            ..s("containers.empty", "box", &format!("No containers on {target}"), "Run one with docker run or docker compose up in Terminal and it shows up here.")
        },
        "empty-migrate" => Screen {
            primary: Some(("New Container".into(), Go::New)),
            secondary: Some(("Migrate from Docker Desktop…".into(), Go::Nothing)),
            ..s("containers.empty", "box", &format!("No containers on {target}"), "Run one with docker run or docker compose up in Terminal and it shows up here.")
        },
        "empty-not-target" => Screen {
            primary: Some(("Use for docker commands".into(), Go::Nothing)),
            secondary: Some(("New Container".into(), Go::New)),
            ..s("containers.empty", "box", "No containers on work", "docker commands in Terminal go to default, so docker run won't show up here.")
        },
        "engine-off.none" | "no-machine" => screens::no_machine("containers.no-machine"),
        "engine-off.stopped" => Screen {
            primary: Some(("Start default".into(), Go::Nothing)),
            secondary: Some(("Machines…".into(), Go::Machines)),
            note: Some(("work is running.", "Show work")),
            ..s("containers.machine-stopped", "power", "default is stopped", "Docker runs inside this machine. Start it to see your containers.")
        },
        "machine-stopped" => Screen {
            primary: Some(("Start default".into(), Go::Nothing)),
            secondary: Some(("Machines…".into(), Go::Machines)),
            ..s("containers.machine-stopped", "power", "default is stopped", "Docker runs inside this machine. Start it to see your containers.")
        },
        "engine-off.starting" => Screen {
            progress: Some("Starting Docker…  0:12"),
            ..s("containers.engine-starting", "power", "Starting default…", "")
        },
        "engine-off.docker-starting" => Screen {
            progress: Some("Starting Docker…  0:09"),
            ..s("containers.engine-starting", "power", "Starting default…", "")
        },
        "engine-off.failed" => Screen {
            primary: Some(("Try Again".into(), Go::Reload)),
            secondary: Some(("Machines…".into(), Go::Machines)),
            ..s("containers.engine-failed", "power", "default didn't start", "the virtual machine could not start.")
        },
        "machine-stopping" => Screen {
            primary: Some(("Open Machines".into(), Go::Machines)),
            ..s("containers.machine-stopping", "power", "Stopping default…", "Its containers show again when it is started.")
        },
        "machines-error" => screens::machines_error(
            "containers.machines-error",
            "fake colima fails every command (scenario error) Run colima list in a terminal for the full output",
        ),
        "no-colima" => screens::no_colima("containers.no-colima"),
        _ => return None,
    })
}

/// Is `name` one of the full-page screens (a picture state)?
pub(super) fn is_screen(name: &str) -> bool {
    screen_of(name, "default").is_some()
}

impl ContainersView {
    /// The screen `name` as the whole body of the page.
    pub(super) fn screen_view(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let target = self.state.target_name();
        let Some(sc) = screen_of(name, &target) else {
            return div().into_any_element();
        };
        self.draw_screen(sc, window, cx)
    }

    /// The error screen of a list that did not load: the warning tile, the message, its hint and a green Try Again (as Swift's
    /// `containers.error`).
    pub(super) fn error_screen(
        &mut self,
        title: &str,
        hint: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut sc = Screen {
            warn: true,
            primary: Some(("Try Again".into(), Go::Reload)),
            ..Screen::plain("containers.error", "triangle-alert", title, hint)
        };
        sc.secondary = None;
        self.draw_screen(sc, window, cx)
    }

    pub(super) fn draw_screen(
        &mut self,
        sc: Screen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let me = cx.entity();
        screens::draw(sc, "containers.screen", window, cx, &|g| {
            let me = me.clone();
            Rc::new(move |_, _, cx| me.update(cx, |this, cx| this.go(g, cx)))
        })
    }

    /// What a screen's button does on this page.
    fn go(&mut self, g: Go, cx: &mut Context<Self>) {
        match g {
            Go::New => self.dispatch(ContainersAction::OpenNew(None), cx),
            Go::Reload | Go::CheckAgain if self.env.no_target.is_some() => self
                .env
                .toolbar
                .navigator()
                .open(desk_state::NavigationRequest::reload_targets()),
            Go::Reload | Go::CheckAgain => self.dispatch(ContainersAction::Load, cx),
            Go::Machines => self
                .env
                .toolbar
                .navigator()
                .open(desk_state::NavigationRequest::page(
                    desk_state::app::Page::Machines,
                )),
            Go::Copy(text) => self.dispatch(
                ContainersAction::Copy {
                    label: "command".into(),
                    text: text.to_string(),
                },
                cx,
            ),
            Go::Start => self.dispatch(ContainersAction::StartEngine, cx),
            Go::Restart => self.dispatch(ContainersAction::RestartEngine, cx),
            // Install Colima is carried out by `screens::draw`; Switch host is only on the shell's notices.
            Go::Nothing
            | Go::InstallColima
            | Go::SwitchHost
            | Go::EnableKubernetes
            | Go::ShowPods
            | Go::AddCluster => {}
        }
    }
}
