use super::*;
use crate::preview::Block;
mod editing;
mod icons;
use super::workspace::Widget;
use icons::Icon;
mod schedule;
mod visual_view;
mod workflows;
mod workspace;

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace=clin, no_json)]
pub(super) enum Command {
    ShowCreated,
    Commands,
    Settings,
    Templates,
    Visual(visual::Kind),
    Create(visual::Kind),
    ReturnVisual,
    Undo,
    Redo,
    Calendar,
    Manage,
    Today,
    Month,
    Agenda,
    NewEvent,
    EditEvent,
    DeleteEvent,
    Schedule,
    ReturnCalendar,
    Notes,
    Open,
    Refresh,
    Retry,
    RetryRead,
    Edit,
    Save,
    Done,
    Search,
    CloseSearch,
    NextMatch,
    PreviousMatch,
    CloseFind,
    Review,
    MoreRecords,
    Apply,
    Clean,
    Discard,
    Cancel,
    CopyLocal,
    Disk,
    Bypass,
    Dismiss,
    Quit,
    Filter,
    Headings,
    Folders,
    ToggleNotes,
    ToggleNote,
    ResetLayout,
    Panels,
    Back,
    Next,
    Prev,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
}

pub fn bind(cx: &mut App) {
    use Command::*;
    cx.bind_keys(
        [
            ("ctrl-shift-p", Commands),
            ("ctrl-o", Open),
            ("ctrl-r", Refresh),
            ("ctrl-q", Quit),
            ("ctrl-f", Filter),
            ("ctrl-e", Edit),
            ("ctrl-s", Save),
            ("ctrl-enter", Done),
            ("ctrl-shift-f", Search),
            ("ctrl-shift-r", Review),
            ("ctrl-shift-c", CopyLocal),
            ("ctrl-shift-d", Discard),
            ("f3", NextMatch),
            ("shift-f3", PreviousMatch),
            ("ctrl-shift-o", Headings),
            ("tab", Next),
            ("shift-tab", Prev),
            ("escape", Escape),
        ]
        .map(|(key, action)| KeyBinding::new(key, action, Some("Browser"))),
    );
    cx.bind_keys(
        [
            ("up", Up),
            ("down", Down),
            ("left", Left),
            ("right", Right),
            ("home", Home),
            ("end", End),
            ("pageup", PageUp),
            ("pagedown", PageDown),
            ("enter", Enter),
        ]
        .map(|(key, action)| KeyBinding::new(key, action, Some("Pane"))),
    );
    cx.bind_keys([
        KeyBinding::new("ctrl-z", Undo, Some("Visual")),
        KeyBinding::new("ctrl-shift-z", Redo, Some("Visual")),
        KeyBinding::new("enter", Enter, Some("TextInput")),
        KeyBinding::new("up", Up, Some("Palette")),
        KeyBinding::new("down", Down, Some("Palette")),
    ]);
}

pub(super) struct Focus {
    pub open: FocusHandle,
    pub(super) tree: FocusHandle,
    pub(super) notes: FocusHandle,
    pub(super) reader: FocusHandle,
    pub(super) workflow: FocusHandle,
    pub(super) recovery: FocusHandle,
    panels: FocusHandle,
    panel_menu: FocusHandle,
    cancel_edit: FocusHandle,
    enable_edit: FocusHandle,
}

