// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The full-page screens of the Swift Containers page (`ContainersView` surfaces): no containers yet, no machine, the machine stopped or
//! starting, Colima missing, the machines unreadable. Each is a tile, a title, a line, buttons and a quiet foot line.
//!
//! The list's own empty state ("No containers on default") is real: the reducer reaches it. The rest depend on what the machines page and the
//! engine know, which is outside this page's contract (`docs/rust-page-contract.md`): they are drawn for pictures (`--state`) and the buttons
//! go where the reducer can take them (New Container) or to the shell's navigator (Machines).

use super::page::ContainersView;
use castle_kit::{
    icon, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::containers::*;
use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Context, Window};

/// One screen: what the Swift page says.
struct Screen {
    id: &'static str,
    glyph: &'static str,
    warn: bool,
    title: String,
    line: String,
    /// The secondary button stands left of the primary one (the suggested action ends the row).
    secondary_first: bool,
    primary: Option<(&'static str, Go)>,
    secondary: Option<(&'static str, Go)>,
    foot: Option<&'static str>,
    /// A line above the buttons with a link ('work is running.' 'Show work').
    note: Option<(&'static str, &'static str)>,
    /// A command to copy (a chip with a Copy button).
    code: Option<&'static str>,
    /// A line of working progress ("Starting Docker… 0:12").
    progress: Option<&'static str>,
}

impl Screen {
    fn plain(id: &'static str, glyph: &'static str, title: &str, line: &str) -> Self {
        Screen {
            id,
            glyph,
            warn: false,
            title: title.to_string(),
            line: line.to_string(),
            secondary_first: false,
            primary: None,
            secondary: None,
            foot: None,
            note: None,
            code: None,
            progress: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Go {
    New,
    Reload,
    Nothing,
}

fn screen_of(name: &str, target: &str) -> Option<Screen> {
    let s = |id, glyph, title: &str, line: &str| Screen {
        id,
        glyph,
        warn: false,
        title: title.to_string(),
        line: line.to_string(),
        secondary_first: false,
        primary: None,
        secondary: None,
        foot: None,
        note: None,
        code: None,
        progress: None,
    };
    Some(match name {
        "empty" => Screen {
            primary: Some(("New Container", Go::New)),
            ..s("containers.empty", "box", &format!("No containers on {target}"), "Run one with docker run or docker compose up in Terminal and it shows up here.")
        },
        "empty-migrate" => Screen {
            primary: Some(("New Container", Go::New)),
            secondary: Some(("Migrate from Docker Desktop…", Go::Nothing)),
            ..s("containers.empty", "box", &format!("No containers on {target}"), "Run one with docker run or docker compose up in Terminal and it shows up here.")
        },
        "empty-not-target" => Screen {
            primary: Some(("Use work for docker", Go::Nothing)),
            secondary: Some(("New Container", Go::New)),
            ..s("containers.empty", "box", "No containers on work", "docker commands in Terminal go to default, so docker run won't show up here.")
        },
        "engine-off.none" | "no-machine" => Screen {
            primary: Some(("Create Default Machine", Go::Nothing)),
            secondary: Some(("Customize…", Go::Nothing)),
            secondary_first: true,
            foot: Some("2 CPUs · 4 GB memory limit · 100 GB disk limit\nabout 300 MB to download, 1 to 5 minutes"),
            ..s("containers.no-machine", "power", "No Colima machine yet", "Docker runs inside a Colima machine. Create the default one to start using docker.")
        },
        "engine-off.stopped" => Screen {
            primary: Some(("Start default", Go::Nothing)),
            secondary: Some(("Machines…", Go::Nothing)),
            note: Some(("work is running.", "Show work")),
            ..s("containers.machine-stopped", "power", "default is stopped", "Docker runs inside this machine. Start it to see your containers.")
        },
        "machine-stopped" => Screen {
            primary: Some(("Start default", Go::Nothing)),
            secondary: Some(("Machines…", Go::Nothing)),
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
            primary: Some(("Try Again", Go::Reload)),
            secondary: Some(("Machines…", Go::Nothing)),
            ..s("containers.engine-failed", "power", "default didn't start", "the virtual machine could not start.")
        },
        "machine-stopping" => Screen {
            primary: Some(("Open Machines", Go::Nothing)),
            ..s("containers.machine-stopping", "power", "Stopping default…", "Its containers show again when it is started.")
        },
        "machines-error" => Screen {
            warn: true,
            primary: Some(("Try Again", Go::Reload)),
            ..s("containers.machines-error", "triangle-alert", "Could not read the machines", "fake colima fails every command (scenario error) Run colima list in a terminal for the full output")
        },
        "no-colima" => {
            // The words come from one place (`desk_model::install_colima_words`): Homebrew with its command to copy on a Mac, a
            // package-manager sentence without a command chip anywhere else.
            let (line, code) = install_words(desk_model::install_colima_words());
            Screen {
                primary: Some(("Check Again", Go::Reload)),
                code,
                ..s("containers.no-colima", "box", "Colima is not installed", &line)
            }
        }
        _ => return None,
    })
}

/// The install sentence as the screen shows it: the words, and the command to copy when the sentence ends in one
/// ("Install it with Homebrew: brew install colima" is the line "Install it with Homebrew:" and the command).
fn install_words(words: &'static str) -> (String, Option<&'static str>) {
    match words.split_once(": ") {
        Some((line, command)) => (format!("{line}:"), Some(command)),
        None => (words.to_string(), None),
    }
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
            primary: Some(("Try Again", Go::Reload)),
            ..Screen::plain("containers.error", "triangle-alert", title, hint)
        };
        sc.secondary = None;
        self.draw_screen(sc, window, cx)
    }

    fn draw_screen(
        &mut self,
        sc: Screen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let tile_bg = if sc.warn {
            theme.color(&color::ORANGE_BG)
        } else {
            theme.color(&color::FILL)
        };
        let tile_ink = if sc.warn {
            theme.color(&color::ORANGE_INK)
        } else {
            theme.color(&color::TEXT2)
        };
        let progressing = sc.progress.is_some();
        let tile_bg = if progressing {
            theme.color(&color::ACCENT_SOFT)
        } else {
            tile_bg
        };
        let tile_ink = if progressing {
            theme.color(&color::ACCENT)
        } else {
            tile_ink
        };
        let go = |this: &mut Self, g: Go, cx: &mut Context<Self>| match g {
            Go::New => this.dispatch(ContainersAction::OpenNew(None), cx),
            Go::Reload if this.env.no_target.is_some() => this
                .env
                .toolbar
                .navigator()
                .open(desk_state::NavigationRequest::reload_targets()),
            Go::Reload => this.dispatch(ContainersAction::Load, cx),
            Go::Nothing => {}
        };
        let mut buttons = div().flex().items_center().gap(px(metrics::S12));
        let secondary_first = sc.secondary_first;
        let mut primary_button = None;
        if let Some((label, g)) = sc.primary {
            primary_button = Some(
                Button::new("containers.screen.primary", ButtonRole::Primary)
                    .size(ButtonSize::Large)
                    .label(label)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| go(this, g, cx)))
                    .build(window, cx)
                    .test_id("containers.screen.primary")
                    .text(label),
            );
        }
        if !secondary_first {
            if let Some(b) = primary_button.take() {
                buttons = buttons.child(b);
            }
        }
        if let Some((label, g)) = sc.secondary {
            buttons = buttons.child(
                Button::new(
                    "containers.screen.secondary",
                    if secondary_first {
                        ButtonRole::Secondary
                    } else {
                        ButtonRole::Plain
                    },
                )
                .size(ButtonSize::Large)
                .label(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| go(this, g, cx)))
                .build(window, cx)
                .test_id("containers.screen.secondary")
                .text(label),
            );
        }
        if let Some(b) = primary_button.take() {
            buttons = buttons.child(b);
        }
        let has_buttons = sc.primary.is_some() || sc.secondary.is_some();
        let mut col = div()
            .max_w(px(560.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(metrics::S12))
            .child(
                div()
                    .size(px(36.0))
                    .rounded(px(10.0))
                    .bg(tile_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(sc.glyph, 18.0, tile_ink)),
            )
            .child(
                text_style(div(), TextStyle::Title)
                    .text_color(theme.color(&color::TEXT))
                    .text_center()
                    .child(sc.title.clone()),
            );
        if !sc.line.is_empty() {
            col = col.child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .text_center()
                    .child(sc.line.clone()),
            );
        }
        if let Some(p) = sc.progress {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S4))
                    .child(icon("loader", 12.0, theme.color(&color::ACCENT)))
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT2))
                            .child(p),
                    ),
            );
        }
        if let Some((text, link)) = sc.note {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S12))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::TEXT2))
                            .child(text),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .text_color(theme.color(&color::ACCENT))
                            .child(link),
                    ),
            );
        }
        if let Some(code) = sc.code {
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .pl(px(metrics::S12))
                    .pr(px(metrics::S4))
                    .py(px(metrics::S4))
                    .rounded(px(8.0))
                    .bg(theme.color(&color::PAGE))
                    .child(
                        text_style(div(), TextStyle::Mono)
                            .text_color(theme.color(&color::TEXT))
                            .child(code),
                    )
                    .child(
                        Button::new("containers.screen.copy", ButtonRole::Secondary)
                            .size(ButtonSize::Small)
                            .glyph("copy")
                            .label("Copy")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.dispatch(
                                    ContainersAction::Copy {
                                        label: "command".into(),
                                        text: code.to_string(),
                                    },
                                    cx,
                                )
                            }))
                            .build(window, cx)
                            .test_id("containers.screen.copy"),
                    ),
            );
        }
        if has_buttons {
            col = col.child(buttons);
        }
        if let Some(f) = sc.foot {
            col = col.child(
                text_style(div(), TextStyle::Caption)
                    .text_color(theme.color(&color::TEXT3))
                    .text_center()
                    .child(f),
            );
        }
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(col)
            .test_id(sc.id)
            .text(sc.title.clone())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_ctrlist_98_the_install_words_follow_the_os_and_only_a_mac_has_a_command_chip() {
        let (line, code) = install_words(desk_model::INSTALL_COLIMA_MAC);
        assert_eq!(line, "Install it with Homebrew:");
        assert_eq!(code, Some("brew install colima"));
        let (line, code) = install_words(desk_model::INSTALL_COLIMA_LINUX);
        assert_eq!(line, desk_model::INSTALL_COLIMA_LINUX);
        assert_eq!(code, None);
        assert!(!line.contains("brew"));
        // The screen takes the words of the OS it runs on.
        let sc = screen_of("no-colima", "default").unwrap();
        let (want, chip) = install_words(desk_model::install_colima_words());
        assert_eq!((sc.line.as_str(), sc.code), (want.as_str(), chip));
    }
}
