// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Files tab (spec S50 to S64): the kit's file browser over the reducer of `desk_state::containers_tabs::files`. The reducer reads
//! folders and previews through the `Archive` client, keeps what is open and chosen, downloads and copies; this view turns its state into
//! the kit's rows (folders first, sorted, open folders flattened under their parent) and sends the kit's events back as actions.

use super::common::{absolute_date, toast_overlay};
use super::TabContext;
use crate::runtime::EffectRunner;
use castle_kit::files::{
    sort_nodes, FileNode, FileRow, FilesData, FilesEvent, FilesMenuCommand, FilesView,
    FilesViewState, FolderState, Listing as KitListing, NodeKind, Preview as KitPreview,
    SortColumn,
};
use castle_kit::test_id::TestIdExt as _;
use desk_model::{FileEntry, FileKind};
use desk_state::containers_tabs::files::{
    reduce, Column, FilesAction, FilesState, Listing, Preview, RowCommand,
};
use desk_state::containers_tabs::Outside;
use desk_state::Deps;
use gpui::{
    div, point, prelude::*, px, AnyView, App, Context, Entity, IntoElement, Render, Window,
};

pub fn view(ctx: TabContext, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| FilesTab::new(ctx, window, cx)).into()
}

struct FilesTab {
    state: FilesState,
    runner: EffectRunner<FilesAction>,
    screen: Entity<FilesViewState>,
    open_terminal: Option<super::OpenTerminal>,
    /// A picture writes its dates in UTC, so they are the same on every machine.
    picture: bool,
}

impl Drop for FilesTab {
    /// The reads stop when the tab goes.
    fn drop(&mut self) {
        self.runner.cancel_all();
    }
}

fn kind_of(k: FileKind) -> NodeKind {
    match k {
        FileKind::File => NodeKind::File,
        FileKind::Directory => NodeKind::Folder,
        FileKind::Symlink => NodeKind::Link,
        FileKind::Other => NodeKind::Other,
    }
}

fn column_of(c: SortColumn) -> Column {
    match c {
        SortColumn::Name => Column::Name,
        SortColumn::Modified => Column::Modified,
        SortColumn::Size => Column::Size,
    }
}

fn node_of(e: &FileEntry, utc: bool) -> FileNode {
    let mut n = FileNode::new(e.path.clone(), kind_of(e.kind))
        .size(e.size)
        .mode(e.mode.clone());
    n.name = e.name.clone();
    if let Some(t) = e.modified {
        n = n.modified(t.timestamp(), absolute_date(Some(t), utc));
    }
    if let Some(l) = &e.link_target {
        n = n.link(l.clone());
    }
    n
}

/// The outline as shown: each open folder's entries under it, sorted like the top (folders first).
fn rows_of(state: &FilesState, utc: bool) -> Vec<FileRow> {
    let sort = match state.sort {
        Column::Name => SortColumn::Name,
        Column::Modified => SortColumn::Modified,
        Column::Size => SortColumn::Size,
    };
    fn add(
        entries: &[FileEntry],
        depth: u16,
        state: &FilesState,
        sort: SortColumn,
        utc: bool,
        out: &mut Vec<FileRow>,
    ) {
        let nodes: Vec<FileNode> = entries.iter().map(|e| node_of(e, utc)).collect();
        for node in sort_nodes(&nodes, sort, state.ascending) {
            let is_folder = node.kind == NodeKind::Folder;
            let path = node.path.clone();
            let row = FileRow::new(node, depth);
            if !is_folder || !state.expanded.contains(&path) {
                out.push(row);
                continue;
            }
            match state.children.get(&path) {
                None | Some(Listing::Idle) | Some(Listing::Loading) => {
                    out.push(row.state(FolderState::Loading))
                }
                Some(Listing::Failed(why)) => out.push(row.state(FolderState::Failed(why.clone()))),
                Some(Listing::Loaded(inner)) => {
                    out.push(row.state(if inner.is_empty() {
                        FolderState::Empty
                    } else {
                        FolderState::Open
                    }));
                    add(inner, depth + 1, state, sort, utc, out);
                }
            }
        }
    }
    let mut out = vec![];
    if let Listing::Loaded(entries) = &state.listing {
        add(entries, 0, state, sort, utc, &mut out);
    }
    out
}

