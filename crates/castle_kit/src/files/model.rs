// Colima Desk's own: written for castle_kit (MIT); a port of `Sources/DeskFiles/FilesModel.swift` and `FilesText.swift`.
//! The rules of the Files tab, with no GPUI: paths, the path line, sorting, what may be previewed, how a size and a kind are said.

use std::cmp::Ordering;

/// Text files up to this size show a preview.
pub const PREVIEW_LIMIT: usize = 256 * 1024;
/// A download reads at most this much.
pub const DOWNLOAD_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    File,
    Folder,
    Link,
    Other,
}

/// One entry of a folder, as the table shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileNode {
    /// The full path inside the container.
    pub path: String,
    pub name: String,
    pub kind: NodeKind,
    pub size: i64,
    /// The absolute date as it is written ("Nov 16, 2026 at 12:22 AM"; "–" when unknown). The page formats it with its clock and
    /// time zone, so a picture does not move.
    pub modified_text: String,
    /// When it changed, in seconds, for sorting; `None` when unknown (sorts first).
    pub modified: Option<i64>,
    /// `-rw-r--r--`.
    pub mode: String,
    pub link_target: Option<String>,
}

impl FileNode {
    pub fn new(path: impl Into<String>, kind: NodeKind) -> Self {
        let path = path.into();
        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
        Self {
            path,
            name,
            kind,
            size: 0,
            modified_text: "–".into(),
            modified: None,
            mode: String::new(),
            link_target: None,
        }
    }
    pub fn size(mut self, bytes: i64) -> Self {
        self.size = bytes;
        self
    }
    pub fn modified(mut self, secs: i64, text: impl Into<String>) -> Self {
        self.modified = Some(secs);
        self.modified_text = text.into();
        self
    }
    pub fn mode(mut self, mode: impl Into<String>) -> Self {
        self.mode = mode.into();
        self
    }
    pub fn link(mut self, target: impl Into<String>) -> Self {
        self.link_target = Some(target.into());
        self
    }
    pub fn size_text(&self) -> String {
        if self.kind == NodeKind::File {
            format_size(self.size)
        } else {
            String::new()
        }
    }
}

/// What a folder row is doing (a row that is not a folder has none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderState {
    Closed,
    Loading,
    Open,
    /// Open with nothing inside.
    Empty,
    Failed(String),
}

impl FolderState {
    pub fn is_open(&self) -> bool {
        matches!(self, FolderState::Open | FolderState::Empty)
    }
}

/// A row of the table: an entry at a depth, with its folder state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRow {
    pub node: FileNode,
    pub depth: u16,
    pub folder: Option<FolderState>,
}

impl FileRow {
    pub fn new(node: FileNode, depth: u16) -> Self {
        let folder = (node.kind == NodeKind::Folder).then_some(FolderState::Closed);
        Self {
            node,
            depth,
            folder,
        }
    }
    pub fn state(mut self, state: FolderState) -> Self {
        self.folder = Some(state);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    Size,
    Modified,
}

impl SortColumn {
    pub fn id(self) -> &'static str {
        match self {
            SortColumn::Name => "name",
            SortColumn::Size => "size",
            SortColumn::Modified => "modified",
        }
    }
}

/// How the read of the folder stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    Idle,
    Loading,
    /// The message and the way out, as one sentence.
    Failed(String),
    Loaded,
}

/// The preview under the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    None,
    Loading,
    Text { text: String, truncated: bool },
    Unavailable(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub name: String,
    pub path: String,
}

/// The path line: "/" then one part per folder.
pub fn crumbs(path: &str) -> Vec<Crumb> {
    let mut out = vec![Crumb {
        name: "/".into(),
        path: "/".into(),
    }];
    let mut cur = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        cur.push('/');
        cur.push_str(part);
        out.push(Crumb {
            name: part.into(),
            path: cur.clone(),
        });
    }
    out
}

/// The path line from a root: the root first (a volume's "/volume"), then one part per folder under it.
pub fn crumbs_in(path: &str, root: &str) -> Vec<Crumb> {
    if root == "/" {
        return crumbs(path);
    }
    crumbs(path)
        .into_iter()
        .filter(|c| is_inside(&c.path, root))
        .collect()
}

