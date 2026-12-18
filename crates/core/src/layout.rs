//! Pure pane-tree geometry: splitting, removing and computing screen rectangles.
//! No I/O here, so it is fully unit-tested.

pub type PaneId = u32;

/// A rectangle in cells (terminal) or grid units (GUI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Rect {
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// `LeftRight` puts the new pane beside the old one (tmux `%`).
/// `TopBottom` stacks the new pane below the old one (tmux `"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    LeftRight,
    TopBottom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneTree {
    Pane(PaneId),
    Split {
        axis: SplitAxis,
        first: Box<PaneTree>,
        second: Box<PaneTree>,
    },
}

/// Minimum extent along the split axis required before a pane may be split.
pub const MIN_SPLIT_EXTENT: u16 = 6;

impl PaneTree {
    pub fn single(id: PaneId) -> Self {
        PaneTree::Pane(id)
    }

    /// Pane ids in left-to-right / top-to-bottom order.
    pub fn panes(&self) -> Vec<PaneId> {
        let mut out = Vec::new();
        self.collect_panes(&mut out);
        out
    }

    fn collect_panes(&self, out: &mut Vec<PaneId>) {
        match self {
            PaneTree::Pane(id) => out.push(*id),
            PaneTree::Split { first, second, .. } => {
                first.collect_panes(out);
                second.collect_panes(out);
            }
        }
    }

    pub fn contains(&self, target: PaneId) -> bool {
        match self {
            PaneTree::Pane(id) => *id == target,
            PaneTree::Split { first, second, .. } => {
                first.contains(target) || second.contains(target)
            }
        }
    }

    /// Replace the leaf `target` with a split holding `target` and `new`.
    /// Returns `false` when `target` is not in the tree.
    pub fn split(&mut self, target: PaneId, axis: SplitAxis, new: PaneId) -> bool {
        match self {
            PaneTree::Pane(id) => {
                if *id != target {
                    return false;
                }
                let old = PaneTree::Pane(*id);
                *self = PaneTree::Split {
                    axis,
                    first: Box::new(old),
                    second: Box::new(PaneTree::Pane(new)),
                };
                true
            }
            PaneTree::Split { first, second, .. } => {
                first.split(target, axis, new) || second.split(target, axis, new)
            }
        }
    }

    /// Copy of the tree with leaf `target` removed; its sibling takes over the
    /// parent's space. Returns `None` when the tree held only `target`.
    pub fn without(&self, target: PaneId) -> Option<PaneTree> {
        match self {
            PaneTree::Pane(id) => (*id != target).then_some(PaneTree::Pane(*id)),
            PaneTree::Split {
                axis,
                first,
                second,
            } => {
                if first.contains(target) {
                    match first.without(target) {
                        None => Some((**second).clone()),
                        Some(f) => Some(PaneTree::Split {
                            axis: *axis,
                            first: Box::new(f),
                            second: second.clone(),
                        }),
                    }
                } else if second.contains(target) {
                    match second.without(target) {
                        None => Some((**first).clone()),
                        Some(s) => Some(PaneTree::Split {
                            axis: *axis,
                            first: first.clone(),
                            second: Box::new(s),
                        }),
                    }
                } else {
                    Some(self.clone())
                }
            }
        }
    }

    /// Screen rectangle of every pane inside `area`, in `panes()` order.
    pub fn rects(&self, area: Rect) -> Vec<(PaneId, Rect)> {
        let mut out = Vec::new();
        self.collect_rects(area, &mut out);
        out
    }

    fn collect_rects(&self, area: Rect, out: &mut Vec<(PaneId, Rect)>) {
        match self {
            PaneTree::Pane(id) => out.push((*id, area)),
            PaneTree::Split {
                axis,
                first,
                second,
            } => {
                let (a, b) = split_rect(area, *axis);
                first.collect_rects(a, out);
                second.collect_rects(b, out);
            }
        }
    }
}

