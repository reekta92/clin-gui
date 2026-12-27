use super::*;
use crate::browser::{
    workflow::Confirm,
    workspace::{Axis, DropTarget, FloatDrag, Floating, Node, ResizeEdge, Widget, Zone},
};

#[derive(Clone, Copy)]
struct WidgetDrag {
    widget: Widget,
    label: &'static str,
}

#[derive(Clone, Copy)]
struct SplitResize(u64);

#[derive(Clone, Copy)]
struct FloatMove(Widget);

#[derive(Clone, Copy)]
struct FloatResize {
    widget: Widget,
    edge: ResizeEdge,
}

struct DragGhost {
    label: &'static str,
    bg: Hsla,
    border: Hsla,
    ink: Hsla,
    accent: Hsla,
    font: &'static str,
}

impl Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(self.bg)
            .border_1()
            .border_color(self.border)
            .shadow_lg()
            .flex()
            .items_center()
            .gap_2()
            .font_family(self.font)
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(self.ink)
            .child(div().size(px(6.)).rounded_full().bg(self.accent))
            .child(self.label)
    }
}

fn grip_dots(color: Hsla) -> Div {
    let dot = move || div().size(px(2.)).rounded_full().bg(color);
    let col = move || {
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(dot())
            .child(dot())
            .child(dot())
    };
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .child(col())
        .child(col())
}

fn float_glyph(floating: bool, color: Hsla, accent: Hsla) -> Div {
    if floating {
        // Dock-in glyph: split window grid.
        div()
            .size(px(10.))
            .border_1()
            .border_color(accent)
            .rounded(px(1.5))
            .flex()
            .child(div().w(px(4.)).h_full().border_r_1().border_color(accent))
    } else {
        // Pop-out glyph: detached elevated popup over frame.
        div()
            .relative()
            .size(px(10.))
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .size(px(7.))
                    .border_1()
                    .border_color(color.opacity(0.65))
                    .rounded(px(1.)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .size(px(7.))
                    .border_1()
                    .border_t_2()
                    .border_color(color)
                    .rounded(px(1.)),
            )
    }
}

fn maximize_glyph(maximized: bool, color: Hsla, accent: Hsla) -> Div {
    if maximized {
        div()
            .relative()
            .size(px(10.))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .size(px(7.))
                    .border_1()
                    .border_color(accent)
                    .rounded(px(1.)),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .size(px(7.))
                    .border_1()
                    .border_color(accent)
                    .rounded(px(1.)),
            )
    } else {
        div()
            .size(px(10.))
            .border_1()
            .border_t_2()
            .border_color(color)
            .rounded(px(1.5))
    }
}

fn drop_overlay(zone: Zone, swap: bool, t: Theme) -> Div {
    let region = match zone {
        Zone::Left => div().top_1().bottom_1().left_1().w(relative(0.5)),
        Zone::Right => div().top_1().bottom_1().right_1().w(relative(0.5)),
        Zone::Top => div().left_1().right_1().top_1().h(relative(0.5)),
        Zone::Bottom => div().left_1().right_1().bottom_1().h(relative(0.5)),
        Zone::Center => div().inset_1(),
    };
    region
        .absolute()
        .rounded_md()
        .bg(t.accent.opacity(0.16))
        .border_2()
        .border_color(t.accent)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .px_2()
                .py_1()
                .rounded_sm()
                .bg(t.accent)
                .text_color(t.paper)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .child(zone.label(swap)),
        )
}

impl Browser {
    pub(super) fn widget_available(&self, widget: Widget) -> bool {
        let Some(v) = &self.session.vault else {
            return false;
        };
        match widget {
            Widget::Folders | Widget::Notes | Widget::Note | Widget::Settings => true,
            Widget::Visual(k) => k.enabled(v),
            Widget::Calendar => v.config.features.calendar.is_enabled(),
            Widget::Templates => v.config.features.templates.is_enabled(),
            Widget::Recovery => self.session.edit.is_none() || self.session.disk.is_some(),
        }
    }

    pub(super) fn widget_open(&self, widget: Widget, w: &Window) -> bool {
        let s = &self.session;
        if s.vault.is_none() {
            return false;
        }
        match widget {
            Widget::Visual(k) => s.flow.visual.as_ref().is_some_and(|x| x.loc.kind == k),
            Widget::Calendar => s.flow.calendar.is_some(),
            Widget::Templates => s.flow.templates.is_some(),
            Widget::Settings => s.flow.settings.is_some(),
            Widget::Recovery => s.review.is_some() || s.disk.is_some(),
            Widget::Folders | Widget::Notes | Widget::Note => {
                if !s.workspace.customized {
                    if compact(w) {
                        if s.flow.active() || s.review.is_some() || s.disk.is_some() {
                            return false;
                        }
                        return match widget {
                            Widget::Folders => s.folders,
                            Widget::Note => s.reading && !s.folders,
                            Widget::Notes => !s.reading && !s.folders,
                            _ => false,
                        };
                    }
                    if !wide(w) && widget == Widget::Folders {
                        return s.folders;
                    }
                }
                s.workspace.contains(widget)
            }
        }
    }

