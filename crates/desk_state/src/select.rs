//! Selection and sort helpers every list page uses.

use std::collections::HashSet;
use std::hash::Hash;

/// The selected rows of a list: a set with an anchor, so shift-click extends a range over the list's current order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection<Id: Clone + Eq + Hash> {
    selected: Vec<Id>,
    anchor: Option<Id>,
}

impl<Id: Clone + Eq + Hash> Default for Selection<Id> {
    fn default() -> Self {
        Self {
            selected: Vec::new(),
            anchor: None,
        }
    }
}

impl<Id: Clone + Eq + Hash> Selection<Id> {
    pub fn is_selected(&self, id: &Id) -> bool {
        self.selected.contains(id)
    }

    /// The selected ids in the order they were selected.
    pub fn ids(&self) -> &[Id] {
        &self.selected
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    /// The only selected row (the detail pane shows it), when exactly one is.
    pub fn single(&self) -> Option<&Id> {
        if self.selected.len() == 1 {
            self.selected.first()
        } else {
            None
        }
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    /// A plain click: this row only.
    pub fn select_only(&mut self, id: Id) {
        self.selected = vec![id.clone()];
        self.anchor = Some(id);
    }

    /// Cmd/Ctrl-click: toggles one row.
    pub fn toggle(&mut self, id: Id) {
        if let Some(i) = self.selected.iter().position(|s| *s == id) {
            self.selected.remove(i);
        } else {
            self.selected.push(id.clone());
        }
        self.anchor = Some(id);
    }

    /// Shift-click: every row between the anchor and `id` in `order` (the list as shown). Without an anchor it selects `id` only.
    pub fn extend_to(&mut self, id: Id, order: &[Id]) {
        let Some(anchor) = self.anchor.clone() else {
            return self.select_only(id);
        };
        let (Some(a), Some(b)) = (
            order.iter().position(|o| *o == anchor),
            order.iter().position(|o| *o == id),
        ) else {
            return self.select_only(id);
        };
        let (lo, hi) = (a.min(b), a.max(b));
        self.selected = order[lo..=hi].to_vec();
    }

    pub fn select_all(&mut self, order: &[Id]) {
        self.selected = order.to_vec();
        self.anchor = order.first().cloned();
    }

    /// Drops what is no longer in the list (after a refresh or a remove).
    pub fn retain_existing(&mut self, order: &[Id]) {
        let present: HashSet<&Id> = order.iter().collect();
        self.selected.retain(|s| present.contains(s));
        if self.anchor.as_ref().is_some_and(|a| !present.contains(a)) {
            self.anchor = None;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SortDir {
    #[default]
    Ascending,
    Descending,
}

impl SortDir {
    pub fn flipped(self) -> Self {
        match self {
            Self::Ascending => Self::Descending,
            Self::Descending => Self::Ascending,
        }
    }
}

/// The sort of a table: a column key (a page's own enum) and a direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort<K: Copy + Eq> {
    pub key: K,
    pub dir: SortDir,
}

impl<K: Copy + Eq> Sort<K> {
    pub fn new(key: K) -> Self {
        Self {
            key,
            dir: SortDir::Ascending,
        }
    }

    /// A click on a column header: the same column flips the direction, another column starts ascending.
    pub fn click(&mut self, key: K) {
        if self.key == key {
            self.dir = self.dir.flipped();
        } else {
            *self = Self::new(key);
        }
    }

    /// Sorts `items` by `cmp` in this direction; the sort is stable, so equal rows keep their order.
    pub fn apply<T>(&self, items: &mut [T], cmp: impl Fn(&K, &T, &T) -> std::cmp::Ordering) {
        items.sort_by(|a, b| {
            let o = cmp(&self.key, a, b);
            if self.dir == SortDir::Descending {
                o.reverse()
            } else {
                o
            }
        });
    }
}