/// Whether `path` is `root` or under it.
pub fn is_inside(path: &str, root: &str) -> bool {
    if root == "/" || path == root {
        return true;
    }
    let root = if root.ends_with('/') {
        root.to_string()
    } else {
        format!("{root}/")
    };
    path.starts_with(&root)
}

pub fn parent_of(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() <= 1 {
        return "/".into();
    }
    format!("/{}", parts[..parts.len() - 1].join("/"))
}

/// A link's target as a full path (a relative target counts from the link's folder), `.` and `..` resolved.
pub fn resolve_link(link: &FileNode) -> Option<String> {
    let target = link.link_target.as_deref().filter(|t| !t.is_empty())?;
    let mut parts: Vec<String> = if target.starts_with('/') {
        Vec::new()
    } else {
        parent_of(&link.path)
            .split('/')
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect()
    };
    for part in target.split('/').filter(|p| !p.is_empty()) {
        match part {
            "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p.into()),
        }
    }
    Some(format!("/{}", parts.join("/")))
}

/// Finder-like name order: case-insensitive, digit runs by value ("file2" before "file10").
fn name_order(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(c) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(c);
                    y.next();
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(p), Some(q)) => {
                if p != q {
                    return p.cmp(&q);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// Folders first, then the rest; each group in the chosen order (ties break by name).
pub fn sort_nodes(nodes: &[FileNode], by: SortColumn, ascending: bool) -> Vec<FileNode> {
    let cmp = |a: &FileNode, b: &FileNode| -> Ordering {
        let by_name = name_order(&a.name, &b.name);
        let flip = |o: Ordering| if ascending { o } else { o.reverse() };
        match by {
            SortColumn::Name => flip(by_name),
            SortColumn::Size if a.size != b.size => flip(a.size.cmp(&b.size)),
            SortColumn::Modified if a.modified != b.modified => flip(a.modified.cmp(&b.modified)),
            _ => by_name,
        }
    };
    let (mut folders, mut rest): (Vec<FileNode>, Vec<FileNode>) = nodes
        .iter()
        .cloned()
        .partition(|n| n.kind == NodeKind::Folder);
    folders.sort_by(cmp);
    rest.sort_by(cmp);
    folders.extend(rest);
    folders
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewDecision {
    Read,
    NoPreview(String),
}

/// Whether a file is read for a preview, decided before any byte is fetched.
pub fn preview_decision(node: &FileNode) -> PreviewDecision {
    match node.kind {
        NodeKind::Folder => PreviewDecision::NoPreview("This is a folder".into()),
        NodeKind::Link => PreviewDecision::NoPreview(format!(
            "This is a link to {}",
            node.link_target.as_deref().unwrap_or("another path")
        )),
        NodeKind::Other => PreviewDecision::NoPreview("This kind of file has no preview".into()),
        NodeKind::File if node.size > PREVIEW_LIMIT as i64 => {
            PreviewDecision::NoPreview(format!("Too big to preview ({})", format_size(node.size)))
        }
        NodeKind::File => PreviewDecision::Read,
    }
}

/// The text of the bytes, or `None` when they are not text.
pub fn text_of(bytes: &[u8]) -> Option<String> {
    if bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes.to_vec()).ok()
}

fn number(value: f64, digits: usize) -> String {
    // At most `digits` decimals, no trailing zeros, round half up, no thousands separator.
    let scale = 10f64.powi(digits as i32);
    let rounded = (value * scale + 0.5).floor() / scale;
    let s = format!("{rounded:.digits$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Disk and files the way Finder prints them (`PlainSize.text`): 10^9 bytes to the GB, "0 KB", "612 KB"... "1.5 MB", "19.8 GB".
pub fn format_size(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 KB".into();
    }
    let v = bytes as f64;
    if v < 1_000_000.0 {
        format!("{} KB", number(v / 1_000.0, 0))
    } else if v < 1_000_000_000.0 {
        format!("{} MB", number(v / 1_000_000.0, 1))
    } else if v < 1_000_000_000_000.0 {
        format!("{} GB", number(v / 1_000_000_000.0, 1))
    } else {
        format!("{} TB", number(v / 1_000_000_000_000.0, 2))
    }
}

/// The Kind column: Folder, File, Symlink, Other.
pub fn kind_word(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Folder => "Folder",
        NodeKind::File => "File",
        NodeKind::Link => "Symlink",
        NodeKind::Other => "Other",
    }
}
