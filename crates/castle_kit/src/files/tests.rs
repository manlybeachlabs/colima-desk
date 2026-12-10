// Colima Desk's own: written for castle_kit (MIT).
//! The file browser: the rules without GPUI (path line, sorting, links, preview decision, sizes) and the drawn view (rows, states,
//! clicks, keys and the context menu reported as events).

use super::*;
use crate::{test_id, Theme};
use castle_tokens::Appearance;
use gpui::{
    div, point, prelude::*, px, size, Context, Entity, IntoElement, Modifiers, MouseButton, Render,
    TestAppContext, VisualTestContext, Window,
};
use std::{cell::RefCell, rc::Rc};

// ---- the rules

fn file(path: &str, size: i64) -> FileNode {
    FileNode::new(path, NodeKind::File).size(size)
}

#[test]
fn the_path_line_has_a_root_and_one_part_per_folder() {
    let names = |p: &str| -> Vec<String> { crumbs(p).into_iter().map(|c| c.name).collect() };
    assert_eq!(names("/"), ["/"]);
    assert_eq!(names("/var/log/nginx"), ["/", "var", "log", "nginx"]);
    assert_eq!(crumbs("/var/log")[2].path, "/var/log");
    // From a volume root the parts above it are not offered.
    let in_volume: Vec<String> = crumbs_in("/volume/data/x", "/volume")
        .into_iter()
        .map(|c| c.path)
        .collect();
    assert_eq!(in_volume, ["/volume", "/volume/data", "/volume/data/x"]);
    assert!(is_inside("/volume/a", "/volume"));
    assert!(is_inside("/volume", "/volume"));
    assert!(!is_inside("/volumes/a", "/volume"));
    assert_eq!(parent_of("/a/b/c"), "/a/b");
    assert_eq!(parent_of("/a"), "/");
    assert_eq!(parent_of("/"), "/");
}

#[test]
fn links_resolve_against_their_own_folder() {
    let link = |path: &str, target: &str| FileNode::new(path, NodeKind::Link).link(target);
    assert_eq!(
        resolve_link(&link("/etc/localtime", "/usr/share/zoneinfo/UTC")).as_deref(),
        Some("/usr/share/zoneinfo/UTC")
    );
    assert_eq!(
        resolve_link(&link("/usr/bin/sh", "../lib/./dash")).as_deref(),
        Some("/usr/lib/dash")
    );
    assert_eq!(resolve_link(&link("/a/b", "c")).as_deref(), Some("/a/c"));
    assert_eq!(resolve_link(&FileNode::new("/a/b", NodeKind::Link)), None);
}

#[test]
fn folders_come_first_and_names_sort_like_finder() {
    let nodes = vec![
        file("/x/file10", 5),
        FileNode::new("/x/Zed", NodeKind::Folder),
        file("/x/file2", 50),
        file("/x/Alpha.txt", 1),
        FileNode::new("/x/beta", NodeKind::Folder),
    ];
    let names = |v: Vec<FileNode>| -> Vec<String> { v.into_iter().map(|n| n.name).collect() };
    assert_eq!(
        names(sort_nodes(&nodes, SortColumn::Name, true)),
        ["beta", "Zed", "Alpha.txt", "file2", "file10"]
    );
    assert_eq!(
        names(sort_nodes(&nodes, SortColumn::Name, false)),
        ["Zed", "beta", "file10", "file2", "Alpha.txt"]
    );
    assert_eq!(
        names(sort_nodes(&nodes, SortColumn::Size, false)),
        ["beta", "Zed", "file2", "file10", "Alpha.txt"]
    );
}

#[test]
fn a_preview_is_decided_before_any_byte_is_read() {
    assert_eq!(preview_decision(&file("/a", 10)), PreviewDecision::Read);
    assert!(matches!(
        preview_decision(&file("/a", PREVIEW_LIMIT as i64 + 1)),
        PreviewDecision::NoPreview(m) if m.starts_with("Too big to preview")
    ));
    assert!(matches!(
        preview_decision(&FileNode::new("/d", NodeKind::Folder)),
        PreviewDecision::NoPreview(m) if m == "This is a folder"
    ));
    assert!(matches!(
        preview_decision(&FileNode::new("/l", NodeKind::Link).link("/t")),
        PreviewDecision::NoPreview(m) if m == "This is a link to /t"
    ));
    assert_eq!(text_of(b"hello\n").as_deref(), Some("hello\n"));
    assert_eq!(text_of(b"a\0b"), None);
    assert_eq!(text_of(&[0xff, 0xfe]), None);
}