/// Divide `area` into two halves along `axis`. The first half gets the floor.
pub fn split_rect(area: Rect, axis: SplitAxis) -> (Rect, Rect) {
    match axis {
        SplitAxis::LeftRight => {
            let w1 = area.width / 2;
            let w2 = area.width - w1;
            (
                Rect::new(area.x, area.y, w1, area.height),
                Rect::new(area.x + w1, area.y, w2, area.height),
            )
        }
        SplitAxis::TopBottom => {
            let h1 = area.height / 2;
            let h2 = area.height - h1;
            (
                Rect::new(area.x, area.y, area.width, h1),
                Rect::new(area.x, area.y + h1, area.width, h2),
            )
        }
    }
}

/// Whether a pane occupying `rect` can be split along `axis`.
pub fn has_room_for_split(rect: Rect, axis: SplitAxis) -> bool {
    match axis {
        SplitAxis::LeftRight => rect.width >= MIN_SPLIT_EXTENT,
        SplitAxis::TopBottom => rect.height >= MIN_SPLIT_EXTENT,
    }
}

/// Area inside a pane's border where terminal output is drawn.
/// Returns a zero-sized rect when the pane is too small to show content.
pub fn content_rect(rect: Rect) -> Rect {
    if rect.width < 3 || rect.height < 3 {
        return Rect::new(rect.x, rect.y, 0, 0);
    }
    Rect::new(rect.x + 1, rect.y + 1, rect.width - 2, rect.height - 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(w: u16, h: u16) -> Rect {
        Rect::new(0, 0, w, h)
    }

    #[test]
    fn single_pane_fills_area() {
        let tree = PaneTree::single(0);
        assert_eq!(tree.rects(area(80, 24)), vec![(0, area(80, 24))]);
    }

    #[test]
    fn left_right_split_divides_width() {
        let mut tree = PaneTree::single(0);
        assert!(tree.split(0, SplitAxis::LeftRight, 1));
        let rects = tree.rects(area(81, 10));
        assert_eq!(rects[0], (0, Rect::new(0, 0, 40, 10)));
        assert_eq!(rects[1], (1, Rect::new(40, 0, 41, 10)));
    }

    #[test]
    fn top_bottom_split_divides_height() {
        let mut tree = PaneTree::single(0);
        assert!(tree.split(0, SplitAxis::TopBottom, 1));
        let rects = tree.rects(area(20, 9));
        assert_eq!(rects[0], (0, Rect::new(0, 0, 20, 4)));
        assert_eq!(rects[1], (1, Rect::new(0, 4, 20, 5)));
    }

    #[test]
    fn split_unknown_target_is_rejected() {
        let mut tree = PaneTree::single(0);
        assert!(!tree.split(42, SplitAxis::LeftRight, 1));
        assert_eq!(tree.panes(), vec![0]);
    }

    #[test]
    fn nested_splits_keep_pane_order() {
        let mut tree = PaneTree::single(0);
        tree.split(0, SplitAxis::LeftRight, 1);
        tree.split(1, SplitAxis::TopBottom, 2);
        assert_eq!(tree.panes(), vec![0, 1, 2]);
    }

    #[test]
    fn removing_a_pane_lets_sibling_take_its_space() {
        let mut tree = PaneTree::single(0);
        tree.split(0, SplitAxis::LeftRight, 1);
        assert_eq!(tree.without(0), Some(PaneTree::Pane(1)));
    }

    #[test]
    fn removing_last_pane_yields_none() {
        assert_eq!(PaneTree::single(5).without(5), None);
    }

    #[test]
    fn removing_unknown_pane_keeps_tree() {
        let mut tree = PaneTree::single(0);
        tree.split(0, SplitAxis::TopBottom, 1);
        assert_eq!(tree.without(99), Some(tree.clone()));
    }

    #[test]
    fn room_check_respects_minimum() {
        assert!(has_room_for_split(area(6, 1), SplitAxis::LeftRight));
        assert!(!has_room_for_split(area(5, 100), SplitAxis::LeftRight));
        assert!(has_room_for_split(area(1, 6), SplitAxis::TopBottom));
        assert!(!has_room_for_split(area(100, 5), SplitAxis::TopBottom));
    }

    #[test]
    fn content_rect_is_inset_by_border() {
        assert_eq!(content_rect(area(10, 5)), Rect::new(1, 1, 8, 3));
    }

    #[test]
    fn content_rect_is_empty_when_too_small() {
        assert_eq!(content_rect(area(2, 10)).width, 0);
        assert_eq!(content_rect(area(10, 2)).height, 0);
    }
}
