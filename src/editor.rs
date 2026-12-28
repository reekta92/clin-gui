// Native text handling adapted from GPUI 0.3.0 examples/input.rs (Zed Industries, Apache-2.0).
mod buffer;
mod layout;
pub use buffer::supported;
use buffer::{Buffer, Selection, byte};
use gpui::{prelude::*, *};
use layout::Viewport;
use std::ops::Range;

pub struct Field {
    pub buffer: Buffer,
    pub readonly: bool,
    focus: FocusHandle,
    view: Viewport,
    dragging: bool,
    preferred: Option<Pixels>,
    reveal: bool,
}

#[cfg(test)]
mod tests;

/// Match clin-core's literal search, but paint and select ranges in the original UTF-8.
pub(crate) fn match_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    use unicode_segmentation::UnicodeSegmentation;
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let lower = text.to_lowercase();
    let matches = lower.match_indices(&query);
    if text.is_ascii() {
        return matches.map(|(i, part)| i..i + part.len()).collect();
    }
    // A lowercase letter can change length (İ → i + combining dot).
    let mut source = Vec::with_capacity(lower.len());
    for (i, glyph) in text.grapheme_indices(true) {
        let bytes = glyph
            .chars()
            .flat_map(char::to_lowercase)
            .map(char::len_utf8)
            .sum();
        source.extend(std::iter::repeat_n(i..i + glyph.len(), bytes));
    }
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for (i, part) in matches {
        let start = source[i].start;
        let end = source[i + part.len() - 1].end;
        if let Some(last) = ranges.last_mut()
            && last.end > start
        {
            last.end = end;
        } else {
            ranges.push(start..end);
        }
    }
    ranges
}

impl Focusable for Field {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Field {
    pub fn new(
        text: String,
        title: bool,
        wrap: bool,
        readonly: bool,
        markdown: bool,
        cx: &App,
    ) -> Self {
        Self {
            buffer: Buffer::new(text, title),
            readonly,
            focus: cx.focus_handle().tab_stop(true),
            view: Viewport::new(wrap && !title, markdown),
            dragging: false,
            preferred: None,
            reveal: true,
        }
    }
    pub fn current_line(&self) -> usize {
        1 + self.buffer.text[..self.buffer.selection.cursor]
            .matches('\n')
            .count()
    }

    pub fn current_column(&self) -> usize {
        use unicode_segmentation::UnicodeSegmentation;
        let before = &self.buffer.text[..self.buffer.selection.cursor];
        before.rsplit('\n').next().unwrap().graphemes(true).count() + 1
    }

