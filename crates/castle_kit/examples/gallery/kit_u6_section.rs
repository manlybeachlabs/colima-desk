// Colima Desk's own: written for castle_kit (MIT).
//! The gallery sections of the log view, the terminal view and the file browser (KIT-009/010/011), every state:
//! `gallery --section logs`, `--section terminal`, `--section files`.

use castle_kit::{
    files::{
        FileNode, FileRow, FilesData, FilesView, FilesViewState, FolderState, Listing, NodeKind,
        Preview, SortColumn,
    },
    log_view::{LogEntry, LogToolbar, LogView, LogViewState, StreamState},
    terminal::{TermStatus, TerminalState, TerminalView},
    text_style, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use gpui::{
    div, point, prelude::*, px, AnyElement, Context, Entity, IntoElement, Render, SharedString,
    Window,
};
use std::rc::Rc;

/// Section sizes (points) of the pictures (used when the gallery is built with `pictures`).
#[allow(dead_code)]
pub const LOGS_HEIGHT: f32 = 2520.0;
#[allow(dead_code)]
pub const TERMINAL_HEIGHT: f32 = 1500.0;
#[allow(dead_code)]
pub const FILES_HEIGHT: f32 = 2250.0;

pub fn is_section(name: &str) -> bool {
    matches!(name, "logs" | "terminal" | "files")
}
#[allow(dead_code)]
pub fn height_of(name: &str) -> f32 {
    match name {
        "logs" => LOGS_HEIGHT,
        "terminal" => TERMINAL_HEIGHT,
        _ => FILES_HEIGHT,
    }
}

fn card(
    title: &str,
    theme: &castle_kit::Theme,
    w: f32,
    h: f32,
    body: impl IntoElement,
) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(metrics::S4))
        .child(
            div().pl(px(metrics::S4)).child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .text_color(theme.color(&color::TEXT2))
                    .child(title.to_string()),
            ),
        )
        .child(
            div()
                .w(px(w))
                .h(px(h))
                .rounded(px(metrics::RADIUS_CARD))
                .bg(theme.color(&color::PAGE))
                .border(px(0.5))
                .border_color(theme.color(&color::SEP))
                .overflow_hidden()
                .child(body),
        )
}

fn page(theme: &castle_kit::Theme) -> gpui::Div {
    div()
        .size_full()
        .bg(theme.color(&color::PAGE))
        .p(px(24.0))
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .gap(px(16.0))
}

// ---------------------------------------------------------------- logs

const SERVICES: [&str; 3] = ["web", "db", "cache"];

fn line(i: usize) -> LogEntry {
    let t = format!("12:04:{:02}.{:03}", (i / 40) % 60, (i * 37) % 1000);
    let text = match i % 7 {
        0 => format!("GET /api/items/{i} 200 {}ms", 3 + i % 40),
        1 => format!("connection accepted from 10.0.{}.{}:{}", i % 8, i % 250, 40000 + i % 9000),
        2 => format!("checkpoint complete: wrote {} buffers", 100 + i % 50),
        3 => "cache hit ratio 0.97 over the last 60 s".to_string(),
        4 => format!("worker {} picked up job {i}", i % 4),
        5 => format!("slow query ({} ms): SELECT * FROM items WHERE owner = $1 ORDER BY created_at DESC LIMIT 50", 120 + i % 300),
        _ => format!("heartbeat {i}"),
    };
    LogEntry::new(text).at(t)
}

fn lines(n: usize) -> Vec<LogEntry> {
    (0..n).map(line).collect()
}

pub struct LogsGallery {
    cards: Vec<(String, Entity<LogViewState>, bool, f32, f32)>,
}

