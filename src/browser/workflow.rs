use super::view::Command::{self, *};
use super::*;
use clin_core::{
    config::ClinConfig,
    operation::ErrorCode,
    search::{MatchMode, TextMatcher},
    storage::Storage,
};

#[derive(Default)]
pub(super) struct Flow {
    pub visual: Option<Box<visual::Visual>>,
    pub settings: Option<Box<ClinConfig>>,
    pub templates: Option<templates::Form>,
    pub calendar: Option<calendar::Calendar>,
    pub job: Job,
    pub writing: bool,
    pub message: Option<String>,
    pub confirm: Option<Confirm>,
    pub restore: Option<FocusHandle>,
    pub frame: Arc<()>,
    pub scroll: ScrollHandle,
    pub follow: std::rc::Rc<std::cell::Cell<bool>>,
    pub controls: std::cell::RefCell<std::collections::HashMap<SharedString, FocusHandle>>,
    pub reload_required: bool,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Confirm {
    Visual,
    Leave,
    Quit,
    Reload,
    SaveSeries,
    DeleteSeries,
}

impl Flow {
    pub fn active(&self) -> bool {
        self.visual.is_some()
            || self.settings.is_some()
            || self.templates.is_some()
            || self.calendar.is_some()
    }
    pub fn composing(&self, cx: &App) -> bool {
        self.inputs()
            .iter()
            .any(|i| i.read(cx).marked_range.is_some())
    }
    fn inputs(&self) -> Vec<&Entity<TextInput>> {
        if let Some(v) = &self.visual {
            vec![v.input()]
        } else if let Some(t) = &self.templates {
            vec![&t.title]
        } else if let Some(f) = self.calendar.as_ref().and_then(|c| c.form.as_ref()) {
            f.fields.iter().collect()
        } else {
            vec![]
        }
    }
}
pub(super) fn failure(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::Busy => "Another writer is busy. Retry when it finishes.",
        ErrorCode::RecoveryRequired => "Review pending drafts in Recovery before writing.",
        ErrorCode::StaleRevision => "Data changed. Reload and review before saving.",
        ErrorCode::PermissionDenied => "Check write permissions and retry.",
        ErrorCode::DestinationExists => "Note already exists. Change the title and preview again.",
        ErrorCode::PartialCompletion => "Publication uncertain. Check saved data before retrying.",
        _ => "Could not save. Check the destination and inputs.",
    }
}

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub id: &'static str,
    pub label: &'static str,
    pub key: &'static str,
    pub command: Command,
}
#[derive(PartialEq)]
struct Origin {
    visual: Option<(visual::Location, Option<usize>)>,
    vault: Option<usize>,
    note: Option<String>,
    revision: Option<String>,
    editor: Option<EntityId>,
    folder: String,
    event: Option<String>,
    store_revision: Option<String>,
}
pub(super) struct Palette {
    pub input: Entity<TextInput>,
    pub rows: Vec<Entry>,
    pub cursor: usize,
    pub scroll: UniformListScrollHandle,
    query: SharedString,
    previous: Option<FocusHandle>,
    origin: Origin,
    _watch: Subscription,
}
impl Session {
    fn origin(&self) -> Origin {
        Origin {
            visual: self.flow.visual.as_ref().map(|v| {
                (
                    v.loc.clone(),
                    v.source.as_ref().map(|s| Arc::as_ptr(s) as usize),
                )
            }),
            vault: self.vault.as_ref().map(|v| Arc::as_ptr(v) as usize),
            note: self.selected.clone(),
            revision: self
                .edit
                .is_none()
                .then(|| self.preview.as_ref().map(|p| p.revision.clone()))
                .flatten(),
            editor: self.edit.as_ref().map(|e| e.body.entity_id()),
            folder: self.tree.scope.clone(),
            store_revision: self.flow.calendar.as_ref().map(|c| c.revision.clone()),
            event: self
                .flow
                .calendar
                .as_ref()
                .and_then(|c| c.location.resource.clone()),
        }
    }
    pub fn settings_changed(&self) -> bool {
        let Some(c) = &self.flow.settings else {
            return false;
        };
        let base = &self.vault.as_ref().unwrap().config;
        c.list.default_sort_field != base.list.default_sort_field
            || c.list.default_sort_order != base.list.default_sort_order
            || c.list.pinned_on_top != base.list.pinned_on_top
            || c.list.week_start != base.list.week_start
            || c.editor.soft_wrap != base.editor.soft_wrap
    }
    pub(super) fn unsaved(&self, cx: &App) -> bool {
        self.flow
            .visual
            .as_ref()
            .is_some_and(|v| v.dirty() || v.form.is_some() || v.editing)
            || self.settings_changed()
            || self.flow.templates.as_ref().is_some_and(|t| t.dirty(cx))
            || self
                .flow
                .calendar
                .as_ref()
                .and_then(|c| c.form.as_ref())
                .is_some_and(|f| f.dirty(cx))
    }
}
impl Browser {
    fn entries(&self, cx: &App) -> Vec<Entry> {
        let s = &self.session;
        let mut out = vec![];
        if s.flow.job.task.is_some()
            || s.resolving
            || s.review.is_some()
            || s.disk.is_some()
            || s.disclosure.is_some()
            || self.picker.is_some()
            || s.flow.confirm.is_some()
            || s.flow.writing
            || s.flow.composing(cx)
            || s.edit
                .as_ref()
                .is_some_and(|e| e.problem.is_some() || e.composing(cx) || e.departure.is_some())
            || s.find
                .as_ref()
                .is_some_and(|f| f.input.read(cx).marked_range.is_some())
            || s.search
                .as_ref()
                .is_some_and(|f| f.input.read(cx).marked_range.is_some())
            || self.input.read(cx).marked_range.is_some()
        {
            return out;
        }
        let mut add = |id, label, key, command| {
            out.push(Entry {
                id,
                label,
                key,
                command,
            })
        };
        if let Some(v) = &s.vault
            && self.open.task.is_none()
            && (!s.flow.active()
                || s.flow
                    .visual
                    .as_ref()
                    .is_some_and(|x| x.form.is_none() && !x.editing))
        {
            use visual::Kind::*;
            for (kind, id, label) in [
                (Bases, "bases.open", "Open Base"),
                (Graph, "graph.open", "Graph"),
                (Canvas, "canvas.open", "Open Canvas"),
                (Draw, "draw.open", "Open Drawing"),
            ] {
                if kind.enabled(v) {
                    add(id, label, "", Visual(kind));
                }
            }
            if Canvas.enabled(v) {
                add("canvas.new", "New Canvas", "", Create(Canvas));
            }
            if Draw.enabled(v) {
                add("draw.new", "New Drawing", "", Create(Draw));
            }
            if let Some(loc) = &s.visual_return
                && !s.flow.active()
                && loc.kind.enabled(v)
            {
                add(
                    "visual.return",
                    match loc.kind {
                        Bases => "Back to Bases",
                        Graph => "Back to Graph",
                        Canvas => "Back to Canvas",
                        Draw => "Back to Drawing",
                    },
                    "",
                    ReturnVisual,
                );
            }
            if let Some(x) = &s.flow.visual {
                add("notes", "Return to notes", "Esc", Notes);
                add("refresh", "Refresh", "Ctrl+R", Refresh);
                if x.dirty() {
                    add("save", "Save", "Ctrl+S", Save);
                }
            }
        }
        if let Some(cal) = &s.flow.calendar {
            if cal.form.is_none() {
                add(
                    "notes",
                    "Return to notes",
                    if cal.detail().is_none() && !cal.manage {
                        "Esc"
                    } else {
                        ""
                    },
                    Notes,
                );
                add("calendar.today", "Today", "", Today);
                add("calendar.month", "Month", "", Month);
                add("calendar.agenda", "Agenda", "", Agenda);
                add("calendar.reload", "Reload calendar", "Ctrl+R", Refresh);
                if cal.loaded() {
                    add("calendar.new", "New event", "", NewEvent);
                    if cal.editable() {
                        add("calendar.edit", "Edit series", "", EditEvent);
                        add("calendar.delete", "Delete series…", "", DeleteEvent);
                    }
                    if cal.note.is_some() {
                        add(
                            "calendar.manage_note_events",
                            if cal.manage {
                                "Hide links"
                            } else {
                                "Manage note events"
                            },
                            "",
                            Manage,
                        );
                        add("calendar.schedule", "Schedule note", "", Schedule);
                    }
                }
            }
        } else if !s.flow.active() {
            add("open", "Open folder", "Ctrl+O", Open);
            add("quit", "Quit", "Ctrl+Q", Quit);
            if let Some((_, retry)) = self.error {
                add("retry", "Retry", "", retry);
            }
            if let Some(v) = &s.vault {
                add("refresh", "Refresh", "Ctrl+R", Refresh);
                add("search", "Search saved notes", "Ctrl+Shift+F", Search);
                add("workspace.folders", "Panel: Folders", "", Folders);
                add("workspace.notes", "Panel: Notes", "", ToggleNotes);
                add("workspace.note", "Panel: Note", "", ToggleNote);
                add("workspace.reset", "Reset layout", "", ResetLayout);
                if self.open.task.is_none() {
                    add("settings", "Settings", "", Settings);
                    if v.config.features.templates.is_enabled() {
                        add("templates", "New note from template", "", Templates);
                    }
                    if v.config.features.calendar.is_enabled() {
                        add("calendar.open", "Calendar", "", Calendar);
                        if s.calendar_return.is_some() {
                            add("calendar.return", "Back to Calendar", "", ReturnCalendar);
                        }
                        if s.selected.as_ref().is_some_and(|id| id.ends_with(".md"))
                            && (s.edit.is_some()
                                || (s.search.is_none() && s.preview.is_some() && s.row.is_some()))
                        {
                            add(
                                "calendar.manage_note_events",
                                "Manage note events",
                                "",
                                Manage,
                            );
                        }
                    }
                }
                if let Some(e) = &s.edit {
                    if !e.readonly {
                        add("save", "Save", "Ctrl+S", Save);
                    } else {
                        add("edit", "Edit", "Ctrl+E", Edit);
                    }
                    add("done", "Done", "Ctrl+Enter", Done);
                    add("find", "Find in note", "Ctrl+F", Filter);
                } else {
                    add("filter", "Filter notes", "Ctrl+F", Filter);
                    add("recovery", "Review recovery", "Ctrl+Shift+R", Review);
                    if s.search.is_none()
                        && s.row.is_some()
                        && let Some(p) = &s.preview
                    {
                        add("edit", "Edit", "Ctrl+E", Edit);
                        if !p.headings.is_empty() {
                            add("headings", "Headings", "Ctrl+Shift+O", Headings);
                        }
                    }
                }
            }
        }
        out
    }