impl FilesTab {
    fn new(ctx: TabContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _ = window;
        let c = &ctx.container;
        let picture = ctx.state.clone();
        let state = FilesState::new(ctx.target.clone(), c.id.clone(), c.name.clone(), "/", "/");
        let deps = if picture.is_some() {
            Deps::live(ctx.clients.clone()).with_test_clock()
        } else {
            Deps::live(ctx.clients.clone())
        };
        let mut tab = Self {
            state,
            runner: EffectRunner::with_deps(deps),
            screen: cx.new(FilesViewState::new),
            open_terminal: ctx.open_terminal.clone(),
            picture: picture.is_some(),
        };
        match picture {
            Some(name) => tab.draw_state(&name, cx),
            None => tab.dispatch(FilesAction::OnAppear, cx),
        }
        tab
    }

    fn dispatch(&mut self, action: FilesAction, cx: &mut Context<Self>) {
        let fx = reduce(&mut self.state, action);
        self.runner
            .run_effect(fx, cx, |this, a, cx| this.dispatch(a, cx));
        for out in std::mem::take(&mut self.state.outbox) {
            match out {
                Outside::Copy(text) => cx.write_to_clipboard(gpui::ClipboardItem::new_string(text)),
            }
        }
        if let Some(folder) = self.state.terminal_request.take() {
            if let Some(open) = self.open_terminal.clone() {
                open(folder, cx);
            }
        }
        cx.notify();
    }

    fn on_event(&mut self, ev: FilesEvent, cx: &mut Context<Self>) {
        let action = match ev {
            FilesEvent::Select(p) => FilesAction::Select(Some(p)),
            FilesEvent::Open(p) => FilesAction::Open(p),
            FilesEvent::Toggle(p) => FilesAction::Toggle(p),
            FilesEvent::Sort(c) => FilesAction::Sort(column_of(c)),
            FilesEvent::Up => FilesAction::Up,
            FilesEvent::Navigate(p) => FilesAction::Navigate(p),
            FilesEvent::Retry => FilesAction::Refresh,
            FilesEvent::Menu(p, FilesMenuCommand::CopyPath) => {
                FilesAction::RowMenu(p, RowCommand::CopyPath)
            }
            FilesEvent::Menu(p, FilesMenuCommand::Download) => {
                FilesAction::RowMenu(p, RowCommand::Download)
            }
            FilesEvent::Menu(p, FilesMenuCommand::OpenInTerminal) => {
                FilesAction::RowMenu(p, RowCommand::OpenInTerminal)
            }
        };
        self.dispatch(action, cx);
    }