impl LogsGallery {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut cards = Vec::new();
        let mut add = |title: &str,
                       compact: bool,
                       w: f32,
                       h: f32,
                       setup: &mut dyn FnMut(&mut LogViewState, &mut Context<LogViewState>),
                       window: &mut Window,
                       cx: &mut Context<Self>| {
            let cap = if title.starts_with("Older") {
                100
            } else {
                200_000
            };
            let s = cx.new(|cx| LogViewState::with_capacity(cap, window, cx));
            s.update(cx, |st, cx| setup(st, cx));
            cx.observe(&s, |_, _, cx| cx.notify()).detach();
            cards.push((title.to_string(), s, compact, w, h));
        };
        add(
            "Following: sticks to the bottom (Time on)",
            false,
            1232.0,
            300.0,
            &mut |s, cx| {
                s.set_stream(StreamState::Streaming, cx);
                s.push(lines(120), cx);
            },
            window,
            cx,
        );
        add(
            "Paused: 12 new lines, two lines selected",
            false,
            1232.0,
            300.0,
            &mut |s, cx| {
                s.set_stream(StreamState::Streaming, cx);
                s.push(lines(80), cx);
                s.pause(cx);
                s.push((80..92).map(line), cx);
                let n = s.buffer().len();
                let a = s.buffer().lines()[n - 8].id;
                let b = s.buffer().lines()[n - 7].id;
                s.click_line(a, false, false, cx);
                s.click_line(b, true, false, cx);
            },
            window,
            cx,
        );
        add(
            "Search: 2 of 8, the marked match in orange",
            false,
            1232.0,
            300.0,
            &mut |s, cx| {
                s.push(lines(60), cx);
                s.set_search("slow query", cx);
                s.next_match(cx);
                s.next_match(cx);
            },
            window,
            cx,
        );
        add(
            "Search without a match",
            false,
            1232.0,
            200.0,
            &mut |s, cx| {
                s.push(lines(30), cx);
                s.set_search("nothing like this", cx);
            },
            window,
            cx,
        );
        add(
            "Wrap off: lines run on (clipped here)",
            false,
            1232.0,
            240.0,
            &mut |s, cx| {
                s.push(lines(40), cx);
                s.set_wrap(false, cx);
                s.pause(cx);
            },
            window,
            cx,
        );
        add(
            "Colours on, error lines in red, text size 14",
            true,
            608.0,
            280.0,
            &mut |s, cx| {
                let mut v = lines(8);
                v.push(
                    LogEntry::new("\u{1b}[32mINFO\u{1b}[0m server listening on :8080")
                        .at("12:05:00.001"),
                );
                v.push(
                    LogEntry::new(
                        "\u{1b}[33mWARN\u{1b}[0m disk almost full: \u{1b}[1m91%\u{1b}[0m",
                    )
                    .at("12:05:00.120"),
                );
                v.push(
                    LogEntry::new(
                        "\u{1b}[31mERROR\u{1b}[0m could not open /var/lib/data/db.sqlite",
                    )
                    .at("12:05:00.300")
                    .error(),
                );
                v.push(
                    LogEntry::new("panic: runtime error: index out of range [5] with length 3")
                        .at("12:05:00.301")
                        .error(),
                );
                s.push(v, cx);
                s.set_colours(true, cx);
                s.set_text_size(14.0, cx);
            },
            window,
            cx,
        );
        add(
            "Project logs: lines of three services, service menu",
            false,
            1232.0,
            280.0,
            &mut |s, cx| {
                let v: Vec<LogEntry> = (0..40)
                    .map(|i| line(i).from_service(SERVICES[i % 3]))
                    .collect();
                s.push(v, cx);
            },
            window,
            cx,
        );
        add(
            "Compact toolbar (icons only), text size 10, Time off",
            true,
            608.0,
            300.0,
            &mut |s, cx| {
                s.push(lines(50), cx);
                s.set_timestamps(false, cx);
                s.set_text_size(10.0, cx);
            },
            window,
            cx,
        );
        add(
            "Empty, connecting",
            false,
            1232.0,
            200.0,
            &mut |_, _| {},
            window,
            cx,
        );
        add(
            "Empty, ended",
            false,
            1232.0,
            200.0,
            &mut |s, cx| s.set_stream(StreamState::Ended, cx),
            window,
            cx,
        );
        add(
            "Error, nothing read yet",
            true,
            608.0,
            240.0,
            &mut |s, cx| {
                s.set_stream(
                    StreamState::Failed(
                        "The container was removed. Pick another container.".into(),
                    ),
                    cx,
                );
            },
            window,
            cx,
        );
        add(
            "Ended with lines: stopped note and Reconnect",
            true,
            608.0,
            280.0,
            &mut |s, cx| {
                s.push(lines(30), cx);
                s.set_stream(StreamState::Ended, cx);
            },
            window,
            cx,
        );
        add(
            "100,000 lines in a 200,000-line buffer, at the end",
            true,
            608.0,
            280.0,
            &mut |s, cx| {
                s.set_stream(StreamState::Streaming, cx);
                s.push(lines(100_000), cx);
            },
            window,
            cx,
        );
        add(
            "Older lines left out (a buffer of 100 lines, 250 pushed)",
            true,
            608.0,
            280.0,
            &mut |s, cx| {
                s.push(lines(250), cx);
            },
            window,
            cx,
        );
        Self { cards }
    }
}