    fn rank(&mut self, cx: &mut Context<Self>) {
        let mut rows = self.entries(cx);
        let Some(p) = &mut self.session.palette else {
            return;
        };
        let field = p.input.read(cx);
        if field.marked_range.is_some() {
            return;
        }
        let old = p.rows.get(p.cursor).map(|e| e.id);
        let q = field.content.trim().to_lowercase();
        let matcher = TextMatcher::new(&q, MatchMode::Fuzzy);
        rows.retain(|e| q.is_empty() || matcher.matches(e.label));
        rows.sort_by_cached_key(|e| {
            let name = e.label.to_lowercase();
            let rank = if name == q {
                0
            } else if name.starts_with(&q) {
                1
            } else if name.contains(&q) {
                2
            } else {
                3
            };
            (rank, name, e.id)
        });
        p.cursor = rows.iter().position(|e| Some(e.id) == old).unwrap_or(0);
        p.query = field.content.clone();
        p.rows = rows;
        p.scroll.scroll_to_item(p.cursor, ScrollStrategy::Nearest);
        cx.notify();
    }
    pub fn dismiss_palette(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.session.palette.take() {
            p.previous
                .unwrap_or_else(|| self.focus.open.clone())
                .focus(w, cx);
            cx.notify();
        }
    }
    pub fn activate(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = &self.session.palette else {
            return;
        };
        if p.input.read(cx).marked_range.is_some() || p.query != p.input.read(cx).content {
            return;
        }
        let command = p.rows.iter().find(|e| e.id == id).map(|e| e.command);
        let current = p.origin == self.session.origin();
        self.dismiss_palette(w, cx);
        if current
            && let Some(action) = command
            && self
                .entries(cx)
                .iter()
                .any(|e| e.id == id && e.command == action)
        {
            self.command(&action, w, cx);
        }
    }
    pub(super) fn workflow_command(
        &mut self,
        a: Command,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(p) = &mut self.session.palette {
            if p.input.read(cx).marked_range.is_some() {
                if a == Escape {
                    p.input.update(cx, |i, cx| i.escape(w, cx));
                }
                return true;
            }
            match a {
                Escape | Commands => self.dismiss_palette(w, cx),
                Up | Down => {
                    p.cursor = if a == Up {
                        p.cursor.saturating_sub(1)
                    } else {
                        (p.cursor + 1).min(p.rows.len().saturating_sub(1))
                    };
                    p.scroll.scroll_to_item(p.cursor, ScrollStrategy::Nearest);
                    cx.notify();
                }
                Enter => {
                    if let Some(row) = p.rows.get(p.cursor) {
                        let id = row.id;
                        self.activate(id, w, cx)
                    }
                }
                _ => {}
            }
            return true;
        }
        if a == Commands {
            if !self.entries(cx).is_empty() {
                let input = cx.new(|cx| TextInput::search("Search commands", cx));
                let watch = cx.observe(&input, |b, _, cx| b.rank(cx));
                let previous = w.focused(cx);
                input.focus_handle(cx).focus(w, cx);
                self.session.palette = Some(Palette {
                    input,
                    previous,
                    origin: self.session.origin(),
                    query: "".into(),
                    rows: vec![],
                    cursor: 0,
                    scroll: Default::default(),
                    _watch: watch,
                });
                self.rank(cx);
            }
            return true;
        }
        if !self.session.flow.active()
            && matches!(
                a,
                Visual(_)
                    | Create(_)
                    | ReturnVisual
                    | Settings
                    | Templates
                    | Calendar
                    | ReturnCalendar
                    | Manage
            )
        {
            if self.entries(cx).iter().any(|e| e.command == a) {
                self.depart(edit::Departure::Workflow(a), cx);
            }
            return true;
        }
        let flow = &self.session.flow;
        if !flow.active() {
            return false;
        }
        if flow.writing {
            return true;
        }
        let browse_focused = self.focus.tree.is_focused(w)
            || self.focus.notes.is_focused(w)
            || self.focus.reader.is_focused(w)
            || self.input.focus_handle(cx).is_focused(w);
        if browse_focused
            && flow.visual.is_none()
            && flow.confirm.is_none()
            && !flow.composing(cx)
            && !matches!(
                a,
                Quit | Commands | Notes | Settings | Templates | Calendar | ReturnCalendar | Manage
            )
        {
            return false;
        }
        if let Some(field) = flow
            .inputs()
            .into_iter()
            .find(|i| i.read(cx).marked_range.is_some())
        {
            if a == Escape {
                field.update(cx, |i, cx| i.escape(w, cx));
            }
            return true;
        }
        if flow.visual.is_some()
            && flow.confirm.is_none()
            && !matches!(a, Next | Prev | Home | End | PageUp | PageDown)
        {
            self.visual_key(a, w, cx);
            return true;
        }
        match a {
            Next | Prev => {
                flow.follow.set(true);
                if a == Next {
                    w.focus_next(cx)
                } else {
                    w.focus_prev(cx)
                }
                if self.focus.workflow.is_focused(w) {
                    flow.scroll.set_offset(Default::default());
                }
                cx.notify()
            }
            Home | End | PageUp | PageDown
                if flow.calendar.as_ref().is_none_or(|c| c.form.is_some())
                    || matches!(a, Home | End) =>
            {
                let scroll = &flow.scroll;
                let step = scroll.bounds().size.height * 0.8;
                let y = match a {
                    Home => px(0.),
                    End => -scroll.max_offset().y,
                    PageUp => scroll.offset().y + step,
                    _ => scroll.offset().y - step,
                };
                scroll.set_offset(point(px(0.), y));
                cx.notify()
            }
            Escape if flow.confirm.is_some() => self.keep_form(cx),
            _ if flow.confirm.is_some() => {
                if a == Enter {
                    cx.propagate()
                }
            }
            Quit => {
                if !self.guard_close(cx) {
                    cx.quit()
                }
            }
            Escape | Back | Notes => self.back(a == Notes, cx),
            Enter if !self.focus.workflow.is_focused(w) => cx.propagate(),
            _ if flow.calendar.is_some() => self.calendar_command(a, cx),
            _ => {}
        }
        true
    }