    pub(super) fn visible_browse_flags(&self, w: &Window) -> (bool, bool, bool) {
        let s = &self.session;
        if s.vault.is_none() || (compact(w) && s.flow.active()) {
            return (false, false, false);
        }
        if let Some(max) = s.workspace.maximized {
            return (
                max == Widget::Folders,
                max == Widget::Notes,
                max == Widget::Note,
            );
        }
        if !s.workspace.customized && compact(w) {
            if s.review.is_some() || s.disk.is_some() {
                return (false, false, false);
            }
            return (s.folders, !s.folders && !s.reading, !s.folders && s.reading);
        }
        let show_tree = s.workspace.contains(Widget::Folders)
            && (s.workspace.customized || wide(w) || s.folders);
        let show_notes = s.workspace.contains(Widget::Notes);
        let show_reader = s.workspace.contains(Widget::Note);
        (show_tree, show_notes, show_reader)
    }

    fn widget_focused(&self, widget: Widget, w: &Window, cx: &App) -> bool {
        let s = &self.session;
        match widget {
            Widget::Folders => self.focus.tree.is_focused(w),
            Widget::Notes => {
                self.focus.notes.is_focused(w)
                    || self.input.focus_handle(cx).is_focused(w)
                    || s.search
                        .as_ref()
                        .is_some_and(|search| search.input.focus_handle(cx).is_focused(w))
            }
            Widget::Note => {
                self.focus.reader.is_focused(w)
                    || s.edit.as_ref().is_some_and(|e| {
                        e.title.focus_handle(cx).is_focused(w)
                            || e.body.focus_handle(cx).is_focused(w)
                    })
                    || s.find
                        .as_ref()
                        .is_some_and(|f| f.input.focus_handle(cx).is_focused(w))
            }
            Widget::Visual(_) | Widget::Calendar | Widget::Templates | Widget::Settings => {
                self.focus.workflow.is_focused(w)
                    || s.flow.controls.borrow().values().any(|h| h.is_focused(w))
                    || s.flow
                        .visual
                        .as_ref()
                        .is_some_and(|v| v.input().focus_handle(cx).is_focused(w))
                    || s.flow
                        .templates
                        .as_ref()
                        .is_some_and(|t| t.title.focus_handle(cx).is_focused(w))
                    || s.flow
                        .calendar
                        .as_ref()
                        .and_then(|c| c.form.as_ref())
                        .is_some_and(|f| f.fields.iter().any(|i| i.focus_handle(cx).is_focused(w)))
            }
            Widget::Recovery => self.focus.recovery.is_focused(w),
        }
    }

    pub(super) fn focus_widget(&mut self, widget: Widget, w: &mut Window, cx: &mut Context<Self>) {
        match widget {
            Widget::Folders => self.focus.tree.focus(w, cx),
            Widget::Notes => self.focus.notes.focus(w, cx),
            Widget::Note => {
                if let Some(e) = &self.session.edit {
                    e.body.focus_handle(cx).focus(w, cx);
                } else {
                    self.focus.reader.focus(w, cx);
                }
            }
            Widget::Visual(_) | Widget::Calendar | Widget::Templates | Widget::Settings => {
                self.focus.workflow.focus(w, cx)
            }
            Widget::Recovery => self.focus.recovery.focus(w, cx),
        }
    }

    fn fallback_focus(&self, w: &Window) -> FocusHandle {
        let (tree, notes, reader) = self.visible_browse_flags(w);
        if notes {
            self.focus.notes.clone()
        } else if reader {
            self.focus.reader.clone()
        } else if tree {
            self.focus.tree.clone()
        } else if self.session.flow.active() {
            self.focus.workflow.clone()
        } else if self.session.review.is_some() || self.session.disk.is_some() {
            self.focus.recovery.clone()
        } else {
            self.focus.open.clone()
        }
    }

