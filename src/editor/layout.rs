use super::Buffer;
use gpui::*;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

struct Line {
    start: usize,
    end: usize,
    next: Option<usize>,
    shape: WrappedLine,
    origin: Point<Pixels>,
}

fn line_start(text: &str, index: usize) -> usize {
    text[..index].rfind('\n').map_or(0, |i| i + 1)
}

impl Line {
    fn position(&self, index: usize, h: Pixels) -> Point<Pixels> {
        self.shape
            .position_for_index(index.clamp(self.start, self.end) - self.start, h)
            .unwrap_or_default()
    }

    fn hit(&self, text: &str, p: Point<Pixels>, h: Pixels) -> usize {
        let i = self
            .shape
            .closest_index_for_position(p, h)
            .unwrap_or_else(|i| i)
            .min(self.end - self.start);
        self.start
            + text[self.start..self.end]
                .grapheme_indices(true)
                .map(|(i, _)| i)
                .find(|&n| n >= i)
                .unwrap_or(self.end - self.start)
    }
}

/// Byte anchor plus a pixel offset inside its wrapped logical line. Only the
/// viewport is shaped, including after a jump to the end of a large document.
pub(super) struct Viewport {
    wrap: bool,
    markdown: bool,
    top: usize,
    shift: Point<Pixels>,
    bounds: Bounds<Pixels>,
    height: Pixels,
    style: TextStyle,
    lines: Vec<Line>,
}