    pub(super) fn enter_workflow(
        &mut self,
        a: Command,
        saved_revision: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let s = &mut self.session;
        let Some(v) = s.vault.clone() else { return };
        let kind = match a {
            Visual(k) | Create(k) => Some(k),
            ReturnVisual => s.visual_return.as_ref().map(|l| l.kind),
            _ => None,
        };
        if kind.is_some_and(|k| !k.enabled(&v) || matches!(a, Create(_)) && !k.writable())
            || (a == ReturnVisual && kind.is_none())
            || (a == Templates && !v.config.features.templates.is_enabled())
            || (matches!(a, Calendar | ReturnCalendar | Manage)
                && !v.config.features.calendar.is_enabled())
        {
            return;
        }
        s.menu = None;
        s.focus = Some(self.focus.workflow.clone());
        s.flow = Flow::default();
        let widget = match a {
            Visual(_) | Create(_) | ReturnVisual => {
                let k = kind.unwrap();
                self.start_visual(k, a, cx);
                workspace::Widget::Visual(k)
            }
            Settings => {
                s.flow.settings = Some(Box::new(v.config.clone()));
                workspace::Widget::Settings
            }
            Templates => {
                self.open_templates(cx);
                workspace::Widget::Templates
            }
            Calendar | ReturnCalendar | Manage => {
                self.open_calendar(a, saved_revision, cx);
                workspace::Widget::Calendar
            }
            _ => return,
        };
        self.session.workspace.replace_workflow(Some(widget));
        self.read(cx);
        cx.notify();
    }

