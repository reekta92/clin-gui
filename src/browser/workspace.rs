use gpui::{Bounds, Pixels, Point, Size, px};

pub(super) const MIN_RATIO: f32 = 0.15;
pub(super) const MAX_RATIO: f32 = 0.85;
pub(super) const MIN_FLOAT_W: f32 = 240.;
pub(super) const MIN_FLOAT_H: f32 = 180.;
const EDGE_BAND: f32 = 0.28;
const FLOAT_VISIBLE_X: f32 = 120.;
const FLOAT_VISIBLE_Y: f32 = 36.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Widget {
    Folders,
    Notes,
    Note,
    Visual(super::visual::Kind),
    Calendar,
    Templates,
    Settings,
    Recovery,
}

impl Widget {
    pub const BROWSE: [Self; 3] = [Self::Folders, Self::Notes, Self::Note];
    pub const WORKFLOWS: [Self; 7] = [
        Self::Calendar,
        Self::Templates,
        Self::Settings,
        Self::Visual(super::visual::Kind::Bases),
        Self::Visual(super::visual::Kind::Graph),
        Self::Visual(super::visual::Kind::Canvas),
        Self::Visual(super::visual::Kind::Draw),
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Folders => "Folders",
            Self::Notes => "Notes",
            Self::Note => "Note",
            Self::Visual(k) => k.title(),
            Self::Calendar => "Calendar",
            Self::Templates => "Templates",
            Self::Settings => "Settings",
            Self::Recovery => "Recovery",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Folders => "widget-folders",
            Self::Notes => "widget-notes",
            Self::Note => "widget-note",
            Self::Visual(k) => match k {
                super::visual::Kind::Bases => "widget-bases",
                super::visual::Kind::Canvas => "widget-canvas",
                super::visual::Kind::Draw => "widget-draw",
                super::visual::Kind::Graph => "widget-graph",
            },
            Self::Calendar => "widget-calendar",
            Self::Templates => "widget-templates",
            Self::Settings => "widget-settings",
            Self::Recovery => "widget-recovery",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Zone {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

impl Zone {
    pub fn from_point(bounds: Bounds<Pixels>, pos: Point<Pixels>) -> Self {
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        if width <= 0. || height <= 0. {
            return Self::Center;
        }
        let rx = (f32::from(pos.x - bounds.origin.x) / width).clamp(0., 1.);
        let ry = (f32::from(pos.y - bounds.origin.y) / height).clamp(0., 1.);
        let edges = [
            (rx, Self::Left),
            (1. - rx, Self::Right),
            (ry, Self::Top),
            (1. - ry, Self::Bottom),
        ];
        let (dist, zone) = edges
            .into_iter()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        if dist < EDGE_BAND { zone } else { Self::Center }
    }

    pub fn edge_strip(bounds: Bounds<Pixels>, pos: Point<Pixels>, margin: Pixels) -> Option<Self> {
        let edges = [
            (pos.x - bounds.left(), Self::Left),
            (bounds.right() - pos.x, Self::Right),
            (pos.y - bounds.top(), Self::Top),
            (bounds.bottom() - pos.y, Self::Bottom),
        ];
        let (dist, zone) = edges
            .into_iter()
            .min_by(|a, b| f32::from(a.0).total_cmp(&f32::from(b.0)))
            .unwrap();
        (dist >= px(0.) && dist < margin).then_some(zone)
    }

    pub fn label(self, swap: bool) -> &'static str {
        match self {
            Self::Left => "Dock Left",
            Self::Right => "Dock Right",
            Self::Top => "Dock Top",
            Self::Bottom => "Dock Bottom",
            Self::Center if swap => "Swap",
            Self::Center => "Dock Here",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DropTarget {
    pub target: Option<Widget>,
    pub zone: Zone,
    pub swap: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Node {
    Leaf(Widget),
    Split {
        id: u64,
        axis: Axis,
        ratio: f32,
        first: Box<Node>,
        second: Box<Node>,
    },
}

impl Node {
    pub fn contains(&self, widget: Widget) -> bool {
        match self {
            Self::Leaf(w) => *w == widget,
            Self::Split { first, second, .. } => first.contains(widget) || second.contains(widget),
        }
    }

    pub fn count(&self) -> usize {
        match self {
            Self::Leaf(_) => 1,
            Self::Split { first, second, .. } => first.count() + second.count(),
        }
    }

    fn remove(self, widget: Widget) -> Option<Self> {
        match self {
            Self::Leaf(w) => (w != widget).then_some(Self::Leaf(w)),
            Self::Split {
                id,
                axis,
                ratio,
                first,
                second,
            } => match (first.remove(widget), second.remove(widget)) {
                (Some(first), Some(second)) => Some(Self::Split {
                    id,
                    axis,
                    ratio,
                    first: Box::new(first),
                    second: Box::new(second),
                }),
                (Some(only), None) | (None, Some(only)) => Some(only),
                (None, None) => None,
            },
        }
    }

    fn replace_leaf(&mut self, old: Widget, new: Widget) -> bool {
        match self {
            Self::Leaf(w) if *w == old => {
                *w = new;
                true
            }
            Self::Leaf(_) => false,
            Self::Split { first, second, .. } => {
                first.replace_leaf(old, new) || second.replace_leaf(old, new)
            }
        }
    }

    fn swap(&mut self, a: Widget, b: Widget) {
        match self {
            Self::Leaf(w) if *w == a => *w = b,
            Self::Leaf(w) if *w == b => *w = a,
            Self::Leaf(_) => {}
            Self::Split { first, second, .. } => {
                first.swap(a, b);
                second.swap(a, b);
            }
        }
    }

    fn split_leaf(&mut self, target: Widget, incoming: Widget, zone: Zone, id: u64) -> bool {
        match self {
            Self::Leaf(w) if *w == target => {
                let existing = Box::new(Self::Leaf(target));
                let added = Box::new(Self::Leaf(incoming));
                let (axis, first, second) = match zone {
                    Zone::Left => (Axis::Horizontal, added, existing),
                    Zone::Right | Zone::Center => (Axis::Horizontal, existing, added),
                    Zone::Top => (Axis::Vertical, added, existing),
                    Zone::Bottom => (Axis::Vertical, existing, added),
                };
                *self = Self::Split {
                    id,
                    axis,
                    ratio: 0.5,
                    first,
                    second,
                };
                true
            }
            Self::Leaf(_) => false,
            Self::Split { first, second, .. } => {
                first.split_leaf(target, incoming, zone, id)
                    || second.split_leaf(target, incoming, zone, id)
            }
        }
    }

    fn set_ratio(&mut self, split_id: u64, next: f32) -> bool {
        match self {
            Self::Leaf(_) => false,
            Self::Split {
                id,
                ratio,
                first,
                second,
                ..
            } => {
                if *id == split_id {
                    *ratio = next;
                    true
                } else {
                    first.set_ratio(split_id, next) || second.set_ratio(split_id, next)
                }
            }
        }
    }

    #[cfg(test)]
    pub fn ratio_of(&self, split_id: u64) -> Option<f32> {
        match self {
            Self::Leaf(_) => None,
            Self::Split {
                id,
                ratio,
                first,
                second,
                ..
            } => (*id == split_id)
                .then_some(*ratio)
                .or_else(|| first.ratio_of(split_id))
                .or_else(|| second.ratio_of(split_id)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn clamped(self, viewport: Size<Pixels>) -> Self {
        let vw = f32::from(viewport.width).max(MIN_FLOAT_W);
        let vh = f32::from(viewport.height).max(MIN_FLOAT_H);
        let w = self.w.clamp(MIN_FLOAT_W.min(vw), vw);
        let h = self.h.clamp(MIN_FLOAT_H.min(vh), vh);
        let min_x = (FLOAT_VISIBLE_X - w).min(0.);
        let max_x = (vw - FLOAT_VISIBLE_X).max(0.);
        let x = self.x.clamp(min_x, max_x);
        let y = self.y.clamp(0., (vh - FLOAT_VISIBLE_Y).max(0.));
        Self { x, y, w, h }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Floating {
    pub widget: Widget,
    pub rect: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ResizeEdge {
    Left,
    Right,
    Bottom,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum FloatDrag {
    Move {
        widget: Widget,
        start_x: f32,
        start_y: f32,
        start_rect: Rect,
    },
    Resize {
        widget: Widget,
        edge: ResizeEdge,
        start_x: f32,
        start_y: f32,
        start_rect: Rect,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Workspace {
    pub root: Option<Node>,
    pub floating: Vec<Floating>,
    pub float_drag: Option<FloatDrag>,
    pub maximized: Option<Widget>,
    pub drop: Option<DropTarget>,
    pub customized: bool,
    next_id: u64,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            root: Some(Node::Split {
                id: 1,
                axis: Axis::Horizontal,
                ratio: 0.20,
                first: Box::new(Node::Leaf(Widget::Folders)),
                second: Box::new(Node::Split {
                    id: 2,
                    axis: Axis::Horizontal,
                    ratio: 0.36,
                    first: Box::new(Node::Leaf(Widget::Notes)),
                    second: Box::new(Node::Leaf(Widget::Note)),
                }),
            }),
            floating: Vec::new(),
            float_drag: None,
            maximized: None,
            drop: None,
            customized: false,
            next_id: 3,
        }
    }
}

impl Workspace {
    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn is_tiled(&self, widget: Widget) -> bool {
        self.root.as_ref().is_some_and(|n| n.contains(widget))
    }

    pub fn is_floating(&self, widget: Widget) -> bool {
        self.floating.iter().any(|f| f.widget == widget)
    }

    pub fn floating_rect(&self, widget: Widget) -> Option<Rect> {
        self.floating
            .iter()
            .find(|f| f.widget == widget)
            .map(|f| f.rect)
    }

    pub fn contains(&self, widget: Widget) -> bool {
        self.is_tiled(widget) || self.is_floating(widget)
    }

    pub fn tiled_count(&self) -> usize {
        self.root.as_ref().map_or(0, Node::count)
    }

    pub fn count(&self) -> usize {
        self.tiled_count() + self.floating.len()
    }

    pub fn float(&mut self, widget: Widget, viewport: Size<Pixels>) -> bool {
        if self.is_floating(widget) {
            self.raise(widget);
            return false;
        }
        self.customized = true;
        if self.maximized == Some(widget) {
            self.maximized = None;
        }
        self.root = self.root.take().and_then(|n| n.remove(widget));
        let vw = f32::from(viewport.width).max(320.);
        let vh = f32::from(viewport.height).max(240.);
        let w = (vw * 0.48)
            .clamp(280., 560.)
            .min((vw - 24.).max(MIN_FLOAT_W));
        let h = (vh * 0.64)
            .clamp(220., 480.)
            .min((vh - 24.).max(MIN_FLOAT_H));
        let cascade = (self.floating.len() % 6) as f32 * 28.;
        let x = ((vw - w) * 0.5 + cascade).clamp(12., (vw - w - 12.).max(12.));
        let y = ((vh - h) * 0.45 + cascade).clamp(12., (vh - h - 12.).max(12.));
        self.floating.push(Floating {
            widget,
            rect: Rect { x, y, w, h }.clamped(viewport),
        });
        true
    }

    pub fn float_search(&mut self, viewport: Size<Pixels>) {
        if self.float(Widget::Notes, viewport) {
            let item = self.floating.last_mut().unwrap();
            let vw = f32::from(viewport.width);
            let vh = f32::from(viewport.height);
            let w = (vw - 32.).min(835.);
            let h = (vh * 0.68).min(244.);
            item.rect = Rect {
                x: vw - w - 20.,
                y: (vh - h - 36.).max(6.),
                w,
                h,
            }
            .clamped(viewport);
        }
    }

    pub fn unfloat(&mut self, widget: Widget) -> bool {
        let Some(pos) = self.floating.iter().position(|f| f.widget == widget) else {
            return false;
        };
        self.floating.remove(pos);
        self.open(widget, true);
        true
    }

    pub fn raise(&mut self, widget: Widget) -> bool {
        let Some(pos) = self.floating.iter().position(|f| f.widget == widget) else {
            return false;
        };
        if pos + 1 == self.floating.len() {
            return false;
        }
        let item = self.floating.remove(pos);
        self.floating.push(item);
        true
    }

    pub fn move_floating(
        &mut self,
        widget: Widget,
        x: f32,
        y: f32,
        viewport: Size<Pixels>,
    ) -> bool {
        let Some(item) = self.floating.iter_mut().find(|f| f.widget == widget) else {
            return false;
        };
        let next = Rect { x, y, ..item.rect }.clamped(viewport);
        if item.rect == next {
            return false;
        }
        item.rect = next;
        true
    }

    pub fn resize_floating(
        &mut self,
        widget: Widget,
        edge: ResizeEdge,
        start_rect: Rect,
        dx: f32,
        dy: f32,
        viewport: Size<Pixels>,
    ) -> bool {
        let Some(item) = self.floating.iter_mut().find(|f| f.widget == widget) else {
            return false;
        };
        let vw = f32::from(viewport.width).max(MIN_FLOAT_W);
        let vh = f32::from(viewport.height).max(MIN_FLOAT_H);
        let mut rect = start_rect;
        match edge {
            ResizeEdge::Right => {
                rect.w = (start_rect.w + dx).clamp(MIN_FLOAT_W, vw);
            }
            ResizeEdge::Bottom => {
                rect.h = (start_rect.h + dy).clamp(MIN_FLOAT_H, vh);
            }
            ResizeEdge::BottomRight => {
                rect.w = (start_rect.w + dx).clamp(MIN_FLOAT_W, vw);
                rect.h = (start_rect.h + dy).clamp(MIN_FLOAT_H, vh);
            }
            ResizeEdge::Left => {
                let right = start_rect.x + start_rect.w;
                rect.w = (start_rect.w - dx).clamp(MIN_FLOAT_W, vw);
                rect.x = right - rect.w;
            }
            ResizeEdge::BottomLeft => {
                let right = start_rect.x + start_rect.w;
                rect.w = (start_rect.w - dx).clamp(MIN_FLOAT_W, vw);
                rect.x = right - rect.w;
                rect.h = (start_rect.h + dy).clamp(MIN_FLOAT_H, vh);
            }
        }
        let next = rect.clamped(viewport);
        if item.rect == next {
            return false;
        }
        item.rect = next;
        true
    }

    pub fn open(&mut self, widget: Widget, user: bool) {
        if user {
            self.customized = true;
        }
        if self.maximized.is_some_and(|w| w != widget) {
            self.maximized = None;
        }
        if self.is_floating(widget) {
            self.raise(widget);
            return;
        }
        if self.is_tiled(widget) {
            return;
        }
        match self.root.take() {
            None => self.root = Some(Node::Leaf(widget)),
            Some(Node::Leaf(existing)) => {
                let id = self.alloc_id();
                let before = widget == Widget::Folders
                    || (widget == Widget::Notes && existing == Widget::Note);
                let (first, second) = if before {
                    (Node::Leaf(widget), Node::Leaf(existing))
                } else {
                    (Node::Leaf(existing), Node::Leaf(widget))
                };
                self.root = Some(Node::Split {
                    id,
                    axis: Axis::Horizontal,
                    ratio: 0.5,
                    first: Box::new(first),
                    second: Box::new(second),
                });
            }
            Some(mut root) => {
                let id = self.alloc_id();
                if widget == Widget::Folders {
                    self.root = Some(Node::Split {
                        id,
                        axis: Axis::Horizontal,
                        ratio: 0.22,
                        first: Box::new(Node::Leaf(widget)),
                        second: Box::new(root),
                    });
                } else if widget == Widget::Notes && root.contains(Widget::Note) {
                    root.split_leaf(Widget::Note, widget, Zone::Left, id);
                    self.root = Some(root);
                } else if widget == Widget::Note && root.contains(Widget::Notes) {
                    root.split_leaf(Widget::Notes, widget, Zone::Right, id);
                    self.root = Some(root);
                } else {
                    self.root = Some(Node::Split {
                        id,
                        axis: Axis::Horizontal,
                        ratio: 0.5,
                        first: Box::new(root),
                        second: Box::new(Node::Leaf(widget)),
                    });
                }
            }
        }
    }

    pub fn close(&mut self, widget: Widget, user: bool) -> bool {
        if !self.contains(widget) {
            return false;
        }
        if user {
            self.customized = true;
        }
        if self.maximized == Some(widget) {
            self.maximized = None;
        }
        self.floating.retain(|f| f.widget != widget);
        self.root = self.root.take().and_then(|n| n.remove(widget));
        if self.count() <= 1 {
            self.maximized = None;
        }
        true
    }

    pub fn dock(&mut self, widget: Widget, target: Option<Widget>, zone: Zone) -> bool {
        self.drop = None;
        if target == Some(widget) {
            return false;
        }
        self.customized = true;
        self.maximized = None;
        self.floating.retain(|f| f.widget != widget);
        match target {
            None => {
                let existing = self.root.take().and_then(|n| n.remove(widget));
                let Some(root) = existing else {
                    self.root = Some(Node::Leaf(widget));
                    return true;
                };
                let id = self.alloc_id();
                let added = Box::new(Node::Leaf(widget));
                let rest = Box::new(root);
                let (axis, first, second) = match zone {
                    Zone::Left => (Axis::Horizontal, added, rest),
                    Zone::Right | Zone::Center => (Axis::Horizontal, rest, added),
                    Zone::Top => (Axis::Vertical, added, rest),
                    Zone::Bottom => (Axis::Vertical, rest, added),
                };
                self.root = Some(Node::Split {
                    id,
                    axis,
                    ratio: 0.5,
                    first,
                    second,
                });
                true
            }
            Some(dest) => {
                if !self.is_tiled(dest) {
                    return false;
                }
                if zone == Zone::Center && self.is_tiled(widget) {
                    if let Some(root) = &mut self.root {
                        root.swap(widget, dest);
                    }
                    return true;
                }
                let effective = if zone == Zone::Center {
                    Zone::Right
                } else {
                    zone
                };
                self.root = self.root.take().and_then(|n| n.remove(widget));
                let id = self.alloc_id();
                self.root
                    .as_mut()
                    .is_some_and(|root| root.split_leaf(dest, widget, effective, id))
            }
        }
    }

    pub fn resize(&mut self, split_id: u64, ratio: f32) -> bool {
        self.customized = true;
        self.root
            .as_mut()
            .is_some_and(|n| n.set_ratio(split_id, ratio.clamp(MIN_RATIO, MAX_RATIO)))
    }

    pub fn toggle_maximize(&mut self, widget: Widget) {
        if !self.contains(widget) {
            return;
        }
        self.maximized = if self.maximized == Some(widget) {
            None
        } else {
            Some(widget)
        };
    }

    pub fn replace_workflow(&mut self, next: Option<Widget>) {
        let existing = Widget::WORKFLOWS.into_iter().find(|&w| self.contains(w));
        match (existing, next) {
            (Some(old), Some(new)) if old == new => {
                if self.maximized.is_some_and(|m| m != new) {
                    self.maximized = None;
                }
                self.raise(new);
            }
            (Some(old), Some(new)) => {
                if let Some(item) = self.floating.iter_mut().find(|f| f.widget == old) {
                    item.widget = new;
                } else if let Some(root) = &mut self.root {
                    root.replace_leaf(old, new);
                }
                if self.maximized == Some(old) {
                    self.maximized = Some(new);
                }
            }
            (None, Some(new)) => self.open(new, false),
            (Some(old), None) => {
                self.close(old, false);
            }
            (None, None) => {}
        }
    }

    pub fn sync_recovery(&mut self, active: bool) {
        if active {
            self.open(Widget::Recovery, false);
        } else {
            self.close(Widget::Recovery, false);
        }
    }

    // Only the untouched layout follows the current task. Dragging or resizing takes ownership.
    pub fn arrange(&mut self, search: bool, viewport: Size<Pixels>, rail: bool) {
        if self.customized {
            return;
        }
        let Some(Node::Split {
            id: 1,
            ratio,
            second,
            ..
        }) = self.root.as_mut()
        else {
            return;
        };
        *ratio = (204. / f32::from(viewport.width).max(1.)).min(0.35);
        if let Node::Split {
            axis,
            ratio,
            first,
            second,
            ..
        } = second.as_mut()
        {
            if search != (*axis == Axis::Vertical) {
                std::mem::swap(first, second);
            }
            *axis = if search {
                Axis::Vertical
            } else {
                Axis::Horizontal
            };
            *ratio = if search {
                (1. - 235. / f32::from(viewport.height).max(1.)).clamp(0.5, 0.8)
            } else {
                (256. / (f32::from(viewport.width) - if rail { 206. } else { 0. }).max(1.))
                    .min(0.40)
            };
        }
    }

    pub fn reset(&mut self) {
        let workflow = Widget::WORKFLOWS.into_iter().find(|&w| self.contains(w));
        let recovery = self.contains(Widget::Recovery);
        *self = Self::default();
        if let Some(w) = workflow {
            self.open(w, false);
        }
        if recovery {
            self.open(Widget::Recovery, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn single_widget_fills_then_second_splits_half() {
        let mut ws = Workspace::default();
        assert!(ws.close(Widget::Folders, true));
        assert!(ws.close(Widget::Note, true));
        assert_eq!(ws.root, Some(Node::Leaf(Widget::Notes)));
        assert_eq!(ws.count(), 1);

        ws.open(Widget::Note, true);
        assert_eq!(
            ws.root,
            Some(Node::Split {
                id: 3,
                axis: Axis::Horizontal,
                ratio: 0.5,
                first: Box::new(Node::Leaf(Widget::Notes)),
                second: Box::new(Node::Leaf(Widget::Note)),
            })
        );
    }

    #[test]
    fn dock_edges_swap_and_resize_clamp() {
        let mut ws = Workspace::default();
        assert!(ws.dock(Widget::Note, Some(Widget::Notes), Zone::Bottom));
        assert_eq!(ws.count(), 3);
        let split_id = match &ws.root {
            Some(Node::Split { second, .. }) => match second.as_ref() {
                Node::Split {
                    id,
                    axis: Axis::Vertical,
                    ratio,
                    first,
                    second,
                } => {
                    assert_eq!(*ratio, 0.5);
                    assert_eq!(first.as_ref(), &Node::Leaf(Widget::Notes));
                    assert_eq!(second.as_ref(), &Node::Leaf(Widget::Note));
                    *id
                }
                other => panic!("unexpected inner node: {other:?}"),
            },
            other => panic!("unexpected root: {other:?}"),
        };

        assert!(ws.resize(split_id, 0.01));
        assert_eq!(
            ws.root.as_ref().unwrap().ratio_of(split_id),
            Some(MIN_RATIO)
        );
        assert!(ws.resize(split_id, 0.99));
        assert_eq!(
            ws.root.as_ref().unwrap().ratio_of(split_id),
            Some(MAX_RATIO)
        );

        assert!(ws.dock(Widget::Folders, Some(Widget::Note), Zone::Center));
        assert!(ws.contains(Widget::Folders) && ws.contains(Widget::Note));
        assert!(matches!(
            &ws.root,
            Some(Node::Split { first, .. }) if first.as_ref() == &Node::Leaf(Widget::Note)
        ));
    }

    #[test]
    fn zone_detection_splits_edges_and_center() {
        let bounds = Bounds::new(point(px(100.), px(100.)), size(px(200.), px(100.)));
        assert_eq!(
            Zone::from_point(bounds, point(px(110.), px(150.))),
            Zone::Left
        );
        assert_eq!(
            Zone::from_point(bounds, point(px(290.), px(150.))),
            Zone::Right
        );
        assert_eq!(
            Zone::from_point(bounds, point(px(200.), px(105.))),
            Zone::Top
        );
        assert_eq!(
            Zone::from_point(bounds, point(px(200.), px(195.))),
            Zone::Bottom
        );
        assert_eq!(
            Zone::from_point(bounds, point(px(200.), px(150.))),
            Zone::Center
        );
    }

    #[test]
    fn workflow_replaces_in_place_and_close_all_clears_root() {
        let mut ws = Workspace::default();
        ws.replace_workflow(Some(Widget::Calendar));
        assert!(ws.contains(Widget::Calendar));
        ws.replace_workflow(Some(Widget::Settings));
        assert!(!ws.contains(Widget::Calendar) && ws.contains(Widget::Settings));
        ws.replace_workflow(None);
        assert!(!ws.contains(Widget::Settings));

        for w in Widget::BROWSE {
            assert!(ws.close(w, true));
        }
        assert_eq!(ws.root, None);
        assert!(ws.dock(Widget::Notes, None, Zone::Center));
        assert_eq!(ws.root, Some(Node::Leaf(Widget::Notes)));
    }

    #[test]
    fn float_move_resize_raise_and_dock_back() {
        let vp = size(px(1200.), px(740.));
        let mut ws = Workspace::default();
        assert!(ws.float(Widget::Note, vp));
        assert!(ws.is_floating(Widget::Note));
        assert!(!ws.is_tiled(Widget::Note));
        assert_eq!(ws.tiled_count(), 2);
        assert_eq!(ws.count(), 3);

        let before = ws.floating_rect(Widget::Note).unwrap();
        assert!(ws.move_floating(Widget::Note, 80., 60., vp));
        let moved = ws.floating_rect(Widget::Note).unwrap();
        assert_eq!((moved.x, moved.y), (80., 60.));
        assert_eq!((moved.w, moved.h), (before.w, before.h));

        assert!(ws.resize_floating(Widget::Note, ResizeEdge::BottomRight, moved, 90., 70., vp));
        let resized = ws.floating_rect(Widget::Note).unwrap();
        assert_eq!((resized.w, resized.h), (moved.w + 90., moved.h + 70.));

        assert!(ws.float(Widget::Folders, vp));
        assert_eq!(ws.floating.last().unwrap().widget, Widget::Folders);
        assert!(ws.raise(Widget::Note));
        assert_eq!(ws.floating.last().unwrap().widget, Widget::Note);

        assert!(ws.unfloat(Widget::Note));
        assert!(!ws.is_floating(Widget::Note));
        assert!(ws.is_tiled(Widget::Note));
    }
}