    pub(super) fn open_widget(&mut self, widget: Widget, w: &mut Window, cx: &mut Context<Self>) {
        if self.session.vault.is_none()
            || self.session.resolving
            || self.session.flow.writing
            || self.session.flow.confirm.is_some()
            || !self.widget_available(widget)
        {
            return;
        }
        match widget {
            Widget::Folders | Widget::Notes | Widget::Note => {
                self.session.workspace.open(widget, true);
                if widget == Widget::Folders {
                    self.session.folders = true;
                } else if widget == Widget::Note {
                    self.session.reading = true;
                }
                self.focus_widget(widget, w, cx);
                cx.notify();
            }
            Widget::Visual(_) | Widget::Calendar | Widget::Templates | Widget::Settings => {
                let already = match widget {
                    Widget::Visual(k) => self
                        .session
                        .flow
                        .visual
                        .as_ref()
                        .is_some_and(|x| x.loc.kind == k),
                    Widget::Calendar => self.session.flow.calendar.is_some(),
                    Widget::Templates => self.session.flow.templates.is_some(),
                    Widget::Settings => self.session.flow.settings.is_some(),
                    _ => false,
                };
                if already {
                    if self
                        .session
                        .workspace
                        .maximized
                        .is_some_and(|m| m != widget)
                    {
                        self.session.workspace.maximized = None;
                    }
                    self.session.workspace.raise(widget);
                    self.focus.workflow.focus(w, cx);
                    cx.notify();
                    return;
                }
                let Some(action) = self.widget_action(widget) else {
                    return;
                };
                if self.session.flow.visual.is_some() {
                    self.visual_depart(visual::Destination::Workflow(action), cx);
                } else if self.session.flow.active() {
                    if self.session.unsaved(cx) {
                        self.confirm(Confirm::Leave, cx);
                        return;
                    }
                    self.enter_workflow(action, None, cx);
                } else {
                    self.command(&action, w, cx);
                }
            }
            Widget::Recovery => {
                if self.session.review.is_some() || self.session.disk.is_some() {
                    self.session.workspace.sync_recovery(true);
                    self.session.workspace.raise(Widget::Recovery);
                    self.focus.recovery.focus(w, cx);
                    cx.notify();
                } else {
                    self.command(&Command::Review, w, cx);
                }
            }
        }
    }

    fn widget_action(&self, widget: Widget) -> Option<Command> {
        Some(match widget {
            Widget::Visual(k) => Command::Visual(k),
            Widget::Calendar if self.session.calendar_return.is_some() => Command::ReturnCalendar,
            Widget::Calendar => Command::Calendar,
            Widget::Templates => Command::Templates,
            Widget::Settings => Command::Settings,
            _ => return None,
        })
    }
    fn workspace_viewport(w: &Window) -> Size<Pixels> {
        let vp = w.viewport_size();
        size(vp.width, (vp.height - px(44.)).max(px(240.)))
    }

    pub(super) fn toggle_float(&mut self, widget: Widget, w: &mut Window, cx: &mut Context<Self>) {
        if self.session.resolving || self.session.flow.writing {
            return;
        }
        if self.session.workspace.is_floating(widget) {
            self.session.workspace.unfloat(widget);
        } else {
            self.session
                .workspace
                .float(widget, Self::workspace_viewport(w));
        }
        self.focus_widget(widget, w, cx);
        cx.notify();
    }

    pub(super) fn toggle_widget(&mut self, widget: Widget, w: &mut Window, cx: &mut Context<Self>) {
        if self.session.workspace.contains(widget) && self.widget_open(widget, w) {
            self.close_widget(widget, w, cx);
        } else {
            self.open_widget(widget, w, cx);
        }
    }

    pub(super) fn close_widget(&mut self, widget: Widget, w: &mut Window, cx: &mut Context<Self>) {
        if self.session.resolving || self.session.flow.writing {
            return;
        }
        match widget {
            Widget::Folders => {
                self.session.folders = false;
                self.session.workspace.close(Widget::Folders, true);
            }
            Widget::Notes => {
                self.session.cancel_jump();
                self.session.search = None;
                self.session.workspace.close(Widget::Notes, true);
            }
            Widget::Note => {
                if self.session.edit.is_some() {
                    self.depart(edit::Departure::CloseWidget, cx);
                    return;
                }
                self.session.menu = None;
                self.session.reading = false;
                self.session.workspace.close(Widget::Note, true);
            }
            Widget::Visual(_) | Widget::Calendar | Widget::Templates | Widget::Settings => {
                self.back(true, cx);
                return;
            }
            Widget::Recovery => {
                self.session.review = None;
                self.session.disk = None;
                self.session.workspace.sync_recovery(false);
            }
        }
        let next = self.fallback_focus(w);
        next.focus(w, cx);
        cx.notify();
    }

    pub(super) fn drop_widget(
        &mut self,
        widget: Widget,
        drop: DropTarget,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.session.vault.is_none()
            || self.session.resolving
            || self.session.flow.writing
            || self.session.flow.confirm.is_some()
            || !self.widget_available(widget)
        {
            return;
        }
        if self.session.workspace.contains(widget) {
            if self.session.workspace.dock(widget, drop.target, drop.zone) {
                self.focus_widget(widget, w, cx);
                cx.notify();
            }
            return;
        }
        match widget {
            Widget::Folders | Widget::Notes | Widget::Note => {
                if self.session.workspace.dock(widget, drop.target, drop.zone) {
                    if widget == Widget::Folders {
                        self.session.folders = true;
                    } else if widget == Widget::Note {
                        self.session.reading = true;
                    }
                    self.focus_widget(widget, w, cx);
                    cx.notify();
                }
            }
            Widget::Visual(_) | Widget::Calendar | Widget::Templates | Widget::Settings => {
                if self.session.edit.is_some()
                    || (self.session.flow.active() && self.session.unsaved(cx))
                {
                    self.open_widget(widget, w, cx);
                    return;
                }
                let replace_target = drop
                    .target
                    .is_some_and(|dest| Widget::WORKFLOWS.contains(&dest));
                if self.session.flow.active() && !replace_target {
                    self.leave(true, cx);
                }
                let Some(action) = self.widget_action(widget) else {
                    return;
                };
                self.enter_workflow(action, None, cx);
                if self.session.workspace.contains(widget) && !replace_target {
                    self.session.workspace.dock(widget, drop.target, drop.zone);
                }
                self.focus.workflow.focus(w, cx);
                cx.notify();
            }
            Widget::Recovery => {
                if self.session.review.is_some() || self.session.disk.is_some() {
                    self.session.workspace.dock(widget, drop.target, drop.zone);
                    self.focus.recovery.focus(w, cx);
                    cx.notify();
                } else {
                    self.command(&Command::Review, w, cx);
                }
            }
        }
    }