impl Focus {
    pub fn new(cx: &App) -> Self {
        let handle = || cx.focus_handle().tab_stop(true);
        Self {
            open: handle(),
            tree: handle(),
            notes: handle(),
            reader: handle(),
            workflow: handle(),
            recovery: handle(),
            panels: handle(),
            panel_menu: cx.focus_handle(),
            cancel_edit: handle(),
            enable_edit: handle(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Fonts {
    ui: &'static str,
    mono: &'static str,
    narrow: &'static str,
}

impl Fonts {
    pub fn new(cx: &App) -> Self {
        let names = cx.text_system().all_font_names();
        let choose = |families: &[&'static str], fallback| {
            families
                .iter()
                .copied()
                .find(|f| names.iter().any(|n| n == f))
                .unwrap_or(fallback)
        };
        Self {
            ui: choose(
                &["Adwaita Sans", "IBM Plex Sans", "Noto Sans", "DejaVu Sans"],
                ".SystemUIFont",
            ),
            narrow: choose(
                &[
                    "Nimbus Sans Narrow",
                    "Liberation Sans Narrow",
                    "Adwaita Sans",
                ],
                ".SystemUIFont",
            ),
            mono: choose(
                &[
                    "Adwaita Mono",
                    "Noto Sans Mono",
                    "DejaVu Sans Mono",
                    "Menlo",
                    "Consolas",
                ],
                "monospace",
            ),
        }
    }
}

#[derive(Clone, Copy)]
struct Theme {
    fonts: Fonts,
    size: Size<Pixels>,
    colors: crate::signal::Colors,
}

impl std::ops::Deref for Theme {
    type Target = crate::signal::Colors;
    fn deref(&self) -> &Self::Target {
        &self.colors
    }
}

impl Theme {
    fn new(window: &Window, fonts: Fonts) -> Self {
        Self {
            fonts,
            size: window.viewport_size(),
            colors: crate::signal::Colors::new(window),
        }
    }

    fn label(self, title: &str) -> Div {
        div()
            .font_family(self.fonts.narrow)
            .text_size(px(15.))
            .font_weight(FontWeight::BOLD)
            .truncate()
            .child(title.to_uppercase())
    }

    fn footer(self) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_3()
            .h(px(if self.size.width < px(500.) { 29. } else { 33. }))
            .border_t_1()
            .border_color(self.edge)
            .bg(self.rail)
            .text_xs()
            .text_color(self.muted)
    }

    fn pane(self, handle: &FocusHandle) -> Div {
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .border_1()
            .border_color(self.paper)
            .key_context("Pane")
            .track_focus(handle)
            .focus(move |d| d.border_color(self.accent))
    }
}

fn compact(window: &Window) -> bool {
    window.viewport_size().width < px(760.)
}
fn wide(window: &Window) -> bool {
    window.viewport_size().width >= px(1020.)
}

fn next_row(action: Command, row: Option<usize>, count: usize, page: usize) -> Option<usize> {
    use Command::*;
    let last = count.checked_sub(1)?;
    let ix = row.unwrap_or(0);
    Some(match action {
        Home => 0,
        End => last,
        Up => ix.saturating_sub(1),
        Down => row.map_or(0, |i| i + 1).min(last),
        PageUp => ix.saturating_sub(page),
        PageDown => (ix + page).min(last),
        _ => return None,
    })
}

impl Browser {
    pub(super) fn command(
        &mut self,
        action: &Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use Command::*;
        if self.session.disclosure.is_some() {
            match action {
                Next | Prev => {
                    if self.focus.cancel_edit.is_focused(window) {
                        self.focus.enable_edit.focus(window, cx)
                    } else {
                        self.focus.cancel_edit.focus(window, cx)
                    }
                    return;
                }
                Enter => {
                    cx.propagate();
                    return;
                }
                Edit | Cancel | Escape | Quit => {}
                _ => return,
            }
        }
        if self.session.panels.is_some() && self.panel_command(*action, window, cx) {
            return;
        }
        if matches!(action, Panels | ResetLayout)
            && self.session.vault.is_some()
            && self.session.palette.is_none()
            && self.session.flow.confirm.is_none()
            && !self.session.flow.writing
            && !self.session.resolving
        {
            let s = &mut self.session;
            if *action == Panels {
                s.panels = Some(0);
                s.panel_scroll.set_offset(Default::default());
                self.focus.panel_menu.focus(window, cx);
            } else {
                s.workspace.reset();
                s.folders = false;
                s.reading = s.edit.is_some();
                if s.flow.active() {
                    self.focus.workflow.focus(window, cx);
                } else if s.review.is_some() || s.disk.is_some() {
                    self.focus.recovery.focus(window, cx);
                } else if let Some(e) = &s.edit {
                    e.body.focus_handle(cx).focus(window, cx);
                } else {
                    self.focus.notes.focus(window, cx);
                }
            }
            cx.notify();
            return;
        }
        let input = self.input.focus_handle(cx);
        if input.is_focused(window)
            && self.input.read(cx).marked_range.is_some()
            && *action != Escape
        {
            return;
        }
        if self.workflow_command(*action, window, cx) || self.edit_command(*action, window, cx) {
            return;
        }
        let s = &mut self.session;
        let page = (f32::from(window.viewport_size().height - px(150.)) / 58.).max(1.) as usize;
        match action {
            ShowCreated if s.edit.is_none() => {
                if let Some(id) = s.created.clone() {
                    self.reveal(id, cx)
                }
            }
            Open => self.pick(cx),
            Refresh => self.refresh(cx),
            Retry => self.scan(false, cx),
            RetryRead => self.read(cx),
            Quit => self.depart(edit::Departure::Quit, cx),
            Next | Prev => {
                s.menu = None;
                if *action == Next {
                    window.focus_next(cx)
                } else {
                    window.focus_prev(cx)
                }
            }
            Filter if s.vault.is_some() => {
                if s.search.is_some() {
                    s.cancel_jump();
                    s.search = None;
                }
                s.folders = false;
                s.reading = false;
                s.menu = None;
                s.workspace.open(super::workspace::Widget::Notes, false);
                input.focus(window, cx);
            }
            ToggleNotes if s.vault.is_some() => {
                self.toggle_widget(super::workspace::Widget::Notes, window, cx);
                return;
            }
            ToggleNote if s.vault.is_some() => {
                self.toggle_widget(super::workspace::Widget::Note, window, cx);
                return;
            }
            Folders => {
                if !s.workspace.customized && !wide(window) {
                    s.folders = !s.folders;
                    s.menu = None;
                    s.reading = false;
                    if s.folders {
                        self.focus.tree.focus(window, cx)
                    } else {
                        self.focus.notes.focus(window, cx)
                    }
                } else {
                    self.toggle_widget(super::workspace::Widget::Folders, window, cx);
                    return;
                }
            }
            Headings if s.preview.as_ref().is_some_and(|p| !p.headings.is_empty()) => {
                s.menu = if s.menu.is_some() { None } else { Some(0) };
                s.heading_scroll.scroll_to_item(0, ScrollStrategy::Top);
                s.folders = false;
                s.reading = true;
                s.workspace.open(super::workspace::Widget::Note, false);
                self.focus.reader.focus(window, cx);
            }
            Escape if s.menu.is_some() => s.menu = None,
            Escape if input.is_focused(window) => {
                if !self.input.update(cx, |field, cx| field.escape(window, cx)) {
                    self.focus.notes.focus(window, cx)
                }
            }
            Escape | Back => {
                s.menu = None;
                s.reading = false;
                s.folders = false;
                if s.vault.is_some() {
                    self.focus.notes.focus(window, cx);
                }
            }
            Enter if input.is_focused(window) => self.focus.notes.focus(window, cx),
            _ if self.focus.tree.is_focused(window) && !s.tree.rows.is_empty() => {
                let tree = &mut s.tree;
                if *action == Enter {
                    let index = tree.cursor;
                    self.folder(index, window, cx);
                    return;
                } else if matches!(action, Left | Right) {
                    tree.horizontal(*action == Right, &s.catalog.folders);
                } else if let Some(i) = next_row(*action, Some(tree.cursor), tree.rows.len(), page)
                {
                    tree.cursor = i;
                }
                s.tree_scroll
                    .scroll_to_item(tree.cursor, ScrollStrategy::Nearest);
            }
            _ if self.focus.notes.is_focused(window) => {
                if let Some(search) = &mut s.search {
                    if *action == Enter {
                        let i = search.cursor;
                        self.activate_hit(i, cx);
                        return;
                    }
                    if let Some(i) = next_row(*action, Some(search.cursor), search.hits.len(), page)
                    {
                        search.cursor = i;
                        search.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                    }
                } else if *action == Enter && s.edit.is_some() {
                    if let Some(i) = s.row {
                        self.select(Some(i), cx);
                    }
                } else if *action == Enter && s.selected.is_some() {
                    s.reading = true;
                    s.workspace.open(super::workspace::Widget::Note, false);
                    self.focus.reader.focus(window, cx);
                } else if let Some(i) = next_row(*action, s.row, s.visible.len(), page) {
                    if s.edit.is_some() {
                        s.row = Some(i);
                        s.notes_scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                    } else {
                        self.select(Some(i), cx);
                    }
                }
            }
            _ if self.focus.reader.is_focused(window) => {
                if let Some(i) = s.menu
                    && let Some(p) = &s.preview
                {
                    if *action == Enter {
                        s.anchor = Some(p.headings[i].index);
                        self.body.scroll_to(ListOffset {
                            item_ix: p.headings[i].index,
                            offset_in_item: px(0.),
                        });
                        s.menu = None;
                    } else if let Some(j) = next_row(*action, Some(i), p.headings.len(), page) {
                        s.menu = Some(j);
                        s.heading_scroll.scroll_to_item(j, ScrollStrategy::Nearest);
                    }
                } else {
                    let distance = (window.viewport_size().height - px(200.)).max(px(80.));
                    match action {
                        PageUp => self.body.scroll_by(-distance),
                        PageDown => self.body.scroll_by(distance),
                        Home => self.body.scroll_to(ListOffset::default()),
                        End => self.body.scroll_to_end(),
                        Up => self.body.scroll_by(px(-32.)),
                        Down => self.body.scroll_by(px(32.)),
                        _ => {}
                    }
                }
            }
            // Let GPUI synthesize a click for a focused button inside the reader.
            Enter => {
                cx.propagate();
                return;
            }
            _ => {}
        }
        cx.notify();
    }

    fn folder(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let s = &mut self.session;
        s.cancel_jump();
        s.tree.cursor = i;
        s.tree.scope = s.tree.rows[i].path.clone();
        s.folders = false;
        s.reading = false;
        s.menu = None;
        if wide(window) {
            self.focus.tree.focus(window, cx)
        } else {
            self.focus.notes.focus(window, cx)
        }
        self.filter(cx);
    }

    fn button(
        &self,
        label: &'static str,
        action: Command,
        t: Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        self.action_button(div(), label, action, t, cx)
    }

    fn flow_button(
        &self,
        label: &'static str,
        action: Command,
        t: Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let focus = self.control_focus(label.into(), cx);
        self.action_button(
            self.follow(focus.clone()).track_focus(&focus),
            label,
            action,
            t,
            cx,
        )
    }

    fn action_button(
        &self,
        control: Div,
        label: &'static str,
        action: Command,
        t: Theme,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let owner = self.session.vault.clone();
        let selected = self.session.selected.clone();
        let revision = self.session.preview.as_ref().map(|p| p.revision.clone());
        let record = self.session.review.as_ref().map(|r| r.record.clone());
        let confirming = self.session.disclosure.is_some();
        let primary = matches!(
            action,
            Command::Done | Command::Apply | Command::Edit | Command::NewEvent | Command::Open
        );
        let editor = self.session.edit.as_ref().map(|e| e.body.entity_id());
        control
            .id(label)
            .role(Role::Button)
            .aria_label(label)
            .focusable()
            .tab_stop(true)
            .when(label == "Open folder…", |d| {
                d.track_focus(&self.focus.open)
            })
            .cursor_pointer()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap_1p5()
            .px(px(if t.size.width < px(540.) { 6. } else { 10. }))
            .h(px(29.))
            .text_size(px(13.))
            .rounded(px(4.))
            .border_1()
            .border_color(transparent_black())
            .text_color(t.ink)
            .font_weight(FontWeight::SEMIBOLD)
            .when(!primary, |d| {
                d.hover(move |d| d.bg(t.cap).text_color(t.accent))
                    .focus(move |d| d.border_color(t.accent))
            })
            .when(primary, |d| {
                d.bg(t.key)
                    .text_color(t.key_ink)
                    .hover(move |d| d.bg(rgb(0xffd379)))
                    .focus(move |d| d.border_color(t.key_ink))
            })
            .when(action == Command::Discard, |d| d.text_color(t.warning))
            .on_click(cx.listener(move |this, _, w, cx| {
                if let Some(owner) = &owner
                    && !this
                        .session
                        .vault
                        .as_ref()
                        .is_some_and(|v| Arc::ptr_eq(v, owner))
                {
                    return;
                }
                if record.as_ref().map(Arc::as_ptr)
                    != this.session.review.as_ref().map(|r| Arc::as_ptr(&r.record))
                    || editor != this.session.edit.as_ref().map(|e| e.body.entity_id())
                {
                    return;
                }
                if action == Command::Edit
                    && (confirming != this.session.disclosure.is_some()
                        || (confirming && label == "Edit"))
                {
                    return;
                }
                if matches!(
                    action,
                    Command::Edit | Command::Calendar | Command::ReturnCalendar | Command::Manage
                ) && (this.session.selected != selected
                    || this.session.preview.as_ref().map(|p| &p.revision) != revision.as_ref())
                {
                    return;
                }
                this.command(&action, w, cx)
            }))
            .when_some(
                match action {
                    Command::Search => Some(Icon::Search),
                    Command::Commands => Some(Icon::Cmd),
                    Command::Panels => Some(Icon::Layout),
                    Command::Refresh => Some(Icon::Refresh),
                    Command::Headings => Some(Icon::List),
                    Command::Filter if self.session.edit.is_some() => Some(Icon::Search),
                    Command::Manage => Some(Icon::Calendar),
                    _ => None,
                },
                |d, i| d.child(i.draw(t.ink)),
            )
            .when(
                !(t.size.width < px(760.) && matches!(action, Command::Commands | Command::Panels)),
                |d| d.child(label),
            )
            .when(action == Command::Panels && t.size.width >= px(760.), |d| {
                d.child(Icon::Down.draw(t.muted).size(px(13.)))
            })
            .when(
                action == Command::Commands && t.size.width >= px(1020.),
                |d| {
                    d.child(
                        div()
                            .px_1()
                            .border_1()
                            .border_color(t.edge)
                            .rounded_sm()
                            .text_xs()
                            .font_weight(FontWeight::NORMAL)
                            .text_color(t.muted)
                            .child("Ctrl Shift P"),
                    )
                },
            )
    }

    fn folders(&self, t: Theme, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let tools = Widget::WORKFLOWS
            .into_iter()
            .filter(|&x| x != Widget::Settings && self.widget_available(x))
            .collect::<Vec<_>>();
        let bottom = [Widget::Recovery, Widget::Settings]
            .into_iter()
            .filter(|&x| self.widget_available(x))
            .collect::<Vec<_>>();
        let space =
            (t.size.height - px(96. + 33. * (tools.len() + bottom.len()) as f32)).max(px(95.));
        let height = px(31. * self.session.tree.rows.len() as f32).min(space);
        t.pane(&self.focus.tree)
            .id("tree")
            .role(Role::Tree)
            .aria_label("Folders")
            .flex_1()
            .size_full()
            .bg(t.rail)
            .px_2()
            .py_2()
            .overflow_y_scroll()
            .border_color(t.rail)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|b, _, w, cx| b.focus.tree.focus(w, cx)),
            )
            .child(
                uniform_list(
                    "folders",
                    self.session.tree.rows.len(),
                    move |range, w, cx| {
                        let b = view.read(cx);
                        let tree = &b.session.tree;
                        range
                            .map(|i| {
                                let row = &tree.rows[i];
                                let selected = row.path == tree.scope;
                                let expanded = tree.expanded.contains(&row.path);
                                let label = row
                                    .path
                                    .rsplit('/')
                                    .next()
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or("All notes")
                                    .to_owned();
                                let cursor = tree.cursor == i && b.focus.tree.is_focused(w);
                                let toggle = view.clone();
                                let path = row.path.clone();
                                let branch = path.clone();
                                let choose = view.clone();
                                div()
                                    .id(row.path.clone())
                                    .role(Role::TreeItem)
                                    .aria_label(label.clone())
                                    .aria_level(row.level + 1)
                                    .aria_selected(selected)
                                    .when(row.branch, |d| d.aria_expanded(expanded))
                                    .when(cursor, |d| d.aria_active_descendant())
                                    .flex()
                                    .items_center()
                                    .h(px(31.))
                                    .rounded(px(4.))
                                    .w_full()
                                    .px_2()
                                    .pl(px(8. + row.level.saturating_sub(1).min(7) as f32 * 14.))
                                    .border_1()
                                    .border_color(if cursor { t.accent } else { t.rail })
                                    .when(selected, |d| {
                                        d.bg(t.selected)
                                            .text_color(t.accent)
                                            .font_weight(FontWeight::SEMIBOLD)
                                    })
                                    .hover(move |d| d.bg(t.selected))
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .id(("toggle", i))
                                            .w(px(18.))
                                            .flex_none()
                                            .text_color(t.muted)
                                            .when(row.branch, |d| {
                                                d.child(
                                                    if expanded { Icon::Down } else { Icon::Right }
                                                        .draw(t.muted)
                                                        .size(px(13.)),
                                                )
                                                .on_click(move |_, w, cx| {
                                                    cx.stop_propagation();
                                                    toggle.update(cx, |b, cx| {
                                                        b.focus.tree.focus(w, cx);
                                                        let s = &mut b.session;
                                                        if s.tree
                                                            .rows
                                                            .get(i)
                                                            .is_some_and(|r| r.path == branch)
                                                        {
                                                            s.tree.toggle(i, &s.catalog.folders);
                                                        }
                                                        cx.notify();
                                                    });
                                                })
                                            }),
                                    )
                                    .child(
                                        if i == 0 { Icon::Folders } else { Icon::Folder }
                                            .draw(if selected { t.accent } else { t.muted }),
                                    )
                                    .child(div().ml_2().flex_1().min_w_0().truncate().child(label))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(if selected { t.accent } else { t.muted })
                                            .child(
                                                if i == 0 {
                                                    b.session.catalog.notes.len()
                                                } else {
                                                    *b.session
                                                        .folder_counts
                                                        .get(&row.path)
                                                        .unwrap_or(&0)
                                                }
                                                .to_string(),
                                            ),
                                    )
                                    .on_click(move |_, w, cx| {
                                        choose.update(cx, |b, cx| {
                                            if b.session
                                                .tree
                                                .rows
                                                .get(i)
                                                .is_some_and(|r| r.path == path)
                                            {
                                                b.folder(i, w, cx)
                                            }
                                        })
                                    })
                            })
                            .collect()
                    },
                )
                .track_scroll(&self.session.tree_scroll)
                .flex_none()
                .h(height)
                .w_full(),
            )
            .child(
                div()
                    .flex_none()
                    .mt_3()
                    .pt_3()
                    .border_t_1()
                    .border_color(t.edge)
                    .children(tools.into_iter().map(|x| self.dock_chip(x, t, w, cx))),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .mt_2()
                    .pt_2()
                    .border_t_1()
                    .border_color(t.edge)
                    .children(bottom.into_iter().map(|x| self.dock_chip(x, t, w, cx))),
            )
    }

    fn notes(&self, t: Theme, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let s = &self.session;
        let view = cx.entity();
        if s.search.is_some() {
            return self.search_results(t, cx).into_any_element();
        }
        let count = s.catalog.notes.len();
        let message = if s.filter.task.is_some() {
            "Filtering…"
        } else if count > 0 {
            "No matches"
        } else if !s.catalog.failed.is_empty() || s.catalog.incomplete {
            "No readable notes"
        } else if self.progress.is_some() {
            "Reading notes…"
        } else {
            "No Markdown or text notes"
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .mx_3()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .bg(t.paper)
                    .my_3()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(t.edge)
                    .when(self.input.focus_handle(cx).is_focused(w), |d| {
                        d.border_color(t.accent)
                    })
                    .child(Icon::Search.draw(t.muted).text_color(t.accent))
                    .child(div().min_w_0().flex_1().child(self.input.clone())),
            )
            .child(
                t.pane(&self.focus.notes)
                    .border_color(t.rail)
                    .flex_1()
                    .id("results")
                    .debug_selector(|| "results".into())
                    .role(Role::ListBox)
                    .aria_label("Notes")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|b, _, w, cx| b.focus.notes.focus(w, cx)),
                    )
                    .when(s.visible.is_empty(), |d| {
                        d.child(div().p_4().child(message))
                    })
                    .child(
                        uniform_list("notes", s.visible.len(), move |range, _, cx| {
                            let s = &view.read(cx).session;
                            range
                                .map(|i| {
                                    let n = &s.catalog.notes[s.visible[i]];
                                    let selected = s.row == Some(i);
                                    let id = n.id.clone();
                                    let choose = view.clone();
                                    let owner = s.vault.clone();
                                    div()
                                        .id(n.id.clone())
                                        .role(Role::ListBoxOption)
                                        .aria_label(format!("{} {}", n.title, n.id))
                                        .aria_selected(selected)
                                        .when(selected, |d| d.aria_active_descendant())
                                        .h(px(58.))
                                        .w_full()
                                        .py_2()
                                        .px_3()
                                        .border_b_1()
                                        .border_color(t.edge)
                                        .cursor_pointer()
                                        .when(selected, |d| d.bg(t.selected).text_color(t.accent))
                                        .when(!selected, |d| d.hover(move |d| d.bg(t.cap)))
                                        .child(
                                            div()
                                                .truncate()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(n.title.clone()),
                                        )
                                        .child(
                                            div()
                                                .truncate()
                                                .text_xs()
                                                .text_color(t.muted)
                                                .child(n.id.clone()),
                                        )
                                        .on_click(move |event, w, cx| {
                                            choose.update(cx, |b, cx| {
                                                let s = &b.session;
                                                if !owner
                                                    .as_ref()
                                                    .zip(s.vault.as_ref())
                                                    .is_some_and(|(a, b)| Arc::ptr_eq(a, b))
                                                {
                                                    return;
                                                }
                                                if !s
                                                    .visible
                                                    .get(i)
                                                    .is_some_and(|&j| s.catalog.notes[j].id == id)
                                                {
                                                    return;
                                                }
                                                b.session.menu = None;
                                                b.select(Some(i), cx);
                                                if b.session.edit.is_some() {
                                                    return;
                                                }
                                                if event.click_count() == 2
                                                    && !b
                                                        .session
                                                        .workspace
                                                        .contains(super::workspace::Widget::Note)
                                                {
                                                    b.open_widget(
                                                        super::workspace::Widget::Note,
                                                        w,
                                                        cx,
                                                    );
                                                } else if compact(w)
                                                    && !b.session.workspace.customized
                                                {
                                                    b.session.reading = true;
                                                    b.focus.reader.focus(w, cx);
                                                } else {
                                                    b.focus.notes.focus(w, cx);
                                                }
                                            })
                                        })
                                })
                                .collect()
                        })
                        .track_scroll(&s.notes_scroll)
                        .flex_1()
                        .w_full(),
                    ),
            )
            .child(
                t.footer()
                    .child(div().flex_1().truncate().child(if s.tree.scope.is_empty() {
                        "All notes".to_string()
                    } else {
                        s.tree.scope.clone()
                    }))
                    .child(format!("{} / {}", s.visible.len(), count)),
            )
            .into_any_element()
    }

    fn consent_view(&self, t: Theme, cx: &Context<Self>) -> Div {
        let dialog = div()
            .id("first-edit")
            .role(Role::Dialog)
            .aria_label("Enable editing")
            .w_full()
            .max_w(px(555.))
            .rounded_lg()
            .bg(t.panel)
            .border_1()
            .border_color(t.rule)
            .shadow_lg()
            .child(
                div()
                    .p_5()
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).mb_3()
                        .child("Enable editing in this vault?"))
                    .child("Edits autosave after 2 seconds. Private plaintext drafts in .clin may be applied by the terminal after you leave.")
            )
            .child(
                div().flex().items_center().p_3().border_t_1().border_color(t.edge)
                    .child(self.button("Cancel", Command::Cancel, t, cx).track_focus(&self.focus.cancel_edit))
                    .child(div().flex_1())
                    .child(self.button("Enable editing (Ctrl+E)", Command::Edit, t, cx).track_focus(&self.focus.enable_edit))
            );
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(black().opacity(0.52))
            .flex()
            .items_center()
            .justify_center()
            .px_3()
            .child(dialog)
    }

    fn note_actions(&self, t: Theme, w: &Window, cx: &Context<Self>) -> Div {
        let s = &self.session;
        let row = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap_1()
            .when(t.size.width < px(400.), |d| {
                d.bg(t.rail).px_1().py_1().justify_end()
            })
            .when(compact(w) && !s.workspace.customized, |d| {
                d.child(self.button("Back", Command::Back, t, cx))
            });
        if let Some(e) = &s.edit {
            row.child(self.button("Find", Command::Filter, t, cx))
                .when(e.readonly, |d| {
                    d.child(self.button("Edit", Command::Edit, t, cx))
                })
                .when(
                    !e.readonly
                        && !matches!(
                            e.problem,
                            Some(edit::Problem::Conflict | edit::Problem::Uncertain)
                        ),
                    |d| {
                        d.child(self.button(
                            if e.problem.is_some() { "Retry" } else { "Save" },
                            Command::Save,
                            t,
                            cx,
                        ))
                    },
                )
                .child(self.button("Done", Command::Done, t, cx))
        } else {
            row.when(
                s.preview.as_ref().is_some_and(|p| !p.headings.is_empty()),
                |d| {
                    d.child(self.button(
                        if s.menu.is_some() {
                            "Close headings"
                        } else {
                            "Headings"
                        },
                        Command::Headings,
                        t,
                        cx,
                    ))
                },
            )
            .when(s.preview.is_some() && s.read.task.is_none(), |d| {
                d.child(self.button("Edit", Command::Edit, t, cx))
            })
        }
    }

    fn reader(&self, t: Theme, _w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let s = &self.session;
        let p = s.preview.as_ref();
        let id = s.selected.as_deref().unwrap_or_default();
        let title = p
            .map(|p| p.title.clone())
            .or_else(|| s.row.map(|i| s.catalog.notes[s.visible[i]].title.clone()))
            .unwrap_or_default();
        let message = if s.missing {
            "Note no longer available. Select another note."
        } else if id.is_empty() {
            "Select a note to read"
        } else if s.read_failed {
            "Cannot read this note. Check permissions, size, UTF-8 and frontmatter."
        } else if p.is_none() {
            "Loading note…"
        } else {
            "Empty note"
        };
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .id("reader")
            .debug_selector(|| "reader".into())
            .role(Role::Document)
            .aria_label("Note preview")
            .flex_1()
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|b, _, w, cx| b.focus.reader.focus(w, cx)),
            )
            .when(!title.is_empty() && s.menu.is_none(), |d| {
                d.child(
                    div()
                        .flex()
                        .justify_center()
                        .flex_none()
                        .px_6()
                        .mt(px(if t.size.width >= px(760.) { 28. } else { 18. }))
                        .mb_3()
                        .child(
                            div()
                                .w_full()
                                .max_w(px(680.))
                                .truncate()
                                .text_size(px(if t.size.width >= px(760.) { 30. } else { 26. }))
                                .line_height(px(37.))
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        ),
                )
            })
            .when(p.is_some_and(|p| p.excerpt), |d| {
                d.child(
                    div()
                        .px_4()
                        .py_2()
                        .text_color(t.warning)
                        .child("Large or complex note · plain-text excerpt"),
                )
            })
            .when(p.is_none_or(|p| p.blocks.is_empty()), |d| {
                d.child(div().p_6().text_color(t.muted).child(message))
                    .when(s.read_failed, |d| {
                        d.child(self.button("Retry note", Command::RetryRead, t, cx))
                    })
            })
            .when_some(p.cloned(), |d, p| {
                if let Some(selected) = s.menu {
                    let view = cx.entity();
                    d.child(
                        uniform_list("headings", p.headings.len(), move |range, _, _| {
                            range
                                .map(|i| {
                                    let h = &p.headings[i];
                                    let preview = Arc::downgrade(&p);
                                    let view = view.clone();
                                    div()
                                        .id(("heading", h.index))
                                        .role(Role::ListBoxOption)
                                        .aria_selected(selected == i)
                                        .when(selected == i, |d| {
                                            d.bg(t.selected).aria_active_descendant()
                                        })
                                        .cursor_pointer()
                                        .hover(move |d| d.bg(t.rail))
                                        .h(px(36.))
                                        .py_1()
                                        .pl(px(12. + f32::from(h.level) * 12.))
                                        .truncate()
                                        .child(h.title.clone())
                                        .on_click(move |_, w, cx| {
                                            view.update(cx, |b, cx| {
                                                if b.session.menu.is_none()
                                                    || !b.session.preview.as_ref().is_some_and(
                                                        |p| preview.ptr_eq(&Arc::downgrade(p)),
                                                    )
                                                {
                                                    return;
                                                }
                                                b.session.menu = Some(i);
                                                b.focus.reader.focus(w, cx);
                                                b.command(&Command::Enter, w, cx);
                                            })
                                        })
                                })
                                .collect()
                        })
                        .flex_1()
                        .w_full()
                        .track_scroll(&s.heading_scroll),
                    )
                } else {
                    let plain = id.ends_with(".txt") || p.excerpt;
                    let anchor = s.anchor;
                    d.child(
                        list(self.body.clone(), move |i, _, _| {
                            block(&p.blocks[i], t, plain, anchor == Some(i))
                        })
                        .flex_1()
                        .w_full(),
                    )
                }
            })
            .child(
                t.footer()
                    .child(Icon::Lock.draw(t.muted))
                    .child("Read-only")
                    .child(div().flex_1())
                    .when(
                        id.ends_with(".md")
                            && p.is_some()
                            && s.search.is_none()
                            && self.widget_available(Widget::Calendar),
                        |d| d.child(self.button("Note events", Command::Manage, t, cx)),
                    ),
            )
    }
}

