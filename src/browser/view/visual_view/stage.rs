use super::*;
use crate::browser::visual::{
    Camera, Gesture, Visual,
    data::XY,
    document::{Edit, Ink},
};
use draw_rs_engine::{
    DrawElement, Shape, Viewport,
    geometry::{self, DrawAffine, DrawBounds},
};
use std::collections::HashMap;

fn ink((r, g, b): Ink) -> Hsla {
    rgb(u32::from_be_bytes([0, r, g, b])).into()
}
fn finite(p: XY) -> bool {
    p.0.is_finite() && p.1.is_finite()
}

#[derive(Clone, Copy)]
struct Projection {
    camera: Camera,
    bounds: Bounds<Pixels>,
    y: f64,
}
impl Projection {
    fn new(v: &Visual, bounds: Bounds<Pixels>) -> Self {
        let mut camera = v.loc.camera;
        if camera.zoom == 0. {
            let mut min = (f64::INFINITY, f64::INFINITY);
            let mut max = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            let mut include = |(x, y): XY| {
                min = (min.0.min(x), min.1.min(y));
                max = (max.0.max(x), max.1.max(y));
            };
            if let Some(map) = &v.results.map {
                for &p in &map.points {
                    include(p);
                }
            }
            if let Some(doc) = &v.doc {
                match &doc.current.model {
                    Model::Canvas(b) => {
                        for n in &b.nodes {
                            let (x, y) = n.pos();
                            let (w, h) = n.size();
                            include((x, y));
                            include((x + w, y + h));
                        }
                    }
                    Model::Draw(d) => {
                        for b in d.elements.iter().filter_map(geometry::transformed_bounds) {
                            include((b.min_x, b.min_y));
                            include((b.max_x, b.max_y));
                        }
                    }
                }
            }
            camera.zoom = 1.;
            if finite(min) && finite(max) {
                camera.center = (min.0 / 2. + max.0 / 2., min.1 / 2. + max.1 / 2.);
                let zoom =
                    |size: Pixels, span: f64| (f32::from(size) as f64 - 52.) / span.max(100.);
                camera.zoom = zoom(bounds.size.width, max.0 - min.0)
                    .min(zoom(bounds.size.height, max.1 - min.1))
                    .clamp(0.001, 4.);
            }
        }
        Self {
            bounds,
            camera,
            y: if v.loc.kind == Kind::Draw { -1. } else { 1. },
        }
    }
    fn world(self, p: Point<Pixels>) -> XY {
        let d = p - self.bounds.center();
        let c = self.camera;
        (
            c.center.0 + f32::from(d.x) as f64 / c.zoom,
            c.center.1 + self.y * f32::from(d.y) as f64 / c.zoom,
        )
    }
    fn screen(self, p: XY) -> Point<Pixels> {
        let c = self.camera;
        let limit = |v: f64| px(v.clamp(-1e6, 1e6) as f32);
        self.bounds.center()
            + point(
                limit((p.0 - c.center.0) * c.zoom),
                limit((p.1 - c.center.1) * c.zoom * self.y),
            )
    }
    fn rect(self, b: DrawBounds) -> Bounds<Pixels> {
        let a = self.screen((b.min_x, b.min_y));
        let z = self.screen((b.max_x, b.max_y));
        Bounds::from_corners(point(a.x, a.y.min(z.y)), point(z.x, a.y.max(z.y)))
    }
    fn hit(self, v: &Visual, p: XY) -> Option<usize> {
        if let Some(map) = &v.results.map {
            return map
                .points
                .iter()
                .rposition(|&(x, y)| (p.0 - x).hypot(p.1 - y) * self.camera.zoom <= 10.);
        }
        match &v.doc.as_ref()?.current.model {
            Model::Canvas(board) => board.nodes.iter().rposition(|n| {
                let (x, y) = n.pos();
                let (w, h) = n.size();
                (x..=x + w).contains(&p.0) && (y..=y + h).contains(&p.1)
            }),
            Model::Draw(d) => d.elements.iter().rposition(|item| {
                geometry::hit_test_item(
                    item,
                    p,
                    5.,
                    &Viewport {
                        zoom: self.camera.zoom,
                        ..Default::default()
                    },
                )
            }),
        }
    }
}