#[test]
fn sizes_and_kinds_are_said_the_way_the_swift_app_says_them() {
    assert_eq!(format_size(0), "0 KB");
    assert_eq!(format_size(612_000), "612 KB");
    assert_eq!(format_size(1_500_000), "1.5 MB");
    assert_eq!(format_size(19_800_000_000), "19.8 GB");
    assert_eq!(format_size(2_000_000_000_000), "2 TB");
    assert_eq!(kind_word(NodeKind::Folder), "Folder");
    assert_eq!(kind_word(NodeKind::Link), "Symlink");
    assert_eq!(kind_word(NodeKind::File), "File");
}

// ---- the drawn view

type Events = Rc<RefCell<Vec<FilesEvent>>>;

struct Host {
    state: Entity<FilesViewState>,
    data: Rc<RefCell<FilesData>>,
    events: Rc<RefCell<Vec<FilesEvent>>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let events = self.events.clone();
        div().size_full().child(FilesView::new(
            "files",
            &self.state,
            self.data.borrow().clone(),
            move |e, _, _| events.borrow_mut().push(e),
        ))
    }
}

fn rows() -> Vec<FileRow> {
    vec![
        FileRow::new(
            FileNode::new("/etc", NodeKind::Folder).modified(1, "Nov 16, 2026"),
            0,
        )
        .state(FolderState::Open),
        FileRow::new(file("/etc/hosts", 1_200).modified(2, "Nov 17, 2026"), 1),
        FileRow::new(FileNode::new("/var", NodeKind::Folder), 0),
        FileRow::new(file("/motd", 70), 0),
    ]
}

fn setup(
    cx: &mut TestAppContext,
    data: FilesData,
) -> (
    Entity<Host>,
    &mut VisualTestContext,
    Rc<RefCell<FilesData>>,
    Events,
) {
    test_id::enable();
    cx.update(|app| app.set_global(Theme::new(Appearance::Light)));
    let data = Rc::new(RefCell::new(data));
    let events = Rc::new(RefCell::new(Vec::new()));
    let (d, e) = (data.clone(), events.clone());
    let (host, vcx) = cx.add_window_view(move |_, cx| Host {
        state: cx.new(FilesViewState::new),
        data: d,
        events: e,
    });
    vcx.simulate_resize(size(px(900.0), px(560.0)));
    vcx.run_until_parked();
    (host, vcx, data, events)
}

fn bounds(id: &str) -> Option<(f32, f32, f32, f32)> {
    test_id::snapshot()
        .into_iter()
        .rev()
        .find(|e| e.id == id)
        .map(|e| (e.x, e.y, e.w, e.h))
}

fn centre(id: &str) -> gpui::Point<gpui::Pixels> {
    let (x, y, w, h) = bounds(id).unwrap_or_else(|| panic!("{id} is not drawn"));
    point(px(x + w / 2.0), px(y + h / 2.0))
}

