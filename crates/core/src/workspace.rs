//! Windows (tabs) and their pane trees, with no process handling. Pure model.

use crate::layout::{PaneId, PaneTree, SplitAxis};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Window {
    pub name: String,
    pub tree: PaneTree,
    pub active: PaneId,
}

#[derive(Debug, Default)]
pub struct Workspace {
    pub windows: Vec<Window>,
    pub current: usize,
    next_pane: PaneId,
}

impl Workspace {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    fn alloc_pane(&mut self) -> PaneId {
        let id = self.next_pane;
        self.next_pane += 1;
        id
    }

    /// Append a window holding one new pane and make it current.
    pub fn add_window(&mut self, name: impl Into<String>) -> PaneId {
        let pane = self.alloc_pane();
        self.windows.push(Window {
            name: name.into(),
            tree: PaneTree::single(pane),
            active: pane,
        });
        self.current = self.windows.len() - 1;
        pane
    }

    pub fn current_window(&self) -> Option<&Window> {
        self.windows.get(self.current)
    }

    fn current_window_mut(&mut self) -> Option<&mut Window> {
        self.windows.get_mut(self.current)
    }

    pub fn active_pane(&self) -> Option<PaneId> {
        self.current_window().map(|w| w.active)
    }

    /// Split the active pane of the current window. Returns the new pane id.
    pub fn split_active(&mut self, axis: SplitAxis) -> Option<PaneId> {
        let new = self.alloc_pane();
        let win = self.current_window_mut()?;
        let target = win.active;
        if win.tree.split(target, axis, new) {
            win.active = new;
            Some(new)
        } else {
            None
        }
    }

    /// Remove a pane (it exited or was killed). Drops its window when empty.
    /// Returns `false` when the pane is unknown.
    pub fn close_pane(&mut self, id: PaneId) -> bool {
        let Some(wi) = self.windows.iter().position(|w| w.tree.contains(id)) else {
            return false;
        };

        let remaining = self.windows[wi].tree.without(id);
        let window_removed = match remaining {
            None => {
                self.windows.remove(wi);
                true
            }
            Some(tree) => {
                let win = &mut self.windows[wi];
                if win.active == id {
                    win.active = tree.panes()[0];
                }
                win.tree = tree;
                false
            }
        };

        if self.windows.is_empty() {
            self.current = 0;
        } else if window_removed && wi < self.current {
            self.current -= 1;
        } else if self.current >= self.windows.len() {
            self.current = self.windows.len() - 1;
        }
        true
    }

    /// Cycle focus through the panes of the current window.
    pub fn focus_next_pane(&mut self) {
        if let Some(win) = self.current_window_mut() {
            let panes = win.tree.panes();
            if let Some(pos) = panes.iter().position(|&p| p == win.active) {
                win.active = panes[(pos + 1) % panes.len()];
            }
        }
    }

    /// Make `id` the focused pane, switching to its window. Returns `false` when unknown.
    pub fn focus_pane(&mut self, id: PaneId) -> bool {
        let Some(wi) = self.windows.iter().position(|w| w.tree.contains(id)) else {
            return false;
        };
        self.windows[wi].active = id;
        self.current = wi;
        true
    }

    pub fn next_window(&mut self) {
        if !self.windows.is_empty() {
            self.current = (self.current + 1) % self.windows.len();
        }
    }

    pub fn prev_window(&mut self) {
        if !self.windows.is_empty() {
            self.current = (self.current + self.windows.len() - 1) % self.windows.len();
        }
    }

    /// Select window by index. Returns `false` when out of range.
    pub fn select_window(&mut self, index: usize) -> bool {
        if index < self.windows.len() {
            self.current = index;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_window_becomes_current_with_one_pane() {
        let mut ws = Workspace::new();
        let p = ws.add_window("sh");
        assert_eq!(ws.active_pane(), Some(p));
        assert_eq!(ws.windows.len(), 1);
    }

    #[test]
    fn split_makes_new_pane_active() {
        let mut ws = Workspace::new();
        let first = ws.add_window("sh");
        let second = ws.split_active(SplitAxis::LeftRight).unwrap();
        assert_ne!(first, second);
        assert_eq!(ws.active_pane(), Some(second));
        assert_eq!(ws.current_window().unwrap().tree.panes(), vec![first, second]);
    }

    #[test]
    fn closing_one_of_two_panes_keeps_window() {
        let mut ws = Workspace::new();
        let first = ws.add_window("sh");
        let second = ws.split_active(SplitAxis::TopBottom).unwrap();
        assert!(ws.close_pane(second));
        assert_eq!(ws.windows.len(), 1);
        assert_eq!(ws.active_pane(), Some(first));
    }

    #[test]
    fn closing_last_pane_removes_window_and_fixes_current() {
        let mut ws = Workspace::new();
        ws.add_window("a");
        ws.add_window("b");
        ws.add_window("c");
        ws.select_window(2);
        let c_pane = ws.active_pane().unwrap();
        assert!(ws.close_pane(c_pane));
        assert_eq!(ws.windows.len(), 2);
        assert_eq!(ws.current, 1);
    }

    #[test]
    fn closing_all_panes_empties_workspace() {
        let mut ws = Workspace::new();
        let p = ws.add_window("sh");
        ws.close_pane(p);
        assert!(ws.is_empty());
    }

    #[test]
    fn closing_unknown_pane_is_noop() {
        let mut ws = Workspace::new();
        ws.add_window("sh");
        assert!(!ws.close_pane(999));
        assert_eq!(ws.windows.len(), 1);
    }

    #[test]
    fn focus_cycles_through_panes() {
        let mut ws = Workspace::new();
        let a = ws.add_window("sh");
        let b = ws.split_active(SplitAxis::LeftRight).unwrap();
        ws.focus_next_pane();
        assert_eq!(ws.active_pane(), Some(a));
        ws.focus_next_pane();
        assert_eq!(ws.active_pane(), Some(b));
    }

    #[test]
    fn focus_pane_switches_to_owning_window() {
        let mut ws = Workspace::new();
        let first = ws.add_window("a");
        ws.add_window("b");
        assert!(ws.focus_pane(first));
        assert_eq!(ws.current, 0);
        assert_eq!(ws.active_pane(), Some(first));
        assert!(!ws.focus_pane(999));
    }

    #[test]
    fn window_navigation_wraps() {
        let mut ws = Workspace::new();
        ws.add_window("a");
        ws.add_window("b");
        ws.next_window();
        assert_eq!(ws.current, 0);
        ws.prev_window();
        assert_eq!(ws.current, 1);
        assert!(!ws.select_window(5));
        assert_eq!(ws.current, 1);
    }
}