fn block(b: &Block, t: Theme, plain: bool, target: bool) -> AnyElement {
    let size = match b.heading {
        1 => 1.75,
        2 => 1.45,
        3 => 1.25,
        4.. => 1.1,
        _ => 1.0,
    };
    let runs = b
        .runs
        .iter()
        .map(|(len, style)| {
            let mono = b.code || style.code;
            let mut face = font(if mono { t.fonts.mono } else { t.fonts.ui });
            if style.strong || b.heading > 0 {
                face.weight = FontWeight::BOLD;
            }
            if style.emphasis || b.quote {
                face.style = FontStyle::Italic;
            }
            TextRun {
                len: *len,
                font: face,
                color: if target {
                    t.accent
                } else if b.quote {
                    t.quote
                } else {
                    t.ink
                },
                background_color: style.code.then_some(t.selected),
                underline: None,
                strikethrough: style.strike.then_some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                }),
            }
        })
        .collect();
    let text = StyledText::new(b.text.clone()).with_runs(runs);
    div()
        .w_full()
        .flex()
        .justify_center()
        .px_6()
        .when(!plain, |d| d.pb_3())
        .when(plain, |d| d.min_h(rems(1.55)))
        .when(b.heading > 0, |d| d.pt_4())
        .child(
            div()
                .id("section")
                .w_full()
                .max_w(px(680.))
                .min_h(rems(1.55))
                .pl(px(b.indent.min(8) as f32 * 16.))
                .when(b.heading > 0, |d| {
                    d.role(Role::Heading).aria_level(b.heading as usize)
                })
                .when(b.quote || target, |d| {
                    d.border_l_2().border_color(t.accent).pl_4()
                })
                .when(b.code, |d| d.bg(t.rail).p_3().rounded_md())
                .when(b.rule, |d| d.border_b_1().border_color(t.edge))
                .text_size(rems(size))
                .line_height(rems(size * 1.62))
                .when(!b.text.is_empty(), |d| d.child(text)),
        )
        .into_any_element()
}