    pub fn jump(&mut self, line: usize, query: Option<&str>, cx: &mut Context<Self>) {
        if self.buffer.composing() {
            return;
        }
        let text = &self.buffer.text;
        let start = if line <= 1 {
            0
        } else {
            text.match_indices('\n')
                .nth(line - 2)
                .map_or(text.len(), |(i, _)| i + 1)
        };
        let end = start
            + text[start..]
                .split('\n')
                .next()
                .unwrap_or("")
                .trim_end_matches('\r')
                .len();
        let range = query
            .and_then(|q| match_ranges(&text[start..end], q).into_iter().next())
            .map_or(start..end, |r| start + r.start..start + r.end);
        self.buffer.select(range.start, false);
        self.buffer.select(range.end, true);
        self.reveal = true;
        cx.notify();
    }
    fn changed(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.preferred = None;
        self.reveal = true;
        w.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    pub fn cancel(&mut self, w: &Window, cx: &mut Context<Self>) {
        self.buffer.cancel();
        self.changed(w, cx);
    }
    fn insert(&mut self, text: &str, typing: bool, w: &Window, cx: &mut Context<Self>) {
        if self.readonly {
            return;
        }
        self.buffer
            .replace(self.buffer.selection.range(), text, false, typing);
        self.changed(w, cx);
    }
    fn key(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        if self.buffer.composing() || m.alt || m.platform {
            return;
        }
        let b = &mut self.buffer;
        let sel = b.selection;
        let range = sel.range();
        let mut preferred = None;
        match (m.control, key) {
            (true, "a") => {
                b.select(0, false);
                b.select(b.text.len(), true);
            }
            (true, "c" | "x") => {
                if !range.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(b.text[range].to_owned()));
                    if key == "x" {
                        self.insert("", false, w, cx);
                    }
                }
            }
            (true, "v") => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.insert(&text, false, w, cx);
                }
            }
            (true, "z") if !self.readonly => b.history(m.shift),
            (false, "enter") if b.title => w.focus_next(cx),
            (false, "enter") => self.insert("\n", false, w, cx),
            (_, "backspace" | "delete") if !self.readonly => {
                let other = b.horizontal(key == "delete", m.control);
                let remove = if range.is_empty() {
                    other.min(sel.cursor)..other.max(sel.cursor)
                } else {
                    range
                };
                b.replace(remove, "", false, false);
            }
            (_, "left" | "right") => {
                let right = key == "right";
                let to = if !m.shift && !range.is_empty() {
                    if right { range.end } else { range.start }
                } else {
                    b.horizontal(right, m.control)
                };
                b.select(to, m.shift);
            }
            (_, "home" | "end") => {
                let end = key == "end";
                let to = if m.control {
                    if end { b.text.len() } else { 0 }
                } else {
                    self.view.edge(&b.text, sel.cursor, end, w)
                };
                b.select(to, m.shift);
            }
            (false, "up" | "down" | "pageup" | "pagedown") => {
                let rows = if key.starts_with("page") {
                    self.view.page()
                } else {
                    1
                };
                let (to, x) = self.view.vertical(
                    &b.text,
                    sel.cursor,
                    self.preferred,
                    if key.ends_with("up") { -rows } else { rows },
                    w,
                );
                preferred = Some(x);
                b.select(to, m.shift);
            }
            _ => return,
        }
        self.changed(w, cx);
        self.preferred = preferred;
        cx.stop_propagation();
    }
    fn pointer(&mut self, p: Point<Pixels>, extend: bool, w: &Window, cx: &mut Context<Self>) {
        if self.buffer.composing() {
            return;
        }
        if let Some(offset) = self.view.hit(p, &self.buffer.text) {
            self.buffer.select(offset, extend);
            self.preferred = None;
            w.notify_text_selection_changed(&self.focus);
            cx.notify();
        }
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let b = &self.buffer;
        let range = b.bytes(r).range();
        *actual = Some(b.utf16(range.start)..b.utf16(range.end));
        Some(b.text[range].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let b = &self.buffer;
        let range = b.selection.range();
        Some(UTF16Selection {
            range: b.utf16(range.start)..b.utf16(range.end),
            reversed: b.selection.anchor > b.selection.cursor,
        })
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, w: &mut Window, cx: &mut Context<Self>) {
        let s = self.buffer.bytes(r);
        self.buffer.select(s.anchor, false);
        self.buffer.select(s.cursor, true);
        self.changed(w, cx);
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.buffer.text.encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let b = &self.buffer;
        b.marked.as_ref().map(|r| b.utf16(r.start)..b.utf16(r.end))
    }
    fn unmark_text(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.buffer.commit_mark();
        self.changed(w, cx);
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.readonly {
            return;
        }
        let b = &mut self.buffer;
        let typing = r.is_none() && text.chars().count() == 1;
        let range = r
            .map(|r| b.bytes(r).range())
            .or_else(|| b.marked.clone())
            .unwrap_or_else(|| b.selection.range());
        b.replace(range, text, false, typing);
        self.changed(w, cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.readonly {
            return;
        }
        let b = &mut self.buffer;
        if text.is_empty() {
            self.cancel(w, cx);
            return;
        }
        let range = r
            .map(|r| b.bytes(r).range())
            .or_else(|| b.marked.clone())
            .unwrap_or_else(|| b.selection.range());
        let start = range.start;
        b.replace(range, text, true, false);
        if !b.rejected
            && let Some(s) = selected
        {
            b.selection = Selection {
                anchor: start + byte(text, s.start),
                cursor: start + byte(text, s.end),
            };
        }
        self.changed(w, cx);
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.view
            .rectangles(self.buffer.bytes(r).range())
            .into_iter()
            .next()
    }
    fn selection_bounds_for_range(
        &mut self,
        r: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.view.rectangles(self.buffer.bytes(r).range())
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.buffer.utf16(self.view.hit(p, &self.buffer.text)?))
    }
}

impl Render for Field {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let title = self.buffer.title;
        div()
            .id(if title { "title-field" } else { "body-field" })
            .track_focus(&self.focus)
            .role(if title {
                Role::TextInput
            } else {
                Role::MultilineTextInput
            })
            .aria_label(if title { "Note title" } else { "Note body" })
            .aria_value(self.buffer.text.clone())
            .size_full()
            .overflow_hidden()
            .cursor(CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    this.focus.focus(w, cx);
                    this.dragging = true;
                    this.pointer(e.position, e.modifiers.shift, w, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let delta = e.delta.pixel_delta(px(22.));
                this.view.scroll(delta);
                this.reveal = false;
                cx.notify();
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        let focus = entity.focus_handle(cx);
                        w.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                        entity.update(cx, |field, cx| {
                            field.view.paint(
                                &field.buffer,
                                bounds,
                                std::mem::take(&mut field.reveal),
                                focus.is_focused(w),
                                w,
                                cx,
                            );
                        });
                        w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                            if phase == DispatchPhase::Bubble && entity.read(cx).dragging {
                                entity.update(cx, |field, cx| {
                                    field.view.drag_scroll(e.position);
                                    field.pointer(e.position, true, w, cx);
                                });
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}
