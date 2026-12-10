// Colima Desk's own: written for castle_kit (MIT).
//! The table's plain data and rules, with no window in them: columns, rows with groups, the display order, the selection and the keys.
//! Everything here is tested without drawing.

use gpui::SharedString;
use std::collections::{BTreeSet, HashSet};

/// How a column's words sit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

/// One column. `width` is the first width in points; a column that `grow`s takes the room the others leave (at least `min_width`).
#[derive(Clone, Debug)]
pub struct Column {
    pub id: SharedString,
    pub title: SharedString,
    pub width: f32,
    pub min_width: f32,
    pub grow: bool,
    pub sortable: bool,
    pub resizable: bool,
    pub align: Align,
}

impl Column {
    /// A column that can be sorted and resized, 120 points wide, 48 at the least.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            width: 120.0,
            min_width: 48.0,
            grow: false,
            sortable: true,
            resizable: true,
            align: Align::Start,
        }
    }
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }
    pub fn min_width(mut self, points: f32) -> Self {
        self.min_width = points;
        self
    }
    /// Takes the room the other columns leave; it cannot be resized by hand.
    pub fn grow(mut self) -> Self {
        self.grow = true;
        self.resizable = false;
        self
    }
    pub fn sortable(mut self, on: bool) -> Self {
        self.sortable = on;
        self
    }
    pub fn resizable(mut self, on: bool) -> Self {
        self.resizable = on;
        self
    }
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
}

/// Which way a sorted column runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDir {
    Ascending,
    Descending,
}

impl SortDir {
    pub fn flipped(self) -> Self {
        match self {
            SortDir::Ascending => SortDir::Descending,
            SortDir::Descending => SortDir::Ascending,
        }
    }
}

/// The sorted column and its direction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: SharedString,
    pub dir: SortDir,
}

impl Sort {
    /// What a press on a sortable header does: a new column sorts ascending, the sorted one turns round.
    pub fn after_press(current: Option<&Sort>, column: &SharedString) -> Sort {
        match current {
            Some(s) if &s.column == column => Sort {
                column: column.clone(),
                dir: s.dir.flipped(),
            },
            _ => Sort {
                column: column.clone(),
                dir: SortDir::Ascending,
            },
        }
    }
}

/// One row of the data: a key that stays the same for the item (the container name), and the group it belongs to, if any. Rows of
/// one group must be next to each other; the page orders them (the table never reorders, so the page owns the sort).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRow {
    pub key: SharedString,
    pub group: Option<SharedString>,
}

impl TableRow {
    pub fn new(key: impl Into<SharedString>) -> Self {
        Self {
            key: key.into(),
            group: None,
        }
    }
    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }
}

/// A line of the drawn table: a group header or an item (an index into the page's rows).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DisplayRow {
    Group {
        group: SharedString,
        count: usize,
        collapsed: bool,
    },
    Item(usize),
}

/// The lines to draw: a header where a group starts, then its items unless the group is folded.
pub fn display_rows(rows: &[TableRow], collapsed: &HashSet<SharedString>) -> Vec<DisplayRow> {
    let mut out = Vec::with_capacity(rows.len() + 8);
    let mut i = 0;
    while i < rows.len() {
        match &rows[i].group {
            None => {
                out.push(DisplayRow::Item(i));
                i += 1;
            }
            Some(g) => {
                let mut end = i;
                while end < rows.len() && rows[end].group.as_ref() == Some(g) {
                    end += 1;
                }
                let folded = collapsed.contains(g);
                out.push(DisplayRow::Group {
                    group: g.clone(),
                    count: end - i,
                    collapsed: folded,
                });
                if !folded {
                    out.extend((i..end).map(DisplayRow::Item));
                }
                i = end;
            }
        }
    }
    out
}

/// The keys of the items that can be reached (not hidden in a folded group), in order.
pub fn visible_keys(rows: &[TableRow], lines: &[DisplayRow]) -> Vec<SharedString> {
    lines
        .iter()
        .filter_map(|l| match l {
            DisplayRow::Item(i) => Some(rows[*i].key.clone()),
            _ => None,
        })
        .collect()
}

/// The keys of the table's movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

/// Which key moved to where: the index in `visible` the cursor goes to. With no cursor, Down and PageDown take the first, Up and PageUp
/// the last. `page` is how many rows a page key moves.
pub fn nav_target(
    visible: &[SharedString],
    cursor: Option<&str>,
    nav: Nav,
    page: usize,
) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    let last = visible.len() - 1;
    let at = cursor.and_then(|c| visible.iter().position(|k| k.as_ref() == c));
    let page = page.max(1);
    Some(match (nav, at) {
        (Nav::Home, _) => 0,
        (Nav::End, _) => last,
        (Nav::Down, None) | (Nav::PageDown, None) => 0,
        (Nav::Up, None) | (Nav::PageUp, None) => last,
        (Nav::Down, Some(i)) => (i + 1).min(last),
        (Nav::Up, Some(i)) => i.saturating_sub(1),
        (Nav::PageDown, Some(i)) => (i + page).min(last),
        (Nav::PageUp, Some(i)) => i.saturating_sub(page),
    })
}