    pub(super) fn dock_chip(
        &self,
        widget: Widget,
        t: Theme,
        w: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let open = self.widget_open(widget, w);
        let active = open && self.widget_focused(widget, w, cx);
        let label = match widget {
            Widget::Calendar if self.session.calendar_return.is_some() && !open => {
                "Back to Calendar"
            }
            _ => widget.title(),
        };
        let drag = WidgetDrag {
            widget,
            label: widget.title(),
        };
        div().child(
            div()
                .id(SharedString::from(format!("dock-{}", widget.id())))
                .debug_selector(move || format!("dock-{}", widget.id()))
                .role(Role::Button)
                .aria_label(format!("{} section", label))
                .aria_selected(open)
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1p5()
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(if active {
                    t.accent
                } else if open {
                    t.edge
                } else {
                    transparent_black()
                })
                .bg(if active {
                    t.selected
                } else if open {
                    t.paper
                } else {
                    transparent_black()
                })
                .text_color(if open { t.ink } else { t.muted })
                .font_weight(if open {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .hover(move |d| d.bg(t.selected).text_color(t.ink))
                .on_click(cx.listener(move |b, _, w, cx| b.open_widget(widget, w, cx)))
                .on_drag(drag, move |drag, _, _, cx| {
                    cx.new(|_| DragGhost {
                        label: drag.label,
                        bg: t.paper,
                        border: t.accent,
                        ink: t.ink,
                        accent: t.accent,
                        font: t.fonts.ui,
                    })
                })
                .child(
                    div()
                        .size(px(6.))
                        .rounded_full()
                        .border_1()
                        .border_color(if open { t.accent } else { t.muted.opacity(0.6) })
                        .when(open, |d| d.bg(t.accent)),
                )
                .child(label),
        )
    }

    fn widget_meta(&self, widget: Widget) -> (&'static str, String, bool) {
        let s = &self.session;
        match widget {
            Widget::Folders => {
                let sub = if s.tree.scope.is_empty() {
                    format!("{} folders", s.catalog.folders.len())
                } else {
                    s.tree.scope.clone()
                };
                ("Folders", sub, false)
            }
            Widget::Notes => {
                if let Some(search) = &s.search {
                    ("Search", format!("{} hits", search.hits.len()), false)
                } else {
                    (
                        "Notes",
                        format!("{} / {}", s.visible.len(), s.catalog.notes.len()),
                        false,
                    )
                }
            }
            Widget::Note => {
                if let Some(e) = &s.edit {
                    let warn = e.problem.is_some() || e.dirty;
                    ("Editor", e.status().to_owned(), warn)
                } else {
                    let sub = s
                        .selected
                        .as_deref()
                        .and_then(|id| id.rsplit('/').next())
                        .unwrap_or("Read-only")
                        .to_owned();
                    ("Note", sub, false)
                }
            }
            Widget::Visual(k) => {
                let v = self.visual();
                (
                    k.title(),
                    format!(
                        "{}  {}",
                        v.loc.path,
                        if s.flow.writing {
                            "Saving…"
                        } else {
                            v.status()
                        }
                    ),
                    v.dirty() || v.conflict,
                )
            }
            Widget::Calendar => {
                let sub = s
                    .flow
                    .calendar
                    .as_ref()
                    .map(|c| {
                        if c.location.agenda {
                            "Agenda".to_owned()
                        } else {
                            c.location.date.strftime("%b %Y").to_string()
                        }
                    })
                    .unwrap_or_default();
                ("Calendar", sub, false)
            }
            Widget::Templates => {
                let sub = s
                    .flow
                    .templates
                    .as_ref()
                    .map(|t| {
                        if t.folder.is_empty() {
                            "Vault root".to_owned()
                        } else {
                            t.folder.clone()
                        }
                    })
                    .unwrap_or_default();
                ("Templates", sub, false)
            }
            Widget::Settings => ("Settings", "Shared profile".into(), s.settings_changed()),
            Widget::Recovery => {
                let title = if s.review.is_some() {
                    "Recovery"
                } else {
                    "Disk Source"
                };
                (title, "Guarded review".into(), true)
            }
        }
    }

    fn widget_content(
        &self,
        widget: Widget,
        t: Theme,
        w: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        match widget {
            Widget::Folders => self.folders(t, cx).into_any_element(),
            Widget::Notes => self.notes(t, w, cx).into_any_element(),
            Widget::Note => {
                if self.session.edit.is_some() {
                    self.editor_view(t, w, cx).into_any_element()
                } else {
                    self.reader(t, w, cx).into_any_element()
                }
            }
            Widget::Visual(_) | Widget::Calendar | Widget::Templates | Widget::Settings => {
                self.workflow_view(t, w, cx).into_any_element()
            }
            Widget::Recovery => self.recovery_view(t, cx).into_any_element(),
        }
    }

    fn widget_window(
        &self,
        widget: Widget,
        floating: bool,
        t: Theme,
        w: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (title, subtitle, warn) = self.widget_meta(widget);
        let focused = self.widget_focused(widget, w, cx);
        let maximized = self.session.workspace.maximized == Some(widget);
        let show_max = !floating && (self.session.workspace.count() > 1 || maximized);
        let drag = WidgetDrag {
            widget,
            label: title,
        };
        let drop = (!floating && cx.has_active_drag())
            .then_some(self.session.workspace.drop)
            .flatten()
            .filter(|d| d.target == Some(widget));
        let dot_color = if warn {
            t.warning
        } else if focused {
            t.accent
        } else {
            t.muted.opacity(0.45)
        };
        let view = cx.entity();
        let titlebar = div()
            .id(SharedString::from(format!("titlebar-{}", widget.id())))
            .debug_selector(move || format!("titlebar-{}", widget.id()))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap_2()
            .cursor(CursorStyle::OpenHand)
            .on_click(cx.listener(move |b, event: &ClickEvent, w, cx| {
                if floating {
                    b.session.workspace.raise(widget);
                }
                if event.click_count() == 2 {
                    if floating {
                        b.toggle_float(widget, w, cx);
                        return;
                    }
                    b.session.workspace.toggle_maximize(widget);
                }
                b.focus_widget(widget, w, cx);
                cx.notify();
            }))
            .child(grip_dots(t.muted.opacity(0.65)))
            .child(div().size(px(6.)).flex_none().rounded_full().bg(dot_color))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.ink)
                    .child(title),
            )
            .when(!subtitle.is_empty(), |d| {
                d.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(if warn { t.warning } else { t.muted })
                        .child(subtitle),
                )
            });
        let titlebar = if floating {
            titlebar.on_drag(FloatMove(widget), move |_, _, window, cx| {
                let pos = window.mouse_position();
                view.update(cx, |b, cx| {
                    b.session.workspace.raise(widget);
                    if let Some(start_rect) = b.session.workspace.floating_rect(widget) {
                        b.session.workspace.float_drag = Some(FloatDrag::Move {
                            widget,
                            start_x: f32::from(pos.x),
                            start_y: f32::from(pos.y),
                            start_rect,
                        });
                    }
                    cx.notify();
                });
                cx.new(|_| EmptyView)
            })
        } else {
            titlebar.on_drag(drag, move |drag, _, _, cx| {
                cx.new(|_| DragGhost {
                    label: drag.label,
                    bg: t.paper,
                    border: t.accent,
                    ink: t.ink,
                    accent: t.accent,
                    font: t.fonts.ui,
                })
            })
        };