impl Render for LogsGallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let _ = window;
        let mut p = page(&theme);
        for (title, state, compact, w, h) in &self.cards {
            let body = div()
                .size_full()
                .flex()
                .flex_col()
                .child(LogToolbar::new("logs", state).compact(*compact))
                .child(div().flex_1().min_h_0().child(LogView::new("logs", state)));
            p = p.child(card(title, &theme, *w, *h, body));
        }
        p
    }
}

// ---------------------------------------------------------------- terminal

pub struct TerminalGallery {
    cards: Vec<(String, Entity<TerminalState>, f32, f32)>,
    selected: bool,
}

const SHELL: &str = "Welcome to Alpine Linux 3.20 (container web-1)\r\n/ # ls -l\r\ntotal 52\r\ndrwxr-xr-x    2 root     root          4096 Nov 16 00:22 \x1b[1;34mapp\x1b[0m\r\nlrwxrwxrwx    1 root     root             7 Nov 16 00:22 \x1b[1;36mbin\x1b[0m -> usr/bin\r\ndrwxr-xr-x    2 root     root          4096 Nov 16 00:22 \x1b[1;34metc\x1b[0m\r\n-rwxr-xr-x    1 root     root           612 Nov 16 00:22 \x1b[1;32mentrypoint.sh\x1b[0m\r\n/ # cat /etc/hostname\r\nfake-container\r\n/ # ";

const COLOURS: &str = "\x1b[1mANSI colours\x1b[0m\r\n\x1b[30mblack\x1b[0m \x1b[31mred\x1b[0m \x1b[32mgreen\x1b[0m \x1b[33myellow\x1b[0m \x1b[34mblue\x1b[0m \x1b[35mmagenta\x1b[0m \x1b[36mcyan\x1b[0m \x1b[37mwhite\x1b[0m\r\n\x1b[90mbright black\x1b[0m \x1b[91mbright red\x1b[0m \x1b[92mbright green\x1b[0m \x1b[93mbright yellow\x1b[0m\r\n\x1b[1mbold\x1b[0m \x1b[2mdim\x1b[0m \x1b[3mitalic\x1b[0m \x1b[4munderline\x1b[0m \x1b[7minverse\x1b[0m \x1b[9mstrike\x1b[0m\r\n\x1b[38;5;208m256: orange\x1b[0m \x1b[48;5;24m\x1b[38;5;255m bg 24 \x1b[0m \x1b[38;2;120;200;80mtruecolour\x1b[0m\r\nwide: 世界 and combining: e\u{301}\r\n$ ";

