// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The one full-page screen of the app (finding N12): a tile, a title, a line, buttons and a quiet foot line. Containers, Images, Monitor
//! and every page that has no target to show draw the screen [`for_no_target`] gives, so one world looks the same on each page (the
//! Swift `containers.no-colima`, `containers.machines-error` and `containers.no-machine`). A page maps [`Go`] to its own action.

use castle_kit::symbols::Weight;
use castle_kit::{
    icon, test_id::TestIdExt as _, text_style, Button, ButtonRole, ButtonSize, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::shell::{NoTarget, NoticeAction, PageNotice};
use gpui::App;
use gpui::{div, prelude::*, px, AnyElement, ClickEvent, Window};
use std::rc::Rc;

/// A press of a button, as the page answers it.
pub type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What a button does; the page that draws the screen decides how (the same word, one meaning).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Go {
    /// The page's own main action (New Container).
    New,
    /// Read again: the targets when the shell has none, the page's list otherwise.
    Reload,
    /// Look for Colima again (after the install words).
    CheckAgain,
    /// Start the machine the screen names.
    Start,
    /// Restart the machine the screen names (its Docker does not answer, containers-list-S64).
    Restart,
    /// Open the Machines page.
    Machines,
    /// Install Colima: opens the install page ([`desk_state::shell::COLIMA_INSTALL_URL`]); the seam where a later change runs the
    /// install instead. [`draw`] carries it out itself, so no page has to.
    InstallColima,
    /// Open the list of connections, to choose another host (a notice's "Switch host"). Only the shell, which owns the list, draws a
    /// screen with it.
    SwitchHost,
    /// Turn Kubernetes on in the machine the notice names (Pods and Services on a machine with Kubernetes off). Nothing happens until
    /// the notices are built (job J3).
    EnableKubernetes,
    /// Open the Pods page (the Docker pages' notice on a cluster: "Show Pods"). Nothing happens until built (job J3).
    ShowPods,
    /// Add a cluster: the Connections page's Kubernetes tab ("Add a Cluster…"). Nothing happens until built (job J3).
    AddCluster,
    /// Copy this text.
    Copy(&'static str),
    /// A picture only.
    Nothing,
}

/// One screen: what the Swift page says.
pub struct Screen {
    pub id: String,
    pub glyph: &'static str,
    pub warn: bool,
    pub title: String,
    pub line: String,
    /// The secondary button stands left of the primary one (the suggested action ends the row).
    pub secondary_first: bool,
    pub primary: Option<(String, Go)>,
    pub secondary: Option<(String, Go)>,
    pub foot: Option<String>,
    /// A line above the buttons with a link ('work is running.' 'Show work').
    pub note: Option<(&'static str, &'static str)>,
    /// A command to copy (a chip with a Copy button).
    pub code: Option<&'static str>,
    /// A line of working progress ("Starting Docker… 0:12").
    pub progress: Option<&'static str>,
    /// The SSH host this screen is the install page for (Machines on a host without Colima): [`draw`] shows the install view in its place.
    /// The install page in place of this screen: `Some(None)` for this computer, `Some(Some(host))` for an SSH host.
    pub install_host: Option<Option<String>>,
}

impl Screen {
    pub fn plain(id: impl Into<String>, glyph: &'static str, title: &str, line: &str) -> Self {
        Screen {
            id: id.into(),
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
            install_host: None,
        }
    }
}

/// The install sentence as the screen shows it: the words, and the command to copy when the sentence ends in one
/// ("Install it with Homebrew: brew install colima" is the line "Install it with Homebrew:" and the command).
pub fn install_words(words: &'static str) -> (String, Option<&'static str>) {
    match words.split_once(": ") {
        Some((line, command)) => (format!("{line}:"), Some(command)),
        None => (words.to_string(), None),
    }
}

/// "No Colima machine yet": Create Default Machine ends the row, Customize… stands left of it.
pub fn no_machine(id: impl Into<String>) -> Screen {
    Screen {
        primary: Some(("Create Default Machine".into(), Go::Machines)),
        secondary: Some(("Customize…".into(), Go::Machines)),
        secondary_first: true,
        foot: Some("2 CPUs · 4 GB memory limit · 100 GB disk limit\nabout 300 MB to download, 1 to 5 minutes".into()),
        ..Screen::plain(id, "power", "No Colima machine yet", "Docker runs inside a Colima machine. Create the default one to start using docker.")
    }
}

/// "Could not read the machines": the orange warning tile and a green Try Again.
pub fn machines_error(id: impl Into<String>, line: &str) -> Screen {
    Screen {
        warn: true,
        primary: Some(("Try Again".into(), Go::Reload)),
        ..Screen::plain(id, "triangle-alert", "Could not read the machines", line)
    }
}

/// "Colima is not installed": the install words of the OS (a command chip only where the words end in one), the Install Colima button
/// that ends the row and Check Again beside it.
pub fn no_colima(id: impl Into<String>) -> Screen {
    let (line, code) = install_words(desk_model::install_colima_words());
    Screen {
        primary: Some(("Install Colima".into(), Go::InstallColima)),
        secondary: Some(("Check Again".into(), Go::CheckAgain)),
        secondary_first: true,
        code,
        ..Screen::plain(id, "box", "Colima is not installed", &line)
    }
}

/// The screen for a reason there is no target (`NoTarget`), on the page `page` (its id prefix: `images` gives `images.no-colima`).
/// `None` while the targets are still being read: the page's own loading line stands.
pub fn for_no_target(why: &NoTarget, page: &str) -> Option<Screen> {
    // A Docker page on a cluster has its own notice (the stub has none yet).
    if let Some(screen) = crate::notices::docker_page_on_cluster(why, page) {
        return Some(screen);
    }
    let id = format!("{page}.{}", why.screen());
    match why {
        NoTarget::Loading => None,
        NoTarget::MachinesFailed(e) => {
            let line = match &e.recovery {
                Some(r) => format!("{} {r}", e.message),
                None => e.message.clone(),
            };
            Some(machines_error(id, &line))
        }
        NoTarget::NoMachine => Some(no_machine(id)),
        NoTarget::NoColima => Some(no_colima(id)),
    }
}

fn go_of(action: NoticeAction) -> Go {
    match action {
        NoticeAction::InstallColima => Go::InstallColima,
        NoticeAction::SwitchHost => Go::SwitchHost,
    }
}

/// The notice of a page the chosen target cannot show (`PageNotice`): the tile, the title that says why, one line and the way out.
/// The id is `<page>.notice.<reason>`, its buttons `<page>.notice.primary` and `.secondary`.
pub fn notice(n: &PageNotice) -> Screen {
    use desk_state::shell::{NoticeReason, ShellPage};
    // Machines on a cluster (spec install-S19) and on a host without Colima (install-S11: the install page itself).
    if n.page == ShellPage::Machines && n.reason == NoticeReason::NoColima {
        if n.noun == "cluster" {
            return Screen {
                primary: Some(("Switch Host…".into(), Go::SwitchHost)),
                ..Screen::plain(
                    n.id(),
                    "box",
                    &format!("{} is a cluster", n.target),
                    "Machines are the Colima machines of a computer. Switch to this computer or an SSH host to see them.",
                )
            };
        }
        return Screen {
            // `None` inside: this computer (the install runs here), else the SSH host by name.
            install_host: Some((!n.local).then(|| n.target.clone())),
            ..Screen::plain(
                n.id(),
                "box",
                &format!(
                    "Colima is not installed on {}",
                    if n.local {
                        "this computer".to_string()
                    } else {
                        n.target.clone()
                    }
                ),
                "",
            )
        };
    }
    Screen {
        primary: Some((n.primary().label().into(), go_of(n.primary()))),
        secondary: n.secondary().map(|a| (a.label().into(), go_of(a))),
        secondary_first: n.secondary().is_some(),
        ..Screen::plain(n.id(), notice_glyph(n.glyph()), &n.title(), &n.line())
    }
}

/// The SF Symbol of a notice's tile where the Swift app draws another one than the id's own: Kubernetes is `circle.hexagongrid`
/// (the Pods sidebar row, `Sidebar.swift:50`), Docker is `shippingbox` (the Containers empty pages).
fn notice_glyph(glyph: &'static str) -> &'static str {
    match glyph {
        "compass" => "compass:circle.hexagongrid",
        "layers" => "layers:shippingbox",
        g => g,
    }
}

/// "<machine> is stopped": Start ends the row, Machines… is a plain button beside it. `line` is the sentence under the title.
pub fn stopped(id: impl Into<String>, machine: &str, line: &str) -> Screen {
    Screen {
        primary: Some((format!("Start {machine}"), Go::Start)),
        secondary: Some(("Machines…".into(), Go::Machines)),
        ..Screen::plain(id, "power", &format!("{machine} is stopped"), line)
    }
}

/// A Docker engine that is not a Colima machine and does not answer: "arcbox is not running", "Open arcbox, then Try Again", and a Try
/// Again that reads again. No Start: this app starts Colima's machines only, and never says "the machine" for another engine (fr2 F1).
/// `target` is the page's target id (`docker/unix:///…/docker.sock`, `docker/ssh://…`).
pub fn not_running(id: impl Into<String>, target: &str) -> Screen {
    let (title, line) = desk_model::engine_names::not_running_words(target);
    Screen {
        primary: Some(("Try Again".into(), Go::Reload)),
        ..Screen::plain(id, "power", &title, &line)
    }
}

/// A running Colima machine whose Docker does not answer (containers-list-S64): "Docker in default is not answering", what to do, a
/// green Restart and a Try Again; the socket path and the system's reason only as the quiet line under them.
pub fn not_answering(id: impl Into<String>, machine: &str, detail: &str) -> Screen {
    let (title, line) = desk_model::engine_names::not_answering_words(machine);
    Screen {
        warn: true,
        primary: Some((format!("Restart {machine}"), Go::Restart)),
        secondary: Some(("Try Again".into(), Go::Reload)),
        secondary_first: true,
        foot: Some(detail.to_string()),
        ..Screen::plain(id, "triangle-alert", &title, &line)
    }
}

/// Is this target a Colima machine (`colima/<name>`)? Only those are started by the app and called "the machine".
pub fn is_colima_machine(target: &str) -> bool {
    target.starts_with("colima/")
}

/// "Starting <machine>…" with its working line.
pub fn starting(id: impl Into<String>, machine: &str) -> Screen {
    Screen {
        progress: Some("Starting Docker…"),
        ..Screen::plain(id, "power", &format!("Starting {machine}…"), "")
    }
}

/// "<machine> didn't start".
pub fn start_failed(id: impl Into<String>, machine: &str) -> Screen {
    Screen {
        primary: Some(("Try Again".into(), Go::Start)),
        secondary: Some(("Machines…".into(), Go::Machines)),
        ..Screen::plain(
            id,
            "power",
            &format!("{machine} didn't start"),
            "Colima stopped before Docker was running.",
        )
    }
}

/// A list that could not be read ("Images are not available"): the warning tile, the message, the cause as a quiet line and Try Again.
pub fn list_error(
    id: impl Into<String>,
    title: &str,
    line: &str,
    detail: Option<String>,
) -> Screen {
    Screen {
        warn: true,
        primary: Some(("Try Again".into(), Go::Reload)),
        foot: detail.filter(|d| d != line),
        ..Screen::plain(id, "triangle-alert", title, line)
    }
}

/// Draws `sc` as the whole body of a page. `prefix` names the buttons (`<prefix>.primary`, `.secondary`, `.copy`); `go` is the page's
/// answer to a press.
pub fn draw(
    sc: Screen,
    prefix: &str,
    window: &mut Window,
    cx: &mut App,
    press: &dyn Fn(Go) -> Press,
) -> AnyElement {
    if let Some(host) = sc.install_host.as_ref() {
        if let Some(view) = crate::install::host_notice(host.as_deref(), window, cx) {
            return div()
                .size_full()
                .child(view)
                .test_id(sc.id.clone())
                .text(sc.title.clone())
                .into_any_element();
        }
    }
    let theme = cx.theme();
    // Install Colima is the same on every page: it opens the Machines page, where the install page is.
    let press = |g: Go| -> Press {
        match g {
            // The shell is the window's root: its navigator opens Machines, whichever page drew this screen.
            Go::InstallColima => Rc::new(|_, window, cx| {
                if let Some(Some(shell)) = window.root::<crate::Shell>() {
                    shell
                        .read(cx)
                        .navigator()
                        .open(desk_state::NavigationRequest::page(
                            desk_state::app::Page::Machines,
                        ));
                }
            }),
            // The notices' new buttons (job J3) do nothing until they are built.
            Go::EnableKubernetes | Go::ShowPods | Go::AddCluster => Rc::new(|_, _, _| {}),
            g => press(g),
        }
    };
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
    let mut buttons = div().flex().items_center().gap(px(metrics::S12));
    let has_buttons = sc.primary.is_some() || sc.secondary.is_some();
    let secondary_first = sc.secondary_first;
    let mut primary_button = None;
    if let Some((label, g)) = sc.primary {
        primary_button = Some(
            Button::new(format!("{prefix}.primary"), ButtonRole::Primary)
                .size(ButtonSize::Large)
                .label(label.clone())
                .on_click({
                    let click = press(g);
                    move |e, w, a| click(e, w, a)
                })
                .build(window, cx)
                .test_id(format!("{prefix}.primary"))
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
                format!("{prefix}.secondary"),
                if secondary_first {
                    ButtonRole::Secondary
                } else {
                    ButtonRole::Plain
                },
            )
            .size(ButtonSize::Large)
            .label(label.clone())
            .on_click({
                let click = press(g);
                move |e, w, a| click(e, w, a)
            })
            .build(window, cx)
            .test_id(format!("{prefix}.secondary"))
            .text(label),
        );
    }
    if let Some(b) = primary_button.take() {
        buttons = buttons.child(b);
    }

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
                // Swift's tiles are 44 and 56 pt (the engine-off page: symbol 20 medium; `ErrorScreen`: 28 regular); this one is 36, so the
                // symbol keeps the Swift proportion (20 * 36/44, 28 * 36/56) and the box is unchanged.
                .child(if sc.warn {
                    icon(sc.glyph, 18.0, tile_ink)
                        .point(18.0)
                        .weight(Weight::Regular)
                } else {
                    icon(sc.glyph, 18.0, tile_ink)
                        .point(16.4)
                        .weight(Weight::Medium)
                }),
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
                // Swift draws a `ProgressView` spinner here (`StepProgressView.swift:96`), not a symbol.
                .child(icon("loader", 12.0, theme.color(&color::ACCENT)).lucide())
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
                    Button::new(format!("{prefix}.copy"), ButtonRole::Secondary)
                        .size(ButtonSize::Small)
                        .glyph("copy")
                        .label("Copy")
                        .on_click({
                            let click = press(Go::Copy(code));
                            move |e, w, a| click(e, w, a)
                        })
                        .build(window, cx)
                        .test_id(format!("{prefix}.copy")),
                ),
        );
    }
    if has_buttons {
        col = col.child(buttons);
    }
    if let Some(f) = sc.foot.clone() {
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
        .test_id(sc.id.clone())
        .text(sc.title.clone())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_model::DeskError;

    #[test]
    fn case_ctrlist_98_the_install_words_follow_the_os_and_only_a_mac_has_a_command_chip() {
        let (line, code) = install_words(desk_model::INSTALL_COLIMA_MAC);
        assert_eq!(line, "Install it with Homebrew:");
        assert_eq!(code, Some("brew install colima"));
        let (line, code) = install_words(desk_model::INSTALL_COLIMA_LINUX);
        assert_eq!(line, desk_model::INSTALL_COLIMA_LINUX);
        assert_eq!(code, None);
        assert!(!line.contains("brew"));
        let sc = no_colima("x.no-colima");
        let (want, chip) = install_words(desk_model::install_colima_words());
        assert_eq!((sc.line.as_str(), sc.code), (want.as_str(), chip));
    }

    #[test]
    fn case_shell_98_the_install_colima_button_opens_the_install_page() {
        // The one button of every "Colima is not installed" screen is `Go::InstallColima`, which `draw` answers itself with the
        // install page; a notice's primary on Machines and Commands is the same button.
        assert_eq!(no_colima("x").primary.map(|p| p.1), Some(Go::InstallColima));
        assert!(
            desk_state::shell::COLIMA_INSTALL_URL.starts_with("https://github.com/abiosoft/colima")
        );
        let sc = for_no_target(&NoTarget::NoColima, "machines").unwrap();
        assert_eq!(sc.id, "machines.no-colima");
        let n = desk_state::shell::PageNotice {
            page: desk_state::shell::ShellPage::Machines,
            reason: desk_state::shell::NoticeReason::NoColima,
            target: "prod-1".into(),
            noun: "host",
            local: false,
        };
        let sc = notice(&n);
        assert_eq!(sc.id, "machines.notice.no-colima");
        // v0.3 (O2): on a host the page is the install page itself, named for the host; its buttons are the page's own.
        assert_eq!(sc.title, "Colima is not installed on prod-1");
        assert_eq!(sc.install_host, Some(Some("prod-1".to_string())));
        // This computer's own engine (the owner's qnix1: Docker on a local socket, no Colima): the install runs here, not over ssh to a
        // host named "Docker" ("Docker is not an SSH host Colima Desk knows" before).
        let here = desk_state::shell::PageNotice {
            target: desk_state::shell::THIS_COMPUTER.into(),
            local: true,
            ..n.clone()
        };
        let sc = notice(&here);
        assert_eq!(sc.title, "Colima is not installed on this computer");
        assert_eq!(sc.install_host, Some(None));
        // Commands keeps the notice with the one button, which opens Machines.
        let n = desk_state::shell::PageNotice {
            page: desk_state::shell::ShellPage::Commands,
            ..n
        };
        let sc = notice(&n);
        assert_eq!(sc.title, "This host has no Colima");
        assert_eq!(
            sc.primary,
            Some(("Install Colima".to_string(), Go::InstallColima))
        );
        assert_eq!(
            sc.secondary,
            Some(("Switch host".to_string(), Go::SwitchHost))
        );
        assert!(sc.secondary_first, "the suggested action ends the row");
    }

    /// Finding N12: Containers, Images and Monitor take the screen from here, so the icon, the words and the button order are one.
    #[test]
    fn case_ctrlist_98_one_screen_per_reason_there_is_no_target_with_the_swift_icon_words_and_button_order(
    ) {
        assert!(for_no_target(&NoTarget::Loading, "images").is_none());
        let none = for_no_target(&NoTarget::NoMachine, "images").unwrap();
        assert_eq!(none.id, "images.no-machine");
        assert_eq!(none.title, "No Colima machine yet");
        assert!(none.secondary_first, "Customize… left, the primary right");
        assert_eq!(
            none.primary.as_ref().map(|p| p.0.as_str()),
            Some("Create Default Machine")
        );
        assert_eq!(
            none.secondary.as_ref().map(|p| p.0.as_str()),
            Some("Customize…")
        );
        let failed = for_no_target(
            &NoTarget::MachinesFailed(DeskError::new(desk_model::ErrorCode::Unknown, "boom")),
            "monitor",
        )
        .unwrap();
        assert_eq!((failed.glyph, failed.warn), ("triangle-alert", true));
        assert_eq!(
            failed.primary.as_ref().map(|p| p.0.as_str()),
            Some("Try Again")
        );
        assert_eq!(failed.line, "boom");
        let missing = for_no_target(&NoTarget::NoColima, "containers").unwrap();
        assert_eq!(missing.title, "Colima is not installed");
        assert_eq!(
            missing.primary.as_ref().map(|p| p.0.as_str()),
            Some("Install Colima")
        );
        assert_eq!(
            missing.secondary.as_ref().map(|p| p.0.as_str()),
            Some("Check Again")
        );
        assert!(missing.secondary_first);
    }
}