        div()
            .id(widget.id())
            .debug_selector(move || widget.id().to_owned())
            .relative()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .rounded_md()
            .bg(t.paper)
            .border_1()
            .border_color(if focused { t.accent } else { t.edge })
            .when(floating, |d| d.shadow_xl())
            .overflow_hidden()
            .when(!floating, |d| {
                d.on_drag_move::<WidgetDrag>(cx.listener(
                    move |b, event: &DragMoveEvent<WidgetDrag>, _, cx| {
                        if b.session.workspace.drop.is_some_and(|d| d.target.is_none())
                            && b.session.workspace.root.is_some()
                        {
                            return;
                        }
                        if event.bounds.contains(&event.event.position) {
                            let dragged = event.drag(cx).widget;
                            let next = (dragged != widget).then(|| {
                                let open = b.session.workspace.is_tiled(dragged);
                                let mut zone = Zone::from_point(event.bounds, event.event.position);
                                if zone == Zone::Center && !open {
                                    zone = Zone::Right;
                                }
                                DropTarget {
                                    target: Some(widget),
                                    zone,
                                    swap: zone == Zone::Center && open,
                                }
                            });
                            if b.session.workspace.drop != next {
                                b.session.workspace.drop = next;
                                cx.notify();
                            }
                        }
                    },
                ))
            })
            .child(
                div()
                    .h(px(30.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .bg(if focused { t.selected } else { t.titlebar })
                    .border_b_1()
                    .border_color(t.edge)
                    .child(titlebar)
                    .child(
                        div()
                            .id(SharedString::from(format!("float-{}", widget.id())))
                            .debug_selector(move || format!("float-{}", widget.id()))
                            .role(Role::Button)
                            .aria_label(if floating {
                                format!("Dock {title}")
                            } else {
                                format!("Float {title}")
                            })
                            .cursor_pointer()
                            .flex_none()
                            .size(px(22.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(move |d| d.bg(t.paper))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |b, _, w, cx| {
                                b.toggle_float(widget, w, cx);
                            }))
                            .child(float_glyph(floating, t.muted, t.accent)),
                    )
                    .when(show_max, |d| {
                        d.child(
                            div()
                                .id(SharedString::from(format!("maximize-{}", widget.id())))
                                .role(Role::Button)
                                .aria_label(if maximized {
                                    format!("Restore {title}")
                                } else {
                                    format!("Maximize {title}")
                                })
                                .cursor_pointer()
                                .flex_none()
                                .size(px(22.))
                                .rounded_sm()
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(move |d| d.bg(t.paper))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |b, _, w, cx| {
                                    b.session.workspace.toggle_maximize(widget);
                                    b.focus_widget(widget, w, cx);
                                    cx.notify();
                                }))
                                .child(maximize_glyph(maximized, t.muted, t.accent)),
                        )
                    })
                    .child(
                        div()
                            .id(SharedString::from(format!("close-{}", widget.id())))
                            .debug_selector(move || format!("close-{}", widget.id()))
                            .role(Role::Button)
                            .aria_label(format!("Close {title}"))
                            .cursor_pointer()
                            .flex_none()
                            .size(px(22.))
                            .rounded_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.muted)
                            .hover(move |d| d.bg(t.warning.opacity(0.16)).text_color(t.warning))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |b, _, w, cx| {
                                b.close_widget(widget, w, cx);
                            }))
                            .child("×"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(self.widget_content(widget, t, w, cx)),
            )
            .when_some(drop, |d, target| {
                d.child(drop_overlay(target.zone, target.swap, t))
            })
            .into_any_element()
    }

    fn floating_window(
        &self,
        item: Floating,
        t: Theme,
        w: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let widget = item.widget;
        let rect = item.rect.clamped(Self::workspace_viewport(w));
        let resize_handle = |edge: ResizeEdge, tag: &'static str| {
            let view = cx.entity();
            div()
                .id(SharedString::from(format!("{tag}-{}", widget.id())))
                .absolute()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_drag(FloatResize { widget, edge }, move |_, _, window, cx| {
                    let pos = window.mouse_position();
                    view.update(cx, |b, cx| {
                        b.session.workspace.raise(widget);
                        if let Some(start_rect) = b.session.workspace.floating_rect(widget) {
                            b.session.workspace.float_drag = Some(FloatDrag::Resize {
                                widget,
                                edge,
                                start_x: f32::from(pos.x),
                                start_y: f32::from(pos.y),
                                start_rect,
                            });
                        }
                        cx.notify();
                    });
                    cx.new(|_| EmptyView)
                })
        };
        div()
            .id(SharedString::from(format!("popup-{}", widget.id())))
            .debug_selector(move || format!("popup-{}", widget.id()))
            .absolute()
            .left(px(rect.x))
            .top(px(rect.y))
            .w(px(rect.w))
            .h(px(rect.h))
            .flex()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |b, _, _, cx| {
                    if b.session.workspace.raise(widget) {
                        cx.notify();
                    }
                }),
            )
            .child(self.widget_window(widget, true, t, w, cx))
            .child(
                resize_handle(ResizeEdge::Left, "resize-l")
                    .left_0()
                    .top(px(30.))
                    .bottom(px(12.))
                    .w(px(5.))
                    .cursor_col_resize(),
            )
            .child(
                resize_handle(ResizeEdge::Right, "resize-r")
                    .right_0()
                    .top(px(30.))
                    .bottom(px(12.))
                    .w(px(5.))
                    .cursor_col_resize(),
            )
            .child(
                resize_handle(ResizeEdge::Bottom, "resize-b")
                    .left(px(12.))
                    .right(px(12.))
                    .bottom_0()
                    .h(px(5.))
                    .cursor_row_resize(),
            )
            .child(
                resize_handle(ResizeEdge::BottomLeft, "resize-bl")
                    .left_0()
                    .bottom_0()
                    .size(px(12.))
                    .cursor(CursorStyle::ResizeUpRightDownLeft),
            )
            .child(
                resize_handle(ResizeEdge::BottomRight, "resize-br")
                    .debug_selector(move || format!("resize-{}", widget.id()))
                    .right_0()
                    .bottom_0()
                    .size(px(12.))
                    .cursor(CursorStyle::ResizeUpLeftDownRight)
                    .flex()
                    .items_end()
                    .justify_end()
                    .p(px(2.))
                    .child(
                        div()
                            .size(px(6.))
                            .border_r_2()
                            .border_b_2()
                            .border_color(t.muted.opacity(0.6))
                            .rounded_br(px(2.)),
                    ),
            )
            .into_any_element()
    }

    fn render_node(
        &self,
        node: &Node,
        hide_folders: bool,
        t: Theme,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        match node {
            Node::Leaf(widget) => {
                if hide_folders && *widget == Widget::Folders {
                    return None;
                }
                Some(self.widget_window(*widget, false, t, w, cx))
            }
            Node::Split {
                id,
                axis,
                ratio,
                first,
                second,
            } => {
                let first_el = self.render_node(first, hide_folders, t, w, cx);
                let second_el = self.render_node(second, hide_folders, t, w, cx);
                match (first_el, second_el) {
                    (Some(a), Some(b)) => {
                        let id = *id;
                        let axis = *axis;
                        let ratio = *ratio;
                        let horizontal = axis == Axis::Horizontal;
                        let splitter = div()
                            .id(("splitter", id))
                            .debug_selector(move || format!("splitter-{id}"))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(horizontal, |d| d.w(px(6.)).h_full().cursor_col_resize())
                            .when(!horizontal, |d| d.h(px(6.)).w_full().cursor_row_resize())
                            .hover(move |d| d.bg(t.accent.opacity(0.14)))
                            .on_drag(SplitResize(id), |_, _, _, cx| cx.new(|_| EmptyView))
                            .on_click(cx.listener(move |b, event: &ClickEvent, _, cx| {
                                if event.click_count() == 2 && b.session.workspace.resize(id, 0.5) {
                                    cx.notify();
                                }
                            }))
                            .child(
                                div()
                                    .rounded_full()
                                    .bg(t.edge)
                                    .when(horizontal, |d| d.w(px(2.)).h(px(28.)))
                                    .when(!horizontal, |d| d.h(px(2.)).w(px(28.))),
                            );
                        Some(
                            div()
                                .id(("split", id))
                                .flex_1()
                                .size_full()
                                .min_w_0()
                                .min_h_0()
                                .flex()
                                .when(horizontal, |d| d.flex_row())
                                .when(!horizontal, |d| d.flex_col())
                                .on_drag_move::<SplitResize>(cx.listener(
                                    move |b, event: &DragMoveEvent<SplitResize>, _, cx| {
                                        if event.drag(cx).0 != id {
                                            return;
                                        }
                                        let next = match axis {
                                            Axis::Horizontal => {
                                                let width = f32::from(event.bounds.size.width);
                                                if width <= 1. {
                                                    return;
                                                }
                                                f32::from(
                                                    event.event.position.x - event.bounds.origin.x,
                                                ) / width
                                            }
                                            Axis::Vertical => {
                                                let height = f32::from(event.bounds.size.height);
                                                if height <= 1. {
                                                    return;
                                                }
                                                f32::from(
                                                    event.event.position.y - event.bounds.origin.y,
                                                ) / height
                                            }
                                        };
                                        if b.session.workspace.resize(id, next) {
                                            cx.notify();
                                        }
                                    },
                                ))
                                .child(
                                    div()
                                        .flex()
                                        .flex_grow(ratio)
                                        .flex_shrink_1()
                                        .flex_basis(px(0.))
                                        .min_w_0()
                                        .min_h_0()
                                        .overflow_hidden()
                                        .child(a),
                                )
                                .child(splitter)
                                .child(
                                    div()
                                        .flex()
                                        .flex_grow(1.0 - ratio)
                                        .flex_shrink_1()
                                        .flex_basis(px(0.))
                                        .min_w_0()
                                        .min_h_0()
                                        .overflow_hidden()
                                        .child(b),
                                )
                                .into_any_element(),
                        )
                    }
                    (Some(only), None) | (None, Some(only)) => Some(only),
                    (None, None) => None,
                }
            }
        }
    }

    fn empty_workspace(&self, t: Theme, cx: &Context<Self>) -> Div {
        let launchers = [
            Widget::Folders,
            Widget::Notes,
            Widget::Note,
            Widget::Calendar,
            Widget::Templates,
            Widget::Settings,
            Widget::Visual(visual::Kind::Bases),
            Widget::Visual(visual::Kind::Graph),
            Widget::Visual(visual::Kind::Canvas),
            Widget::Visual(visual::Kind::Draw),
        ];
        div()
            .flex_1()
            .size_full()
            .rounded_md()
            .border_1()
            .border_color(t.edge)
            .bg(t.paper)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.ink)
                    .child("Workspace empty"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(t.muted)
                    .child("Open or drag any section from the bar above to fill this space."),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .children(
                        launchers
                            .into_iter()
                            .filter(|&w| self.widget_available(w))
                            .map(|widget| {
                                div()
                                    .id(SharedString::from(format!("launch-{}", widget.id())))
                                    .role(Role::Button)
                                    .aria_label(format!("Open {}", widget.title()))
                                    .cursor_pointer()
                                    .px_3()
                                    .py_1p5()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(t.edge)
                                    .bg(t.rail)
                                    .text_color(t.accent)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .hover(move |d| d.bg(t.selected))
                                    .on_click(cx.listener(move |b, _, w, cx| {
                                        b.open_widget(widget, w, cx);
                                    }))
                                    .child(widget.title())
                            }),
                    )
                    .child(self.button("Reset layout", Command::ResetLayout, t, cx)),
            )
    }

    pub(super) fn workspace_view(
        &self,
        t: Theme,
        w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let s = &self.session;
        let root_drop = cx
            .has_active_drag()
            .then_some(s.workspace.drop)
            .flatten()
            .filter(|d| d.target.is_none());

        let content: AnyElement = if let Some(max) = s.workspace.maximized {
            self.widget_window(max, false, t, w, cx)
        } else if !s.workspace.customized && compact(w) {
            let solo = if s.review.is_some() || s.disk.is_some() {
                Widget::Recovery
            } else if s.folders {
                Widget::Folders
            } else if s.reading {
                Widget::Note
            } else {
                Widget::Notes
            };
            self.widget_window(solo, false, t, w, cx)
        } else {
            let hide_folders = !s.workspace.customized && !wide(w) && !s.folders;
            s.workspace
                .root
                .as_ref()
                .and_then(|node| self.render_node(node, hide_folders, t, w, cx))
                .unwrap_or_else(|| {
                    if s.workspace.floating.is_empty() {
                        self.empty_workspace(t, cx).into_any_element()
                    } else {
                        div().flex_1().size_full().into_any_element()
                    }
                })
        };
        let floating = s.workspace.maximized.is_none().then(|| {
            s.workspace
                .floating
                .iter()
                .copied()
                .map(|item| self.floating_window(item, t, w, cx))
                .collect::<Vec<_>>()
        });

        div()
            .id("workspace")
            .debug_selector(|| "workspace".into())
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .p_1p5()
            .bg(t.canvas)
            .on_drag_move::<FloatMove>(cx.listener(|b, event: &DragMoveEvent<FloatMove>, _, cx| {
                let widget = event.drag(cx).0;
                if let Some(FloatDrag::Move {
                    widget: drag_w,
                    start_x,
                    start_y,
                    start_rect,
                }) = b.session.workspace.float_drag
                    && drag_w == widget
                {
                    let dx = f32::from(event.event.position.x) - start_x;
                    let dy = f32::from(event.event.position.y) - start_y;
                    if b.session.workspace.move_floating(
                        widget,
                        start_rect.x + dx,
                        start_rect.y + dy,
                        event.bounds.size,
                    ) {
                        cx.notify();
                    }
                }
            }))
            .on_drag_move::<FloatResize>(cx.listener(
                |b, event: &DragMoveEvent<FloatResize>, _, cx| {
                    let drag = *event.drag(cx);
                    if let Some(FloatDrag::Resize {
                        widget: drag_w,
                        edge,
                        start_x,
                        start_y,
                        start_rect,
                    }) = b.session.workspace.float_drag
                        && drag_w == drag.widget
                        && edge == drag.edge
                    {
                        let dx = f32::from(event.event.position.x) - start_x;
                        let dy = f32::from(event.event.position.y) - start_y;
                        if b.session.workspace.resize_floating(
                            drag.widget,
                            edge,
                            start_rect,
                            dx,
                            dy,
                            event.bounds.size,
                        ) {
                            cx.notify();
                        }
                    }
                },
            ))
            .on_drag_move::<WidgetDrag>(cx.listener(
                |b, event: &DragMoveEvent<WidgetDrag>, _, cx| {
                    let ws = &mut b.session.workspace;
                    if !event.bounds.contains(&event.event.position) {
                        if ws.drop.take().is_some() {
                            cx.notify();
                        }
                        return;
                    }
                    if ws.root.is_none() {
                        let next = Some(DropTarget {
                            target: None,
                            zone: Zone::Center,
                            swap: false,
                        });
                        if ws.drop != next {
                            ws.drop = next;
                            cx.notify();
                        }
                        return;
                    }
                    if ws.maximized.is_none()
                        && ws.tiled_count() >= 2
                        && let Some(edge) =
                            Zone::edge_strip(event.bounds, event.event.position, px(12.))
                    {
                        let next = Some(DropTarget {
                            target: None,
                            zone: edge,
                            swap: false,
                        });
                        if ws.drop != next {
                            ws.drop = next;
                            cx.notify();
                        }
                        return;
                    }
                    if ws.drop.is_some_and(|d| d.target.is_none()) {
                        ws.drop = None;
                        cx.notify();
                    }
                },
            ))
            .on_drop::<WidgetDrag>(cx.listener(|b, drag: &WidgetDrag, w, cx| {
                let target = b.session.workspace.drop.take().or_else(|| {
                    b.session.workspace.root.is_none().then_some(DropTarget {
                        target: None,
                        zone: Zone::Center,
                        swap: false,
                    })
                });
                if let Some(drop) = target {
                    b.drop_widget(drag.widget, drop, w, cx);
                }
            }))
            .child(content)
            .when_some(floating, |d, popups| d.children(popups))
            .when_some(root_drop, |d, target| {
                d.child(drop_overlay(target.zone, false, t))
            })
    }
}