    /// A picture: invented folders and files (the same on every machine), no reads.
    fn draw_state(&mut self, name: &str, cx: &mut Context<Self>) {
        use FileKind::*;
        let t = |ago: i64| desk_model::Timestamp::from_timestamp(1_795_000_000 - ago, 0);
        let e = |p: &str, kind, size: i64, ago: i64, mode: &str, link: Option<&str>| FileEntry {
            path: p.into(),
            name: p.rsplit('/').next().unwrap_or(p).into(),
            kind,
            size,
            modified: t(ago),
            mode: mode.into(),
            link_target: link.map(String::from),
        };
        let root = vec![
            e("/app", Directory, 0, 86_400, "drwxr-xr-x", None),
            e("/bin", Symlink, 0, 1_209_600, "lrwxrwxrwx", Some("usr/bin")),
            e("/etc", Directory, 0, 7_200, "drwxr-xr-x", None),
            e("/var", Directory, 0, 604_800, "drwxr-xr-x", None),
            e("/entrypoint.sh", File, 1_204, 2_592_000, "-rwxr-xr-x", None),
            e(
                "/image.tar",
                File,
                12_400_000,
                2_592_000,
                "-rw-r--r--",
                None,
            ),
        ];
        let etc = vec![
            e("/etc/hostname", File, 13, 7_200, "-rw-r--r--", None),
            e("/etc/os-release", File, 94, 604_800, "-rw-r--r--", None),
        ];
        let s = &mut self.state;
        s.listing = Listing::Loaded(root.clone());
        let open_etc = |s: &mut FilesState| {
            s.expanded.insert("/etc".into());
            s.children
                .insert("/etc".into(), Listing::Loaded(etc.clone()));
        };
        match name {
            "files-folder" => open_etc(s),
            "files-deep-path" => {
                s.path = "/var/log/nginx/archive".into();
                s.listing = Listing::Loaded(vec![
                    e(
                        "/var/log/nginx/archive/access.log.1",
                        File,
                        482_000,
                        86_400,
                        "-rw-r--r--",
                        None,
                    ),
                    e(
                        "/var/log/nginx/archive/error.log.1",
                        File,
                        3_100,
                        86_400,
                        "-rw-r--r--",
                        None,
                    ),
                ]);
            }
            "files-empty" => {
                s.path = "/var/log".into();
                s.listing = Listing::Loaded(vec![]);
            }
            "files-error" => {
                s.listing = Listing::Failed(
                    "No folder /nowhere in the container. Check that the container is running"
                        .into(),
                )
            }
            "files-loading" => s.listing = Listing::Loading,
            "files-long-names" => {
                s.listing = Listing::Loaded(vec![
                    e("/a-folder-with-a-really-long-name-that-goes-on-and-on-and-on-for-a-while", Directory, 0, 3_600, "drwxr-xr-x", None),
                    e("/report-2026-q4-final-final-v3-reviewed-by-legal-and-finance-and-everyone-else.pdf", File, 2_400_000, 7_200, "-rw-r--r--", None),
                    e("/link-to-something-far-away", Symlink, 0, 7_200, "lrwxrwxrwx", Some("/opt/some/very/deep/path/that/is/long/enough/to/need/cutting/in/the/middle/target.bin")),
                    e("/short", File, 4, 60, "-rw-r--r--", None),
                ]);
            }
            "files-many-rows" => {
                s.listing = Listing::Loaded(
                    (0..500)
                        .map(|i| {
                            if i % 7 == 0 {
                                e(
                                    &format!("/dir-{i:03}"),
                                    Directory,
                                    0,
                                    3_600 + i,
                                    "drwxr-xr-x",
                                    None,
                                )
                            } else {
                                e(
                                    &format!("/file-{i:03}.txt"),
                                    File,
                                    1_000 + i * 37,
                                    3_600 + i * 60,
                                    "-rw-r--r--",
                                    None,
                                )
                            }
                        })
                        .collect(),
                )
            }
            "files-preview-text" | "files-preview-truncated" => {
                open_etc(s);
                s.selection = Some("/etc/os-release".into());
                s.preview = Preview::Text {
                    text: "NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.20.3\nPRETTY_NAME=\"Alpine Linux v3.20\"\nHOME_URL=\"https://alpinelinux.org/\"\n".into(),
                    truncated: name.ends_with("truncated"),
                };
            }
            "files-preview-binary" => {
                s.selection = Some("/image.tar".into());
                s.preview = Preview::Unavailable("No preview for this kind of file".into());
            }
            "files-preview-link" => {
                s.selection = Some("/bin".into());
                s.preview = Preview::Unavailable("This is a link to usr/bin".into());
            }
            "files-menu" => {
                open_etc(s);
                s.selection = Some("/etc/hostname".into());
                self.screen.update(cx, |v, cx| {
                    v.open_menu("/etc/hostname", point(px(260.0), px(190.0)), cx)
                });
            }
            "files-toast" => {
                let _ = reduce(s, FilesAction::CopyPath);
                s.outbox.clear();
            }
            _ => {}
        }
        cx.notify();
    }
}

impl Render for FilesTab {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.state;
        let mut data = FilesData::new(s.path.clone());
        data.root = s.root.clone();
        data.truncated = s.truncated;
        data.sort = match s.sort {
            Column::Name => SortColumn::Name,
            Column::Modified => SortColumn::Modified,
            Column::Size => SortColumn::Size,
        };
        data.ascending = s.ascending;
        data.selection = s.selection.clone();
        data.listing = match &s.listing {
            Listing::Idle | Listing::Loading => KitListing::Loading,
            Listing::Failed(why) => KitListing::Failed(why.clone()),
            Listing::Loaded(_) => KitListing::Loaded,
        };
        data.rows = rows_of(s, self.picture).into();
        data.preview = match &s.preview {
            Preview::None => KitPreview::None,
            Preview::Loading => KitPreview::Loading,
            Preview::Text { text, truncated } => KitPreview::Text {
                text: text.clone(),
                truncated: *truncated,
            },
            Preview::Unavailable(why) => KitPreview::Unavailable(why.clone()),
        };
        data.terminal = self.open_terminal.is_some() || self.picture;
        let view = cx.entity();
        let mut root = div().size_full().relative().child(FilesView::new(
            "containers-files",
            &self.screen,
            data,
            move |ev, _, cx| view.update(cx, |t, cx| t.on_event(ev, cx)),
        ));
        if let Some(text) = s.toast.clone() {
            root = root.child(toast_overlay(&text, "containers-files-toast", cx));
        }
        root.test_id("containers-files")
    }
}