impl TerminalGallery {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut cards = Vec::new();
        let mut add = |title: &str,
                       w: f32,
                       h: f32,
                       setup: &mut dyn FnMut(&mut TerminalState, &mut Context<TerminalState>),
                       cx: &mut Context<Self>| {
            let s = cx.new(TerminalState::new);
            s.update(cx, |st, cx| setup(st, cx));
            cx.observe(&s, |_, _, cx| cx.notify()).detach();
            cards.push((title.to_string(), s, w, h));
        };
        add(
            "A container's shell (scripted session)",
            600.0,
            340.0,
            &mut |s, cx| {
                s.set_title("web-1 · sh", cx);
                s.feed(SHELL.as_bytes(), cx);
            },
            cx,
        );
        add(
            "Colours, attributes, wide and combining characters",
            600.0,
            340.0,
            &mut |s, cx| {
                s.set_title("colours", cx);
                s.feed(COLOURS.as_bytes(), cx);
            },
            cx,
        );
        add(
            "Selection (drag) and a text size of 16",
            600.0,
            340.0,
            &mut |s, cx| {
                s.set_title("web-1 · sh", cx);
                s.set_font_size(16, cx);
                s.feed(SHELL.as_bytes(), cx);
            },
            cx,
        );
        add(
            "Process exited: status line and Reconnect",
            600.0,
            300.0,
            &mut |s, cx| {
                s.set_title("web-1 · sh", cx);
                s.feed(b"/ # exit\r\n", cx);
                s.force_status(TermStatus::Exited(Some(0)), cx);
            },
            cx,
        );
        add(
            "Could not open a shell",
            600.0,
            260.0,
            &mut |s, cx| {
                s.set_title("db-1 · sh", cx);
                s.set_failed("Container db-1 is not running. Start it first.", cx);
            },
            cx,
        );
        add(
            "Connecting",
            600.0,
            220.0,
            &mut |s, cx| {
                s.set_title("colima · default", cx);
                s.set_connecting(cx);
            },
            cx,
        );
        add(
            "Full-screen program (alternate screen), text size 9",
            600.0,
            340.0,
            &mut |s, cx| {
                s.set_title("top", cx);
                s.set_font_size(9, cx);
                s.feed(b"\x1b[?1049h\x1b[H\x1b[7m  PID USER      PR  NI    VIRT    RES  %CPU %MEM COMMAND            \x1b[0m\r\n    1 root      20   0    1632    124   0.0  0.0 /sbin/init\r\n   37 root      20   0   12456   3024   0.3  0.1 dockerd\r\n   58 root      20   0    7840   1536   0.0  0.0 sh\x1b[?25l", cx);
            },
            cx,
        );
        add(
            "Scrollback: 2,000 lines, scrolled up 20",
            600.0,
            340.0,
            &mut |s, cx| {
                s.set_title("web-1 · logs", cx);
                for i in 0..2000 {
                    s.feed(
                        format!("line {i}: the quick brown fox jumps over the lazy dog\r\n")
                            .as_bytes(),
                        cx,
                    );
                }
                s.scroll_lines(20, cx);
            },
            cx,
        );
        Self {
            cards,
            selected: false,
        }
    }
}

impl Render for TerminalGallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut p = page(&theme);
        for (title, state, w, h) in &self.cards {
            // A resize clears a selection, so the selection card selects once its box has been measured.
            if title.starts_with("Selection") && !self.selected {
                let (st, measured) = (state.clone(), state.read(cx).size().columns != 80);
                if measured {
                    self.selected = true;
                    cx.defer(move |cx| st.update(cx, |s, cx| s.select_all(cx)));
                }
            }
            p = p.child(card(
                title,
                &theme,
                *w,
                *h,
                TerminalView::new("terminal", state),
            ));
        }
        p
    }
}

// ---------------------------------------------------------------- files

type Card = (String, Entity<FilesViewState>, FilesData, f32, f32);

pub struct FilesGallery {
    cards: Vec<Card>,
}

fn node(path: &str, kind: NodeKind, size: i64, when: &str) -> FileNode {
    let secs = 1_700_000_000;
    let mut n = FileNode::new(path, kind)
        .size(size)
        .modified(secs, when)
        .mode(if kind == NodeKind::Folder {
            "drwxr-xr-x"
        } else {
            "-rw-r--r--"
        });
    if kind == NodeKind::Link {
        n = n.link("usr/bin").mode("lrwxrwxrwx");
    }
    n
}