impl Render for Browser {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !cx.has_active_drag() {
            self.session.workspace.drop = None;
            self.session.workspace.float_drag = None;
        }
        if let Some(handle) = self.session.focus.take() {
            handle.focus(w, cx);
        }
        self.session.flow.frame = Arc::new(());
        let t = Theme::new(w, self.fonts);
        let active = self.session.vault.is_some();
        if self.session.disclosure.is_some()
            && !self.focus.enable_edit.is_focused(w)
            && !self.focus.cancel_edit.is_focused(w)
        {
            self.focus.cancel_edit.focus(w, cx);
        }
        let s = &mut self.session;
        s.workspace.arrange(
            s.search.is_some(),
            Self::workspace_viewport(w),
            wide(w) || s.folders,
        );
        let solo_flow = compact(w) && s.flow.active();
        let (show_tree, show_notes, show_reader) = self.visible_browse_flags(w);
        if self.session.palette.is_some() || self.session.flow.active() {
            // Focus belongs to the active surface, not the responsive reader panes.
        } else if w.focused(cx).is_none() {
            self.focus.open.focus(w, cx);
        } else if (!show_tree && self.focus.tree.is_focused(w))
            || (!show_reader && self.focus.reader.is_focused(w))
            || (!show_notes
                && (self.focus.notes.is_focused(w) || self.input.focus_handle(cx).is_focused(w)))
        {
            let fallback = if show_notes {
                self.focus.notes.clone()
            } else if show_reader {
                self.focus.reader.clone()
            } else if show_tree {
                self.focus.tree.clone()
            } else {
                self.focus.open.clone()
            };
            fallback.focus(w, cx);
        }
        let s = &self.session;
        let name = s
            .vault
            .as_ref()
            .and_then(|v| v.storage.notes_dir.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or("Clin".into());
        let warning = if s.catalog.incomplete {
            "Incomplete scan. Results may be outdated."
        } else {
            ""
        };
        let failed = s.catalog.failed.len();
        let root = div()
            .id("browser")
            .key_context("Browser")
            .font_family(t.fonts.ui)
            .on_action(cx.listener(Self::command))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.paper)
            .text_color(t.ink)
            .text_size(px(13.))
            .line_height(px(19.));
        let root = root.child(self.command_bar(name, t, w, cx));
        let root = if solo_flow {
            root.child(self.workflow_view(t, w, cx))
        } else {
            root.when(s.created.is_some() && s.edit.is_none(), |d| {
                d.child(self.button("Show created note", Command::ShowCreated, t, cx))
            })
            .when(s.entry.task.is_some(), |d| {
                d.child(div().px_4().child("Checking note…"))
            })
            .when_some(s.notice, |d, message| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .px_3()
                        .child(div().flex_1().text_color(t.warning).child(message))
                        .child(self.button("Dismiss", Command::Dismiss, t, cx)),
                )
            })
            .when_some(self.progress.clone(), |d, text| {
                d.child(
                    div()
                        .id("progress")
                        .role(Role::Status)
                        .px_4()
                        .py_1()
                        .text_color(t.muted)
                        .child(text),
                )
            })
            .when_some(self.error, |d, (e, retry)| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .px_4()
                        .text_color(t.warning)
                        .child(div().flex_1().child(e))
                        .child(self.button("Retry", retry, t, cx)),
                )
            })
            .when(!warning.is_empty() || failed > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .px_4()
                        .text_color(t.warning)
                        .child(div().flex_1().child(if failed == 0 {
                            warning.to_owned()
                        } else {
                            format!("{warning}  {failed} unavailable.")
                        }))
                        .child(self.button("Retry scan", Command::Refresh, t, cx)),
                )
            })
            .when(!active, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap_3()
                                .px_4()
                                .child(
                                    Icon::Folderopen
                                        .draw(t.muted)
                                        .size(px(38.))
                                        .text_color(t.accent),
                                )
                                .child(
                                    div()
                                        .text_size(px(22.))
                                        .font_weight(FontWeight::BOLD)
                                        .child("Open a vault"),
                                )
                                .child(div().text_color(t.muted).child(
                                    "Browse an existing folder of Markdown or plain-text notes.",
                                ))
                                .child(self.button("Open folder…", Command::Open, t, cx)),
                        ),
                )
            })
            .when(active, |d| d.child(self.workspace_view(t, w, cx)))
        };
        root.when(s.panels.is_some() && !cx.has_active_drag(), |d| {
            d.child(self.panel_menu(t, w, cx))
        })
        .when(s.disclosure.is_some(), |d| {
            d.child(self.consent_view(t, cx))
        })
        .when(s.palette.is_some(), |d| {
            d.child(self.palette_view(t, w, cx))
        })
    }
}