/// What the pointer's modifiers were on a click.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClickMods {
    /// Shift: from the anchor to the row.
    pub range: bool,
    /// Control (Command on a Mac): add or take away this row.
    pub toggle: bool,
}

/// The selected rows, the anchor a Shift range starts from, and the row the keys move from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    selected: BTreeSet<SharedString>,
    anchor: Option<SharedString>,
    cursor: Option<SharedString>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }
    pub fn len(&self) -> usize {
        self.selected.len()
    }
    pub fn contains(&self, key: &str) -> bool {
        self.selected.contains(key)
    }
    /// The row the keys move from (the last one clicked or reached).
    pub fn cursor(&self) -> Option<&SharedString> {
        self.cursor.as_ref()
    }
    pub fn anchor(&self) -> Option<&SharedString> {
        self.anchor.as_ref()
    }
    /// The selected keys in the order of `rows`.
    pub fn keys_in(&self, rows: &[TableRow]) -> Vec<SharedString> {
        rows.iter()
            .filter(|r| self.selected.contains(&r.key))
            .map(|r| r.key.clone())
            .collect()
    }
    /// The selected key when exactly one is.
    pub fn single(&self) -> Option<&SharedString> {
        (self.selected.len() == 1)
            .then(|| self.selected.iter().next())
            .flatten()
    }
    pub fn clear(&mut self) {
        *self = Selection::default();
    }
    /// Only `key` is selected.
    pub fn select_only(&mut self, key: &SharedString) {
        self.selected.clear();
        self.selected.insert(key.clone());
        self.anchor = Some(key.clone());
        self.cursor = Some(key.clone());
    }
    /// A click on `key` with the pointer's modifiers; `visible` is the reachable keys in order (a range spans only those).
    pub fn click(&mut self, key: &SharedString, mods: ClickMods, visible: &[SharedString]) {
        if mods.range {
            self.range_to(key, visible, false);
        } else if mods.toggle {
            if !self.selected.remove(key) {
                self.selected.insert(key.clone());
            }
            self.anchor = Some(key.clone());
            self.cursor = Some(key.clone());
        } else {
            self.select_only(key);
        }
    }
    /// From the anchor to `key` (the anchor stays). `keep` adds to what is selected instead of replacing it.
    fn range_to(&mut self, key: &SharedString, visible: &[SharedString], keep: bool) {
        let anchor = self.anchor.clone().unwrap_or_else(|| key.clone());
        let a = visible.iter().position(|k| *k == anchor);
        let b = visible.iter().position(|k| k == key);
        if !keep {
            self.selected.clear();
        }
        match (a, b) {
            (Some(a), Some(b)) => {
                let (lo, hi) = (a.min(b), a.max(b));
                self.selected.extend(visible[lo..=hi].iter().cloned());
            }
            _ => {
                self.selected.insert(key.clone());
            }
        }
        self.anchor = Some(anchor);
        self.cursor = Some(key.clone());
    }
    /// A movement key: the cursor moves; with `extend` (Shift) the range from the anchor follows it, otherwise the one row is selected.
    /// Returns the key the cursor reached.
    pub fn navigate(
        &mut self,
        nav: Nav,
        extend: bool,
        visible: &[SharedString],
        page: usize,
    ) -> Option<SharedString> {
        let from = self.cursor.as_deref().map(str::to_string);
        let at = nav_target(visible, from.as_deref(), nav, page)?;
        let key = visible[at].clone();
        if extend {
            self.range_to(&key, visible, false);
        } else {
            self.select_only(&key);
        }
        Some(key)
    }
    pub fn select_all(&mut self, visible: &[SharedString]) {
        self.selected = visible.iter().cloned().collect();
        if self.anchor.is_none() {
            self.anchor = visible.first().cloned();
        }
        if self.cursor.is_none() {
            self.cursor = visible.last().cloned();
        }
    }
    /// Forgets the keys that are not in `rows` any more (the item went away).
    pub fn retain_in(&mut self, rows: &[TableRow]) {
        if self.selected.is_empty() && self.cursor.is_none() {
            return;
        }
        let live: HashSet<&SharedString> = rows.iter().map(|r| &r.key).collect();
        self.selected.retain(|k| live.contains(k));
        if self.anchor.as_ref().is_some_and(|k| !live.contains(k)) {
            self.anchor = None;
        }
        if self.cursor.as_ref().is_some_and(|k| !live.contains(k)) {
            self.cursor = None;
        }
    }
}