fn root_rows() -> Vec<FileRow> {
    use FolderState::*;
    vec![
        FileRow::new(
            node("/app", NodeKind::Folder, 0, "Nov 16, 2026 at 12:22 AM"),
            0,
        )
        .state(Open),
        FileRow::new(
            node(
                "/app/config.json",
                NodeKind::File,
                148,
                "Nov 16, 2026 at 12:22 AM",
            ),
            1,
        ),
        FileRow::new(
            node(
                "/app/index.html",
                NodeKind::File,
                612,
                "Nov 16, 2026 at 12:22 AM",
            ),
            1,
        ),
        FileRow::new(node("/bin", NodeKind::Link, 0, "Nov 2, 2026 at 9:00 AM"), 0),
        FileRow::new(
            node("/etc", NodeKind::Folder, 0, "Nov 16, 2026 at 10:22 PM"),
            0,
        )
        .state(Open),
        FileRow::new(
            node(
                "/etc/hostname",
                NodeKind::File,
                13,
                "Nov 16, 2026 at 10:22 PM",
            ),
            1,
        ),
        FileRow::new(
            node(
                "/etc/os-release",
                NodeKind::File,
                94,
                "Nov 9, 2026 at 12:22 AM",
            ),
            1,
        ),
        FileRow::new(
            node("/lib", NodeKind::Folder, 0, "Nov 2, 2026 at 9:00 AM"),
            0,
        )
        .state(Loading),
        FileRow::new(
            node("/media", NodeKind::Folder, 0, "Nov 2, 2026 at 9:00 AM"),
            0,
        )
        .state(Failed("Permission denied".into())),
        FileRow::new(
            node("/tmp", NodeKind::Folder, 0, "Nov 16, 2026 at 11:01 PM"),
            0,
        )
        .state(Empty),
        FileRow::new(
            node("/var", NodeKind::Folder, 0, "Nov 9, 2026 at 12:22 AM"),
            0,
        ),
        FileRow::new(
            node("/dev-null", NodeKind::Other, 0, "Nov 9, 2026 at 12:22 AM"),
            0,
        ),
        FileRow::new(
            node(
                "/entrypoint.sh",
                NodeKind::File,
                1_820_000,
                "Nov 9, 2026 at 12:22 AM",
            ),
            0,
        ),
        FileRow::new(
            node(
                "/image.tar",
                NodeKind::File,
                48_300_000,
                "Oct 30, 2026 at 8:14 AM",
            ),
            0,
        ),
    ]
}