impl Viewport {
    pub fn new(wrap: bool, markdown: bool) -> Self {
        Self {
            wrap,
            markdown,
            top: 0,
            shift: Point::default(),
            bounds: Bounds::default(),
            height: px(22.),
            style: TextStyle::default(),
            lines: Vec::new(),
        }
    }
    fn line(&self, text: &str, start: usize, w: &Window) -> Line {
        let tail = &text[start..];
        let raw = tail.split('\n').next().unwrap_or("");
        let next = (raw.len() < tail.len()).then_some(start + raw.len() + 1);
        let source = raw.strip_suffix('\r').unwrap_or(raw);
        let display = if source.is_empty() {
            " ".to_owned()
        } else {
            source.replace('\t', " ")
        };
        let run = TextRun {
            len: display.len(),
            font: self.style.font(),
            color: self.style.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut runs = vec![run];
        if self.markdown
            && let Some((marker, _)) = display.split_once(' ')
        {
            let heading = (1..=6).contains(&marker.len()) && marker.bytes().all(|c| c == b'#');
            if heading || matches!(marker, ">" | "-" | "*" | "+") {
                let colors = crate::signal::Colors::new(w);
                let mut tail = runs[0].clone();
                runs[0].len = marker.len();
                runs[0].color = colors.accent;
                tail.len -= marker.len();
                if heading {
                    tail.font.weight = FontWeight::BOLD;
                }
                if marker == ">" {
                    tail.font.style = FontStyle::Italic;
                    tail.color = colors.quote;
                }
                runs.push(tail);
            }
        }
        let width = self
            .wrap
            .then_some((self.bounds.size.width - px(3.)).max(px(12.)));
        let shape = w
            .text_system()
            .shape_text(
                display.into(),
                self.style.font_size.to_pixels(w.rem_size()),
                &runs,
                width,
                None,
            )
            .expect("valid text run")
            .remove(0);
        Line {
            start,
            end: start + source.len(),
            next,
            shape,
            origin: Point::default(),
        }
    }
    pub fn page(&self) -> i32 {
        (self.bounds.size.height / self.height).floor().max(1.) as i32
    }
    pub fn edge(&self, text: &str, i: usize, end: bool, w: &Window) -> usize {
        let line = self.line(text, line_start(text, i), w);
        let p = line.position(i, self.height);
        line.hit(
            text,
            point(if end { px(1e7) } else { px(0.) }, p.y),
            self.height,
        )
    }
    pub fn vertical(
        &self,
        text: &str,
        i: usize,
        x: Option<Pixels>,
        rows: i32,
        w: &Window,
    ) -> (usize, Pixels) {
        let mut line = self.line(text, line_start(text, i), w);
        let point0 = line.position(i, self.height);
        let x = x.unwrap_or(point0.x);
        let mut y = point0.y + self.height * rows as f32;
        while y < px(0.) && line.start > 0 {
            line = self.line(text, line_start(text, line.start - 1), w);
            y += line.shape.size(self.height).height;
        }
        while y >= line.shape.size(self.height).height
            && let Some(next) = line.next
        {
            y -= line.shape.size(self.height).height;
            line = self.line(text, next, w);
        }
        y = y.clamp(px(0.), line.shape.size(self.height).height - self.height);
        (line.hit(text, point(x, y), self.height), x)
    }
    pub fn scroll(&mut self, delta: Point<Pixels>) {
        self.shift.y -= delta.y;
        if !self.wrap {
            self.shift.x = (self.shift.x - delta.x).max(px(0.));
        }
    }
    pub fn drag_scroll(&mut self, p: Point<Pixels>) {
        if p.y < self.bounds.top() {
            self.shift.y -= self.height;
        }
        if p.y > self.bounds.bottom() {
            self.shift.y += self.height;
        }
    }
    pub fn hit(&self, p: Point<Pixels>, text: &str) -> Option<usize> {
        let row = self
            .lines
            .iter()
            .rev()
            .find(|line| p.y >= line.origin.y)
            .or_else(|| self.lines.first())?;
        if row.end > text.len()
            || !text.is_char_boundary(row.start)
            || !text.is_char_boundary(row.end)
        {
            return None;
        }
        let mut local = p - row.origin;
        local.y = local
            .y
            .clamp(px(0.), row.shape.size(self.height).height - self.height);
        Some(row.hit(text, local, self.height))
    }
    pub fn rectangles(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        let mut rects = Vec::new();
        for row in &self.lines {
            if range.start > row.end || range.end < row.start {
                continue;
            }
            let start = row.position(range.start, self.height);
            let end = row.position(range.end, self.height);
            let mut y = start.y;
            while y <= end.y {
                let left = if y == start.y { start.x } else { px(0.) };
                let right = if y == end.y {
                    end.x + if range.end > row.end { px(5.) } else { px(0.) }
                } else {
                    self.bounds.size.width
                };
                rects.push(Bounds::new(
                    row.origin + point(left, y),
                    size((right - left).max(px(2.)), self.height),
                ));
                y += self.height;
            }
        }
        rects
    }

    fn layout(&mut self, text: &str, w: &Window) {
        self.lines.clear();
        let h = self.height;
        while self.shift.y < px(0.) && self.top > 0 {
            self.top = line_start(text, self.top - 1);
            self.shift.y += self.line(text, self.top, w).shape.size(h).height;
        }
        self.shift.y = self.shift.y.max(px(0.));
        let mut start = self.top;
        let mut y = self.bounds.top() - self.shift.y;
        loop {
            let mut line = self.line(text, start, w);
            let height = line.shape.size(h).height;
            let next = line.next;
            if self.lines.is_empty()
                && y + height <= self.bounds.top()
                && let Some(n) = next
            {
                self.top = n;
                self.shift.y -= height;
            } else {
                if next.is_none() && self.lines.is_empty() && self.shift.y > height - h {
                    self.shift.y = height - h;
                    y = self.bounds.top() - self.shift.y;
                }
                line.origin = point(self.bounds.left() - self.shift.x, y);
                self.lines.push(line);
            }
            y += height;
            if y >= self.bounds.bottom() {
                break;
            }
            let Some(n) = next else { break };
            start = n;
        }
    }

    pub fn paint(
        &mut self,
        b: &Buffer,
        bounds: Bounds<Pixels>,
        reveal: bool,
        focused: bool,
        w: &mut Window,
        cx: &mut App,
    ) {
        let colors = crate::signal::Colors::new(w);
        let mut bounds = bounds;
        let gutter = if b.title {
            px(0.)
        } else if bounds.size.width >= px(720.) {
            px(48.)
        } else {
            px(38.)
        };
        bounds.origin.x += gutter;
        bounds.size.width = (bounds.size.width - gutter).max(px(1.));
        let reveal = reveal || self.bounds.size != bounds.size;
        self.bounds = bounds;
        self.height = w.line_height().max(px(1.));
        self.style = w.text_style();
        let text = b.text.as_str();
        self.top = line_start(text, text.floor_char_boundary(self.top.min(text.len())));
        if b.title {
            self.top = 0;
            self.shift.y = px(0.);
        }
        self.layout(text, w);
        let cursor = b.selection.cursor;
        if reveal {
            if !self
                .lines
                .iter()
                .any(|line| (line.start..=line.end).contains(&cursor))
            {
                self.top = line_start(text, cursor);
                self.shift.y = px(0.);
                self.layout(text, w);
            }
            if let Some(rect) = self.rectangles(cursor..cursor).first() {
                let old = self.shift;
                self.shift.y += (rect.bottom() - bounds.bottom()).max(px(0.))
                    + (rect.top() - bounds.top()).min(px(0.));
                if !self.wrap {
                    self.shift.x += (rect.right() - bounds.right()).max(px(0.))
                        + (rect.left() - bounds.left()).min(px(0.));
                    self.shift.x = self.shift.x.max(px(0.));
                }
                if old != self.shift {
                    self.layout(text, w);
                }
            }
        }
        // Keep context above the final line, especially after Ctrl+End on a trailing newline.
        if (self.top > 0 || self.shift.y > px(0.))
            && let Some(last) = self.lines.last()
            && last.next.is_none()
        {
            let gap = bounds.bottom() - last.origin.y - last.shape.size(self.height).height;
            if gap > px(0.) {
                self.shift.y -= gap;
                self.layout(text, w);
            }
        }
        if !b.title {
            let first = text[..self.top].matches('\n').count() + 1;
            for (i, row) in self.lines.iter().enumerate() {
                let label = (first + i).to_string();
                let active = (row.start..=row.end).contains(&cursor);
                let run = TextRun {
                    len: label.len(),
                    font: self.style.font(),
                    color: if active { colors.accent } else { colors.muted },
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let number = w
                    .text_system()
                    .shape_line(label.into(), px(12.), &[run], None);
                let origin = point(bounds.left() - gutter, row.origin.y);
                let _ = number.paint(
                    origin,
                    self.height,
                    TextAlign::Right,
                    Some(gutter - px(12.)),
                    w,
                    cx,
                );
            }
        }
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            let selection = b.selection.range();
            if !selection.is_empty() || focused {
                for rect in self.rectangles(selection.clone()) {
                    w.paint_quad(fill(
                        rect,
                        if selection.is_empty() {
                            colors.accent
                        } else {
                            colors.accent.opacity(0.28)
                        },
                    ));
                }
            }
            if let Some(mark) = &b.marked {
                for mut rect in self.rectangles(mark.clone()) {
                    rect.origin.y = rect.bottom() - px(2.);
                    rect.size.height = px(1.);
                    w.paint_quad(fill(rect, self.style.color));
                }
            }
            for row in &self.lines {
                let _ = row
                    .shape
                    .paint(row.origin, self.height, TextAlign::Left, None, w, cx);
            }
        });
    }
}