/// A column's drawn width: the one the person dragged it to, else its first, never under its least.
pub fn clamp_width(column: &Column, dragged: Option<f32>) -> f32 {
    dragged.unwrap_or(column.width).max(column.min_width)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(n: usize) -> Vec<SharedString> {
        (0..n)
            .map(|i| SharedString::from(format!("k{i}")))
            .collect()
    }
    fn rows(spec: &[(&str, Option<&str>)]) -> Vec<TableRow> {
        spec.iter()
            .map(|(k, g)| {
                let r = TableRow::new(k.to_string());
                match g {
                    Some(g) => r.group(g.to_string()),
                    None => r,
                }
            })
            .collect()
    }

    #[test]
    fn groups_get_a_header_and_fold() {
        let r = rows(&[
            ("a", Some("blog")),
            ("b", Some("blog")),
            ("c", Some("shop")),
            ("d", None),
        ]);
        let open = display_rows(&r, &HashSet::new());
        assert_eq!(open.len(), 6);
        assert!(matches!(
            &open[0],
            DisplayRow::Group {
                count: 2,
                collapsed: false,
                ..
            }
        ));
        let mut folded = HashSet::new();
        folded.insert(SharedString::from("blog"));
        let lines = display_rows(&r, &folded);
        assert_eq!(lines.len(), 4, "blog header, shop header, c, d");
        assert_eq!(
            visible_keys(&r, &lines),
            vec![SharedString::from("c"), SharedString::from("d")]
        );
    }

    #[test]
    fn a_click_selects_one_ctrl_toggles_shift_spans() {
        let v = keys(10);
        let mut s = Selection::default();
        s.click(&v[2], ClickMods::default(), &v);
        assert_eq!(s.single(), Some(&v[2]));
        s.click(
            &v[5],
            ClickMods {
                range: true,
                toggle: false,
            },
            &v,
        );
        assert_eq!(s.len(), 4, "k2..k5");
        assert_eq!(s.anchor(), Some(&v[2]));
        s.click(
            &v[8],
            ClickMods {
                range: false,
                toggle: true,
            },
            &v,
        );
        assert_eq!(s.len(), 5);
        s.click(
            &v[3],
            ClickMods {
                range: false,
                toggle: true,
            },
            &v,
        );
        assert!(!s.contains("k3") && s.len() == 4);
        s.click(&v[7], ClickMods::default(), &v);
        assert_eq!(s.single(), Some(&v[7]));
        // Shift backwards from the anchor.
        s.click(
            &v[4],
            ClickMods {
                range: true,
                toggle: false,
            },
            &v,
        );
        assert_eq!(s.len(), 4, "k4..k7");
    }

    #[test]
    fn keys_move_the_cursor_and_shift_extends() {
        let v = keys(30);
        let mut s = Selection::default();
        assert_eq!(s.navigate(Nav::Down, false, &v, 10), Some(v[0].clone()));
        s.navigate(Nav::Down, false, &v, 10);
        assert_eq!(s.single(), Some(&v[1]));
        s.navigate(Nav::PageDown, false, &v, 10);
        assert_eq!(s.single(), Some(&v[11]));
        s.navigate(Nav::End, false, &v, 10);
        assert_eq!(s.single(), Some(&v[29]));
        s.navigate(Nav::Down, false, &v, 10);
        assert_eq!(s.single(), Some(&v[29]), "stops at the end");
        s.navigate(Nav::Home, false, &v, 10);
        s.navigate(Nav::Down, true, &v, 10);
        s.navigate(Nav::Down, true, &v, 10);
        assert_eq!(s.len(), 3);
        s.navigate(Nav::Up, true, &v, 10);
        assert_eq!(s.len(), 2, "shrinks back toward the anchor");
        s.navigate(Nav::PageUp, false, &v, 10);
        assert_eq!(s.single(), Some(&v[0]));
    }

    #[test]
    fn up_with_no_cursor_takes_the_last() {
        let v = keys(5);
        assert_eq!(nav_target(&v, None, Nav::Up, 3), Some(4));
        assert_eq!(nav_target(&[], None, Nav::Up, 3), None);
        assert_eq!(nav_target(&v, Some("gone"), Nav::Down, 3), Some(0));
    }

    #[test]
    fn rows_that_go_away_leave_the_selection() {
        let r = rows(&[("a", None), ("b", None), ("c", None)]);
        let mut s = Selection::default();
        let v = visible_keys(&r, &display_rows(&r, &HashSet::new()));
        s.select_all(&v);
        assert_eq!(s.len(), 3);
        s.retain_in(&r[..2]);
        assert_eq!(
            s.keys_in(&r),
            vec![SharedString::from("a"), SharedString::from("b")]
        );
        assert!(s.cursor().is_none(), "c was the cursor");
    }

    #[test]
    fn sort_press_cycles() {
        let name = SharedString::from("name");
        let s1 = Sort::after_press(None, &name);
        assert_eq!(s1.dir, SortDir::Ascending);
        let s2 = Sort::after_press(Some(&s1), &name);
        assert_eq!(s2.dir, SortDir::Descending);
        let s3 = Sort::after_press(Some(&s2), &SharedString::from("image"));
        assert_eq!((s3.column.as_ref(), s3.dir), ("image", SortDir::Ascending));
    }

    #[test]
    fn width_never_goes_under_its_least() {
        let c = Column::new("a", "A").width(100.0).min_width(60.0);
        assert_eq!(clamp_width(&c, None), 100.0);
        assert_eq!(clamp_width(&c, Some(20.0)), 60.0);
        assert_eq!(clamp_width(&c, Some(240.0)), 240.0);
    }
}