impl FilesGallery {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut cards: Vec<Card> = Vec::new();
        let mut add = |title: &str,
                       w: f32,
                       h: f32,
                       f: &mut dyn FnMut(&mut FilesData),
                       cx: &mut Context<Self>| {
            let s = cx.new(FilesViewState::new);
            let mut d = FilesData::new("/");
            f(&mut d);
            cards.push((title.to_string(), s, d, w, h));
        };
        add(
            "The root: folders open in place, every row kind and folder state",
            608.0,
            380.0,
            &mut |d| {
                d.rows = Rc::from(root_rows());
            },
            cx,
        );
        add(
            "A text file selected: preview under the table",
            608.0,
            380.0,
            &mut |d| {
                d.rows = Rc::from(root_rows());
                d.selection = Some("/etc/os-release".into());
                d.preview = Preview::Text {
                text: "NAME=\"Alpine Linux\"\nID=alpine\nVERSION_ID=3.20.3\nPRETTY_NAME=\"Alpine Linux v3.20\"\nHOME_URL=\"https://alpinelinux.org/\"\n".into(),
                truncated: false,
            };
            },
            cx,
        );
        add(
            "Away from the root: the path line; sorted by size, descending",
            608.0,
            300.0,
            &mut |d| {
                d.path = "/var/lib/data".into();
                d.sort = SortColumn::Size;
                d.ascending = false;
                d.rows = Rc::from(vec![
                    FileRow::new(
                        node(
                            "/var/lib/data/db.sqlite",
                            NodeKind::File,
                            24_576,
                            "Nov 16, 2026 at 12:22 AM",
                        ),
                        0,
                    ),
                    FileRow::new(
                        node(
                            "/var/lib/data/wal",
                            NodeKind::File,
                            4_096,
                            "Nov 16, 2026 at 12:22 AM",
                        ),
                        0,
                    ),
                    FileRow::new(
                        node(
                            "/var/lib/data/backups",
                            NodeKind::Folder,
                            0,
                            "Nov 16, 2026 at 12:22 AM",
                        ),
                        0,
                    ),
                ]);
            },
            cx,
        );
        add(
            "A file that cannot be previewed, truncated listing",
            608.0,
            380.0,
            &mut |d| {
                d.rows = Rc::from(root_rows());
                d.truncated = true;
                d.selection = Some("/image.tar".into());
                d.preview = Preview::Unavailable("Too big to preview (48.3 MB)".into());
            },
            cx,
        );
        add(
            "Preview loading; long file truncated",
            608.0,
            380.0,
            &mut |d| {
                d.rows = Rc::from(root_rows());
                d.selection = Some("/app/config.json".into());
                d.preview = Preview::Loading;
            },
            cx,
        );
        add(
            "Preview of the start of a big file",
            608.0,
            380.0,
            &mut |d| {
                d.rows = Rc::from(root_rows());
                d.selection = Some("/entrypoint.sh".into());
                d.preview = Preview::Text {
                    text: "#!/bin/sh\nset -e\n# The entry point of the image.\nexec \"$@\"\n"
                        .repeat(8),
                    truncated: true,
                };
            },
            cx,
        );
        add(
            "Reading the folder",
            608.0,
            240.0,
            &mut |d| d.listing = Listing::Loading,
            cx,
        );
        add(
            "Could not open this folder",
            608.0,
            240.0,
            &mut |d| {
                d.listing =
                    Listing::Failed("Permission denied. Try again, or open another folder.".into());
            },
            cx,
        );
        add(
            "An empty folder",
            608.0,
            240.0,
            &mut |d| {
                d.path = "/var/log".into();
                d.root = "/".into();
            },
            cx,
        );
        add(
            "A volume (root /volume): the path line starts at the root",
            608.0,
            240.0,
            &mut |d| {
                d.root = "/volume".into();
                d.path = "/volume/data".into();
                d.terminal = false;
                d.rows = Rc::from(vec![FileRow::new(
                    node(
                        "/volume/data/db.sqlite",
                        NodeKind::File,
                        24_576,
                        "Nov 16, 2026 at 12:22 AM",
                    ),
                    0,
                )]);
            },
            cx,
        );
        add(
            "Hover and the row menu",
            608.0,
            300.0,
            &mut |d| {
                d.rows = Rc::from(root_rows());
                d.selection = Some("/app/config.json".into());
            },
            cx,
        );
        let me = Self { cards };
        // The last card: a row under the pointer and its context menu.
        if let Some((_, s, _, _, _)) = me.cards.last() {
            s.update(cx, |st, cx| {
                st.set_hovered(Some("/etc/hostname".into()), cx);
                st.open_menu("/app/config.json", point(px(700.0), px(1180.0)), cx);
            });
        }
        for (_, s, ..) in &me.cards {
            cx.observe(s, |_, _, cx| cx.notify()).detach();
        }
        me
    }
}

impl Render for FilesGallery {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut p = page(&theme);
        for (title, state, data, w, h) in &self.cards {
            let el: AnyElement =
                FilesView::new("containers-files", state, data.clone(), |_, _, _| {})
                    .into_any_element();
            p = p.child(card(title, &theme, *w, *h, el));
        }
        let _ = SharedString::from("");
        p
    }
}