fn redraw(vcx: &mut VisualTestContext) {
    vcx.run_until_parked();
    let window = vcx.update(|w, _| w.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    vcx.update(|w, _| w.refresh());
    vcx.run_until_parked();
}

fn loaded() -> FilesData {
    let mut d = FilesData::new("/");
    d.rows = Rc::from(rows());
    d
}

#[gpui::test]
fn rows_are_drawn_and_the_moves_are_reported(cx: &mut TestAppContext) {
    let (_host, vcx, _data, events) = setup(cx, loaded());
    redraw(vcx);
    for name in ["etc", "hosts", "var", "motd"] {
        assert!(bounds(&format!("files-row-{name}")).is_some(), "row {name}");
    }
    assert!(bounds("files-header").is_some());
    assert!(bounds("files-sort-name").is_some());
    // The indented file sits further right than its folder.
    assert!(bounds("files-row-hosts").unwrap().0 >= bounds("files-row-etc").unwrap().0);
    // A click selects, a double click opens, the triangle toggles, a header button sorts.
    vcx.simulate_click(centre("files-row-motd"), Modifiers::none());
    assert_eq!(
        events.borrow().last(),
        Some(&FilesEvent::Select("/motd".into()))
    );
    vcx.simulate_click(centre("files-toggle-var"), Modifiers::none());
    assert_eq!(
        events.borrow().last(),
        Some(&FilesEvent::Toggle("/var".into()))
    );
    vcx.simulate_click(centre("files-sort-size"), Modifiers::none());
    assert_eq!(
        events.borrow().last(),
        Some(&FilesEvent::Sort(SortColumn::Size))
    );
}

#[gpui::test]
fn the_keys_move_open_and_close(cx: &mut TestAppContext) {
    let mut d = loaded();
    d.selection = Some("/etc".into());
    let (_host, vcx, _data, events) = setup(cx, d);
    redraw(vcx);
    vcx.simulate_click(centre("files-row-etc"), Modifiers::none());
    events.borrow_mut().clear();
    vcx.simulate_keystrokes("down");
    vcx.simulate_keystrokes("left");
    vcx.simulate_keystrokes("enter");
    // The selection is the page's: it stays on "/etc" while the page has not answered.
    assert_eq!(
        events.borrow().clone(),
        vec![
            FilesEvent::Select("/etc/hosts".into()),
            FilesEvent::Toggle("/etc".into()),
            FilesEvent::Open("/etc".into()),
        ]
    );
}

#[gpui::test]
fn the_states_of_the_listing(cx: &mut TestAppContext) {
    let mut d = FilesData::new("/etc");
    d.listing = Listing::Loading;
    let (host, vcx, data, _events) = setup(cx, d);
    redraw(vcx);
    assert!(bounds("files-loading").is_some());
    *data.borrow_mut() = {
        let mut d = FilesData::new("/etc");
        d.listing = Listing::Failed("Could not read /etc.".into());
        d
    };
    host.update(vcx, |_, cx| cx.notify());
    redraw(vcx);
    assert!(bounds("files-error").is_some() || bounds("files-error-retry").is_some());
    *data.borrow_mut() = FilesData::new("/etc");
    host.update(vcx, |_, cx| cx.notify());
    redraw(vcx);
    assert!(bounds("files-empty").is_some());
    *data.borrow_mut() = {
        let mut d = loaded();
        d.truncated = true;
        d
    };
    host.update(vcx, |_, cx| cx.notify());
    redraw(vcx);
    assert!(bounds("files-truncated").is_some());
    // Away from the root there is a path line with Up.
    *data.borrow_mut() = {
        let mut d = loaded();
        d.path = "/var/log".into();
        d
    };
    host.update(vcx, |_, cx| cx.notify());
    redraw(vcx);
    assert!(bounds("files-up").is_some());
    assert!(bounds("files-crumb-1").is_some());
}

#[gpui::test]
fn a_selected_file_shows_its_preview_and_a_right_click_opens_the_menu(cx: &mut TestAppContext) {
    let mut d = loaded();
    d.selection = Some("/etc/hosts".into());
    d.preview = Preview::Text {
        text: "127.0.0.1 localhost\n".into(),
        truncated: false,
    };
    let (_host, vcx, _data, events) = setup(cx, d);
    redraw(vcx);
    assert!(bounds("files-preview").is_some());
    vcx.simulate_mouse_down(
        centre("files-row-hosts"),
        MouseButton::Right,
        Modifiers::none(),
    );
    vcx.run_until_parked();
    redraw(vcx);
    assert!(bounds("files-menu").is_some(), "the context menu opens");
    assert!(
        !events
            .borrow()
            .iter()
            .any(|e| matches!(e, FilesEvent::Menu(..))),
        "opening the menu picks nothing"
    );
}
