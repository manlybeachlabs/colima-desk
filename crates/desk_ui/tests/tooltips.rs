// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The guard of the owner's rule (2026-12-17: "these actions are not clear, we should have tooltip on all button with icon only show on
//! hover"): on every page, in every state it can draw, no control of the kit that shows only an icon is drawn without tooltip words.
//! A new icon-only button without a `.tip(..)` fails here and names its id.

use castle_kit::{test_id, tooltip, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, TestAppContext};
use std::time::Duration;

fn icon_only_without_tip(
    app: &mut TestAppContext,
    world: &str,
    page: PageId,
    state: Option<&str>,
) -> Vec<String> {
    test_id::enable();
    tooltip::audit_icon_only(true);
    app.executor().allow_parking();
    app.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
    });
    let world = World::load(world).unwrap().with_delay(Duration::ZERO);
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: None,
        state: state.map(String::from),
    };
    let (_shell, cx) = app.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    for _ in 0..8 {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
    let window = cx.update(|window, _| window.window_handle().window_id().as_u64());
    tooltip::clear_icon_only_audit(window);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    tooltip::icon_only_without_tip(window)
}

/// The states worth drawing for this rule: each page as it opens, and the states that bring up a detail pane, a tab, a menu or a sheet
/// (every icon-only control sits in one of those). Every named state of every page would take minutes in a debug build.
const SWEEP: &[(&str, &[&str])] = &[
    (
        "containers",
        &[
            "selected",
            "multi",
            "hover",
            "tab-logs",
            "logs-following",
            "logs-paused",
            "terminal-shell",
            "stats-live",
            "files-list",
            "new-sheet",
        ],
    ),
    (
        "images",
        &["list-selected", "files-tab", "terminal-tab", "pull-form"],
    ),
    ("volumes", &["selected", "files-tab", "sheet-new"]),
    ("networks", &["selected", "create-sheet"]),
    (
        "machines",
        &[
            "list-selected-stopped",
            "logs",
            "stats",
            "terminal",
            "new-filled",
        ],
    ),
    (
        "pods",
        &[
            "pod-selected",
            "pod-logs",
            "pod-terminal",
            "pod-stats",
            "pod-info",
            "pod-exec",
            "pod-events",
            "pod-yaml",
        ],
    ),
    ("services", &["service-selected"]),
    ("monitor", &["selected", "frequency-menu"]),
    (
        "connections",
        &["select-nas", "select-several", "menu-more", "add-ssh"],
    ),
    ("settings", &["general-updates"]),
    ("first-run", &["all-ready", "install-run"]),
];

/// Every page as it opens, over the busy fake world, and the states of [`SWEEP`].
#[gpui::test]
fn case_tip_01_every_icon_only_control_of_every_page_has_a_tooltip(app: &mut TestAppContext) {
    let mut found: Vec<String> = vec![];
    for page in PageId::ALL {
        let mut states: Vec<Option<&str>> = vec![None];
        if let Some((_, named)) = SWEEP.iter().find(|(id, _)| *id == page.id()) {
            states.extend(named.iter().map(|s| Some(*s)));
        }
        for state in states {
            let missing = icon_only_without_tip(app, "busy-20", page, state);
            if !missing.is_empty() {
                found.push(format!(
                    "{} ({}): {}",
                    page.id(),
                    state.unwrap_or("default"),
                    missing.join(", ")
                ));
            }
        }
    }
    assert!(
        found.is_empty(),
        "icon-only controls with no tooltip words:\n{}",
        found.join("\n")
    );
}

// ---- the lint over the sources ----

fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The `Button::new(..)` chains of a source text that draw an icon (`.glyph(..)`) and no words (`.label(..)`) and carry no `.tip(..)`:
/// the part of the chain from `Button::new(` to its `.build(` or `.into_any_element()`.
fn icon_only_buttons_without_tip(text: &str) -> Vec<usize> {
    let mut found = vec![];
    let mut from = 0;
    while let Some(at) = text[from..].find("Button::new(") {
        let start = from + at;
        from = start + 1;
        let rest = &text[start..];
        let end = [
            "\n                .build(",
            ".build(window",
            ".build(",
            ".into_any_element()",
        ]
        .iter()
        .filter_map(|m| rest.find(m))
        .min()
        .unwrap_or(rest.len().min(1500));
        let chain = &rest[..end];
        if chain.contains(".glyph(")
            && !chain.contains(".label(")
            && !chain.contains(".tip(")
            && !chain.contains("b.label(")
        {
            found.push(text[..start].matches('\n').count() + 1);
        }
    }
    found
}

/// The rule holds in the sources too, not only on the pages the sweep draws: a `Button` that draws an icon and no words is built with
/// `.tip(..)`. (A button that gets its words later, as the Logs bar's `compact` ones do, says so with `.tip(..)` as well.)
#[test]
fn case_tip_02_no_icon_only_button_is_written_without_a_tip() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![];
    rust_files(&root.join("src"), &mut files);
    rust_files(&root.join("../castle_kit/src"), &mut files);
    let mut found = vec![];
    for file in files {
        let name = file.to_string_lossy().to_string();
        if name.ends_with("tests.rs") || name.contains("/tests/") || name.ends_with("button.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        // the unit tests at the foot of a file draw buttons of their own
        let text = text.split("#[cfg(test)]").next().unwrap_or("");
        for line in icon_only_buttons_without_tip(text) {
            found.push(format!("{name}:{line}"));
        }
    }
    assert!(
        found.is_empty(),
        "Button::new(..).glyph(..) with no label and no .tip(..):\n{}",
        found.join("\n")
    );
}

#[test]
fn case_tip_02_the_lint_sees_a_button_without_a_tip() {
    let bad = "let b = Button::new(\"x\", ButtonRole::Icon)\n    .glyph(\"copy\")\n    .on_click(f)\n    .build(window, cx);";
    assert_eq!(icon_only_buttons_without_tip(bad), vec![1]);
    let tipped =
        "Button::new(\"x\", ButtonRole::Icon).glyph(\"copy\").tip(\"Copy\").build(window, cx)";
    assert!(icon_only_buttons_without_tip(tipped).is_empty());
    let labelled = "Button::new(\"x\", ButtonRole::Secondary).glyph(\"copy\").label(\"Copy\").build(window, cx)";
    assert!(icon_only_buttons_without_tip(labelled).is_empty());
}