impl Browser {
    pub(super) fn zoom_visual(&mut self, scale: f64, anchor: Option<Point<Pixels>>) {
        let v = self.visual_mut();
        if v.gesture.is_some() {
            return;
        }
        let mut p = Projection::new(v, v.bounds.get());
        let origin = anchor.unwrap_or(p.bounds.center());
        let before = p.world(origin);
        p.camera.zoom = (p.camera.zoom * scale).clamp(0.001, 64.);
        let after = p.world(origin);
        p.camera.center.0 += before.0 - after.0;
        p.camera.center.1 += before.1 - after.1;
        if finite(p.camera.center) && p.camera.zoom.is_finite() {
            v.loc.camera = p.camera;
        }
    }
    pub(in crate::browser) fn pan_visual(&mut self, action: Command) {
        let v = self.visual_mut();
        let p = Projection::new(v, v.bounds.get());
        let delta = match action {
            Command::Left => (-40., 0.),
            Command::Right => (40., 0.),
            Command::Up => (0., -40.),
            _ => (0., 40.),
        };
        v.loc.camera = Camera {
            zoom: p.camera.zoom,
            center: p.world(p.bounds.center() + point(px(delta.0), px(delta.1))),
        };
    }
    pub(super) fn center_node(&mut self, i: usize) {
        let v = self.visual_mut();
        let mut c = Projection::new(v, v.bounds.get()).camera;
        c.center = v.results.map.as_ref().unwrap().points[i];
        v.loc.camera = c;
    }
    fn begin_gesture(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let v = self.visual_mut();
        v.stop_gesture();
        let p = Projection::new(v, v.bounds.get());
        let start = p.world(position);
        if !finite(start) {
            return;
        }
        let mut moving = false;
        let mut resize = None;
        if v.tool == Tool::Select {
            if let Some(i) = p.hit(v, start) {
                if v.connecting.is_some() {
                    self.select_visual(i, cx);
                    return;
                }
                if let Some(doc) = &v.doc
                    && let Model::Canvas(board) = &doc.current.model
                {
                    let n = &board.nodes[i];
                    let (x, y) = n.pos();
                    let (w, h) = n.size();
                    if v.loc.selection.as_deref() == Some(n.id())
                        && (x + w - start.0).hypot(y + h - start.1) * p.camera.zoom <= 14.
                    {
                        resize = Some((w, h));
                    }
                }
                v.select(i);
                moving = v.doc.is_some();
                if let Some(n) = v.shown.iter().position(|&n| n == i) {
                    v.scroll.scroll_to_item(n, ScrollStrategy::Nearest);
                }
            } else if v.doc.is_some() {
                v.loc.selection = None;
            }
        }
        v.gesture = Some(Gesture {
            start,
            points: vec![start],
            moving,
            resize,
            camera: p.camera,
        });
        cx.notify();
    }
    fn drag_visual(&mut self, position: Point<Pixels>, end: bool, cx: &mut Context<Self>) {
        let v = self.visual_mut();
        if v.gesture.is_none() {
            return;
        }
        let mut p = Projection::new(v, v.bounds.get());
        let g = v.gesture.as_mut().unwrap();
        p.camera = g.camera;
        let to = p.world(position);
        if !finite(to) {
            v.stop_gesture();
            return;
        }
        let delta = (to.0 - g.start.0, to.1 - g.start.1);
        if !g.moving && matches!(v.tool, Tool::Select | Tool::Pan) {
            let c = (g.camera.center.0 - delta.0, g.camera.center.1 - delta.1);
            if finite(c) {
                v.loc.camera = Camera {
                    center: c,
                    ..g.camera
                };
            }
        } else if v.tool == Tool::Pen {
            let last = *g.points.last().unwrap();
            if (to.0 - last.0).hypot(to.1 - last.1) * p.camera.zoom >= 1. {
                if g.points.len() >= 16384 {
                    v.stop_gesture();
                    self.session.flow.message =
                        Some("Stroke too long. Draw shorter segments.".into());
                    cx.notify();
                    return;
                }
                g.points.push(to);
            }
        } else {
            g.points.truncate(1);
            g.points.push(to);
        }
        if end {
            let g = v.gesture.take().unwrap();
            if g.moving && delta.0.hypot(delta.1) * p.camera.zoom > 2. {
                v.loc.camera = g.camera;
                let edit = match g.resize {
                    Some((w, h)) => Edit::Size((w + delta.0, h + delta.1)),
                    None => Edit::Move(delta),
                };
                self.edit_visual(edit, cx);
            } else if !g.moving && g.points.len() > 1 {
                v.loc.camera = g.camera;
                let tool = v.tool;
                self.edit_visual(Edit::Paint(tool, g.points), cx);
            }
        }
        cx.notify();
    }
    pub(super) fn visual_stage(&self, t: Theme, cx: &Context<Self>) -> Stateful<Div> {
        let view = cx.entity();
        let owner = self.visual().bounds.clone();
        let active = move |b: &Browser| {
            b.session.palette.is_none()
                && !b.session.flow.writing
                && b.session.flow.job.task.is_none()
                && b.session.flow.confirm.is_none()
                && b.session
                    .flow
                    .visual
                    .as_ref()
                    .is_some_and(|v| std::rc::Rc::ptr_eq(&owner, &v.bounds) && v.form.is_none())
        };
        let down = active.clone();
        let drag = active.clone();
        let up = active.clone();
        div()
            .id("visual-stage")
            .role(Role::Group)
            .aria_label("Workspace. Use Items to select by name.")
            .bg(t.canvas)
            .border_1()
            .border_color(t.edge)
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |b, e: &MouseDownEvent, _, cx| {
                    if down(b) && !b.session.flow.composing(cx) {
                        b.session.focus = Some(b.focus.workflow.clone());
                        b.begin_gesture(e.position, cx)
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |b, e: &MouseMoveEvent, w, cx| {
                if drag(b) && b.visual().gesture.is_some() {
                    if e.pressed_button != Some(MouseButton::Left) || !w.is_window_active() {
                        b.visual_mut().stop_gesture();
                        cx.notify();
                    } else {
                        b.drag_visual(e.position, false, cx);
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |b, e: &MouseUpEvent, w, cx| {
                    if up(b) && w.is_window_active() {
                        b.drag_visual(e.position, true, cx)
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|b, _, _, cx| {
                    if let Some(v) = &mut b.session.flow.visual
                        && v.gesture.is_some()
                    {
                        v.stop_gesture();
                        cx.notify();
                    }
                }),
            )
            .on_scroll(cx.listener(move |b, e: &ScrollEvent, _, cx| {
                if active(b) {
                    let dy = f32::from(e.delta.pixel_delta(px(20.)).y);
                    b.zoom_visual((dy as f64 * 0.006).exp(), Some(e.position));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        view.update(cx, |b, cx| {
                            if let Some(v) = &b.session.flow.visual {
                                v.bounds.set(bounds);
                                paint(v, Projection::new(v, bounds), t, w, cx);
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

// Skip subpixel segments only for painting. Hit testing and saves use every sample.
fn stroke_vertices(points: &[XY], pixels_per_unit: f64) -> impl Iterator<Item = XY> + '_ {
    let threshold = (0.25 / pixels_per_unit).powi(2);
    let mut previous: Option<XY> = None;
    points.iter().enumerate().filter_map(move |(i, &point)| {
        if i + 1 < points.len()
            && let Some((x, y)) = previous
            && (point.0 - x).powi(2) + (point.1 - y).powi(2) < threshold
        {
            return None;
        }
        previous = Some(point);
        Some(point)
    })
}

fn path(
    w: &mut Window,
    p: Projection,
    points: impl IntoIterator<Item = XY>,
    color: Hsla,
    width: f32,
) {
    let mut line = PathBuilder::stroke(px(width));
    let mut count = 0;
    for pos in points {
        if !finite(pos) {
            return;
        }
        let q = p.screen(pos);
        if count == 0 {
            line.move_to(q);
        } else {
            line.line_to(q);
        }
        count += 1;
    }
    if count > 1
        && let Ok(path) = line.build()
    {
        w.paint_path(path, color);
    }
}
fn shape_label(w: &Window, text: &str, color: Hsla, size: f32) -> ShapedLine {
    let text: SharedString = text
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(100)
        .collect::<String>()
        .into();
    let run = TextRun {
        len: text.len(),
        font: w.text_style().font(),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    w.text_system().shape_line(text, px(size), &[run], None)
}
fn label(w: &mut Window, cx: &mut App, at: Point<Pixels>, text: &str, color: Hsla, size: f32) {
    let line = shape_label(w, text, color, size);
    let _ = line.paint(at, px(size + 2.), TextAlign::Left, None, w, cx);
}
fn closed(corners: [XY; 4]) -> impl Iterator<Item = XY> {
    corners.into_iter().chain([corners[0]])
}
fn paint(v: &Visual, p: Projection, t: Theme, w: &mut Window, cx: &mut App) {
    let selected = |id: &str| v.loc.selection.as_deref() == Some(id);
    if let Some(map) = &v.results.map {
        let rows = v.rows();
        for &(a, b) in &map.edges {
            let (x, y) = map.points[a];
            let (x2, y2) = map.points[b];
            if !p.bounds.intersects(
                &p.rect(DrawBounds::from_corners(x, y, x2, y2))
                    .dilate(px(2.)),
            ) {
                continue;
            }
            let highlight = selected(&rows[a].id) || selected(&rows[b].id);
            path(
                w,
                p,
                [map.points[a], map.points[b]],
                if highlight { t.accent } else { t.rule },
                if highlight { 2. } else { 1. },
            );
        }
        for (i, &pos) in map.points.iter().enumerate() {
            let pt = p.screen(pos);
            if !p.bounds.contains(&pt) {
                continue;
            }
            let on = selected(&rows[i].id);
            if on {
                w.paint_quad(
                    fill(
                        Bounds::new(pt - point(px(18.), px(18.)), size(px(36.), px(36.))),
                        t.selected,
                    )
                    .corner_radii(px(18.))
                    .border_widths(px(1.))
                    .border_color(t.accent),
                );
            }
            let r = if on { px(9.) } else { px(5.) };
            w.paint_quad(
                fill(
                    Bounds::new(pt - point(r, r), size(r * 2., r * 2.)),
                    if on || map.points.len() < 40 {
                        t.accent
                    } else {
                        t.muted
                    },
                )
                .corner_radii(r),
            );
            if on || map.points.len() < 40 || p.camera.zoom > 1.5 {
                let line = shape_label(w, &rows[i].label, if on { t.accent } else { t.ink }, 13.);
                let gap = if on { px(22.) } else { px(10.) };
                let x = if pt.x + gap + line.width > p.bounds.right() {
                    (pt.x - gap - line.width).max(p.bounds.left())
                } else {
                    pt.x + gap
                };
                let at = point(x, pt.y - px(7.));
                let _ = line.paint(at, px(15.), TextAlign::Left, None, w, cx);
            }
        }
    }
    let Some(doc) = &v.doc else { return };
    let mut offset = (0., 0.);
    if let Some(g) = &v.gesture
        && g.moving
    {
        let end = g.points.last().unwrap();
        offset = (end.0 - g.start.0, end.1 - g.start.1);
    }
    match &doc.current.model {
        Model::Canvas(board) => {
            let rect = |n: &CanvasNode| {
                let (x, y) = n.pos();
                let (w, h) = n.size();
                let b = DrawBounds::from_corners(x, y, x + w, y + h);
                if selected(n.id()) {
                    if v.gesture.as_ref().is_some_and(|g| g.resize.is_some()) {
                        DrawBounds::from_corners(
                            x,
                            y,
                            x + (w + offset.0).max(1.),
                            y + (h + offset.1).max(1.),
                        )
                    } else {
                        b.translated(offset.0, offset.1)
                    }
                } else {
                    b
                }
            };
            let nodes: HashMap<_, _> = board.nodes.iter().map(|n| (n.id(), rect(n))).collect();
            for e in &board.edges {
                let a = nodes[e.from_node.as_str()].center();
                let b = nodes[e.to_node.as_str()].center();
                if !p.bounds.intersects(
                    &p.rect(DrawBounds::from_corners(a.0, a.1, b.0, b.1))
                        .dilate(px(2.)),
                ) {
                    continue;
                }
                let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
                let c = if selected(&e.id) { t.warning } else { t.accent };
                path(w, p, [a, b], c, 2.);
                if let Some(text) = &e.label
                    && p.bounds.contains(&p.screen(mid))
                {
                    label(w, cx, p.screen(mid), text, c, 12.);
                }
            }
            for n in &board.nodes {
                let bounds = p.rect(rect(n));
                if !bounds.intersects(&p.bounds) {
                    continue;
                }
                let on = selected(n.id());
                let group = matches!(n, CanvasNode::Group(_));
                w.paint_quad(
                    fill(
                        bounds,
                        if group {
                            t.selected.opacity(0.22)
                        } else if on {
                            t.selected
                        } else {
                            t.rail
                        },
                    )
                    .border_widths(px(if on { 2. } else { 1. }))
                    .border_color(if on { t.accent } else { t.muted })
                    .corner_radii(px(4.)),
                );
                if on {
                    w.paint_quad(fill(
                        Bounds::new(
                            bounds.bottom_right() - point(px(10.), px(10.)),
                            size(px(10.), px(10.)),
                        ),
                        t.accent,
                    ));
                }
                if bounds.size.width > px(20.) && bounds.size.height > px(13.) {
                    let color = if matches!(n, CanvasNode::File(_)) {
                        t.accent
                    } else {
                        t.ink
                    };
                    w.with_content_mask(Some(ContentMask { bounds }), |w| {
                        label(
                            w,
                            cx,
                            bounds.origin + point(px(6.), px(5.)),
                            n.text(),
                            color,
                            13.,
                        )
                    });
                }
            }
        }
        Model::Draw(d) => {
            if let Some(bg) = d.background.as_deref().and_then(|s| s.strip_prefix('#'))
                && bg.len() == 6
                && let Ok(color) = u32::from_str_radix(bg, 16)
            {
                w.paint_quad(fill(p.bounds, rgb(color)));
            }
            for item in &d.elements {
                let on = selected(item.id.as_str());
                let mut tr = item.transform;
                if on {
                    tr.translate_x += offset.0;
                    tr.translate_y += offset.1;
                }
                let Some(bounds) = geometry::transformed_bounds_with_transform(item, &tr) else {
                    continue;
                };
                if !p.bounds.intersects(&p.rect(bounds).dilate(px(4.))) {
                    continue;
                }
                let transform = DrawAffine::new(&tr);
                let apply = |q| transform.transform_point(q);
                match &item.element {
                    DrawElement::Stroke(s) => {
                        let points = stroke_vertices(&s.points, tr.scale * p.camera.zoom);
                        path(w, p, points.map(apply), ink(s.color), 2.)
                    }
                    DrawElement::Text(text) => label(
                        w,
                        cx,
                        p.screen((bounds.min_x, bounds.max_y)),
                        &text.content,
                        ink(text.color),
                        (12. * p.camera.zoom).clamp(4., 144.) as f32,
                    ),
                    DrawElement::Shape(shape) => match *shape {
                        Shape::Rect {
                            x,
                            y,
                            width,
                            height,
                            color,
                        } => path(
                            w,
                            p,
                            closed(DrawBounds::from_corners(x, y, x + width, y + height).corners())
                                .map(apply),
                            ink(color),
                            2.,
                        ),
                        Shape::Diamond {
                            x,
                            y,
                            width,
                            height,
                            color,
                        } => path(
                            w,
                            p,
                            closed([
                                (x + width / 2., y),
                                (x + width, y + height / 2.),
                                (x + width / 2., y + height),
                                (x, y + height / 2.),
                            ])
                            .map(apply),
                            ink(color),
                            2.,
                        ),
                        Shape::Ellipse {
                            x,
                            y,
                            width,
                            height,
                            color,
                        } => path(
                            w,
                            p,
                            (0..=96).map(|i| {
                                let angle = i as f64 * std::f64::consts::TAU / 96.;
                                apply((
                                    x + width * (1. + angle.cos()) / 2.,
                                    y + height * (1. + angle.sin()) / 2.,
                                ))
                            }),
                            ink(color),
                            2.,
                        ),
                        Shape::Line {
                            x1,
                            y1,
                            x2,
                            y2,
                            color,
                        }
                        | Shape::Arrow {
                            x1,
                            y1,
                            x2,
                            y2,
                            color,
                        } => {
                            path(w, p, [apply((x1, y1)), apply((x2, y2))], ink(color), 2.);
                            if matches!(shape, Shape::Arrow { .. }) {
                                let [a, b] = geometry::arrow_head_points(x1, y1, x2, y2);
                                path(w, p, [apply(a), apply((x2, y2)), apply(b)], ink(color), 2.);
                            }
                        }
                    },
                }
                if on {
                    w.paint_quad(
                        fill(p.rect(bounds).dilate(px(4.)), t.selected.opacity(0.1))
                            .border_widths(px(1.))
                            .border_color(t.accent),
                    );
                }
            }
        }
    }
    if let Some(g) = &v.gesture
        && !g.moving
        && g.points.len() > 1
    {
        if v.tool == Tool::Rect {
            let (x, y) = g.start;
            let (a, b) = g.points[1];
            path(
                w,
                p,
                closed(DrawBounds::from_corners(x, y, a, b).corners()),
                ink(v.ink),
                2.,
            );
        } else {
            path(w, p, g.points.iter().copied(), ink(v.ink), 2.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::stroke_vertices;

    #[test]
    fn stroke_projection_keeps_endpoints_and_recovers_detail_on_zoom() {
        let points = [(0., 0.), (0.1, 0.), (0.2, 0.), (0.3, 0.), (0.3, -0.1)];
        assert!(stroke_vertices(&points, 1.).eq([points[0], points[3], points[4]]));
        assert!(stroke_vertices(&points, 4.).eq(points));
        assert!(stroke_vertices(&points[..2], 1.).eq(points[..2].iter().copied()));
    }
}