    pub fn guard_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.session.flow.writing
            || self.session.flow.confirm.is_some()
            || self.session.flow.composing(cx)
        {
            return true;
        }
        if self.session.flow.visual.is_some() && self.session.unsaved(cx) {
            self.visual_depart(visual::Destination::Quit, cx);
            return true;
        }
        if self.session.unsaved(cx) {
            self.confirm(Confirm::Quit, cx);
            return true;
        }
        false
    }
    pub(super) fn confirm(&mut self, confirm: Confirm, cx: &mut Context<Self>) {
        self.session.flow.scroll.set_offset(Default::default());
        self.session.flow.confirm = Some(confirm);
        self.session.focus = Some(self.focus.workflow.clone());
        cx.notify();
    }
    pub fn keep_form(&mut self, cx: &mut Context<Self>) {
        if let Some(v) = &mut self.session.flow.visual {
            v.next = None;
        }
        self.session.flow.confirm = None;
        self.session.flow.follow.set(true);
        self.session.focus = self
            .session
            .flow
            .restore
            .take()
            .or_else(|| {
                self.session
                    .flow
                    .inputs()
                    .first()
                    .map(|i| i.focus_handle(cx))
            })
            .or_else(|| Some(self.focus.workflow.clone()));
        cx.notify();
    }
    pub fn accept(&mut self, cx: &mut Context<Self>) {
        match self.session.flow.confirm.take() {
            Some(Confirm::Visual) => {
                if let Some(next) = self.visual_mut().next.take() {
                    self.finish_visual(next, cx);
                }
            }
            Some(Confirm::Leave) => self.leave(false, cx),
            Some(Confirm::Quit) => cx.quit(),
            Some(Confirm::Reload) => self.profile(false, cx),
            Some(Confirm::SaveSeries) => self.save_event(false, cx),
            Some(Confirm::DeleteSeries) => self.save_event(true, cx),
            None => {}
        }
    }
    pub fn back(&mut self, all: bool, cx: &mut Context<Self>) {
        if self.session.flow.visual.is_some() {
            self.visual_depart(visual::Destination::Close, cx);
            return;
        }
        if self
            .session
            .flow
            .templates
            .as_ref()
            .is_some_and(|t| t.folders)
            && !all
        {
            self.session.flow.templates.as_mut().unwrap().folders = false;
            cx.notify();
        } else if self.session.unsaved(cx) {
            self.confirm(Confirm::Leave, cx)
        } else {
            self.leave(all, cx)
        }
    }
    pub(super) fn leave(&mut self, all: bool, cx: &mut Context<Self>) {
        self.session.focus = Some(self.focus.workflow.clone());
        if !all && self.calendar_back(cx) {
            return;
        }
        if let Some(c) = self.session.flow.calendar.take() {
            self.session.calendar_return = Some(c.location);
        }
        self.session.flow = Flow::default();
        self.session.workspace.replace_workflow(None);
        self.session.focus = Some(if self.session.reading {
            self.focus.reader.clone()
        } else {
            self.focus.notes.clone()
        });
        self.read(cx);
        self.filter(cx);
        cx.notify();
    }

    pub fn inspect<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let job = &mut self.session.flow.job;
        let ticket = job.start();
        let serial = job.serial.clone();
        let check = ticket.clone();
        let task = cx.background_executor().spawn(async move {
            let _guard = serial.lock().await;
            check.upgrade()?;
            Some(work())
        });
        job.task = Some(cx.spawn(async move |this, cx| {
            let Some(result) = task.await else { return };
            if ticket.upgrade().is_some() {
                let _ = this.update(cx, |b, cx| {
                    b.session.flow.job.task = None;
                    done(b, result, cx);
                    cx.notify();
                });
            }
        }));
        cx.notify();
    }

    pub fn reveal(&mut self, id: String, cx: &mut Context<Self>) {
        let s = &mut self.session;
        s.flow = Flow::default();
        s.workspace.replace_workflow(None);
        s.workspace.open(workspace::Widget::Note, false);
        s.search = None;
        s.tree.scope.clear();
        s.query = "".into();
        s.created = None;
        self.input.update(cx, |field, cx| {
            *field = TextInput::new(cx);
            cx.notify()
        });
        s.focus = Some(self.focus.reader.clone());
        s.filter.cancel();
        self.depart(edit::Departure::Select(id), cx);
        self.filter(cx);
    }

    // Publication tasks must outlive the form; navigation stays locked through delivery.
    pub fn publish<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let flow = &mut self.session.flow;
        if flow.writing || flow.composing(cx) {
            return;
        }
        flow.scroll.set_offset(Default::default());
        flow.writing = true;
        flow.job.cancel();
        flow.message = None;
        let task = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |b, cx| {
                b.session.flow.writing = false;
                b.session.focus = Some(b.focus.workflow.clone());
                done(b, result, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub fn profile(&mut self, apply: bool, cx: &mut Context<Self>) {
        use clin_core::operation::{OperationError, error_code};
        if apply && (self.session.flow.reload_required || !self.session.settings_changed()) {
            return;
        }
        let Some(mut config) = self.session.flow.settings.as_deref().cloned() else {
            return;
        };
        let v = self.session.vault.clone().unwrap();
        let implicit = self.options.config.is_none();
        self.publish(
            move || {
                if apply {
                    if let Err(e) = config.save_at(&v.config_path, false) {
                        if let Some(key) = e
                            .downcast_ref::<OperationError>()
                            .and_then(|e| e.details["key"].as_str())
                        {
                            return Err((false,format!(
                                "{key} changed in another client. Reload to discard local changes."
                            )));
                        }
                        let code=error_code(&e);
                        return Err((code==ErrorCode::PartialCompletion,failure(code).to_owned()));
                    }
                } else {
                    config = ClinConfig::read_existing(&v.config_path, implicit)
                        .map_err(|_| (false,"Cannot read profile. Check the configuration file.".to_owned()))?;
                }
                let storage = Storage::open_existing(&config, &v.storage.notes_dir, &v.config_path)
                    .map_err(|_| (apply,if apply {
                            "Profile saved; reload failed. Check vault access and reload."
                        } else {
                            "Cannot reopen vault."
                        }.to_owned()))?;
                Ok(Arc::new(Vault {
                    config,
                    config_path: v.config_path.clone(),
                    storage,
                }))
            },
            move |b, result, cx| match result {
                Err((blocked,e)) => {b.session.flow.reload_required|=blocked;b.session.flow.message=Some(e)},
                Ok(v) => {
                    let s = &mut b.session;
                    s.refresh.cancel();
                    s.filter.cancel();
                    s.read.cancel();
                    s.refresh_again = false;
                    s.preview = None;
                    s.search = None;
                    s.catalog = Arc::default();
                    s.visible.clear();
                    s.row = None;
                    s.flow.reload_required=false;
                    s.flow.settings = Some(Box::new(v.config.clone()));
                    s.flow.message = Some(
                        if apply {
                            "Profile saved."
                        } else {
                            "Profile reloaded."
                        }
                        .into(),
                    );
                    s.visual_return=None;
                    s.vault = Some(v);
                    b.refresh(cx);
                }
            },
            cx,
        )
    }
}
