//! One visual owner per session. Only explicit Apply, Create and Save publish bytes.
use super::{view::Command, workflow::Confirm, *};
use anyhow::{Result, ensure};
use clin_core::{
    operation::{ErrorCode, error_code},
    storage::documents::DocumentSnapshot,
};
use std::sync::atomic::{AtomicBool, Ordering};
pub mod data;
pub mod document;
use data::{Cell, Results, Row, XY};
use document::{Document, Edit, Ink, Model, Tool, Version};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind {
    Bases,
    Graph,
    Canvas,
    Draw,
}
impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Bases => "Bases",
            Self::Graph => "Graph",
            Self::Canvas => "Canvas",
            Self::Draw => "Draw",
        }
    }
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Bases => ".base",
            Self::Canvas => ".canvas",
            Self::Draw => ".draw",
            Self::Graph => "",
        }
    }
    pub fn enabled(self, v: &Vault) -> bool {
        let f = &v.config.features;
        match self {
            Self::Bases => f.bases_view,
            Self::Graph => f.graph_view,
            Self::Canvas => f.canvas_view,
            Self::Draw => f.draw_view,
        }
        .is_enabled()
    }
    pub fn writable(self) -> bool {
        matches!(self, Self::Canvas | Self::Draw)
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Camera {
    pub center: XY,
    pub zoom: f64,
}
#[derive(Clone, PartialEq)]
pub struct Location {
    pub kind: Kind,
    pub path: String,
    pub folder: String,
    pub view: Option<String>,
    pub query: String,
    pub selection: Option<String>,
    pub camera: Camera,
}
impl Location {
    pub fn new(kind: Kind, folder: String) -> Self {
        Self {
            kind,
            folder,
            path: String::new(),
            query: String::new(),
            view: None,
            selection: None,
            camera: Default::default(),
        }
    }
    pub fn picker(&self) -> bool {
        self.kind != Kind::Graph && self.path.is_empty()
    }
}

#[derive(Clone)]
pub enum Prompt {
    Create,
    Property(Arc<Cell>),
    AddText,
    Text,
    File(bool),
    Connect(String),
    Move,
    Size,
    Delete,
    Points(Tool),
    Color,
}
pub struct Form {
    pub prompt: Prompt,
    pub caption: String,
    pub input: Entity<TextInput>,
}
pub(super) enum Destination {
    Close,
    Quit,
    Switch,
    Workflow(Command),
    Load(Location),
    Note(String),
}

pub struct Gesture {
    pub start: XY,
    pub points: Vec<XY>,
    pub moving: bool,
    pub resize: Option<XY>,
    pub camera: Camera,
}
pub struct Visual {
    pub loc: Location,
    pub search: Entity<TextInput>,
    pub form: Option<Form>,
    pub source: Option<Arc<DocumentSnapshot>>,
    pub results: Arc<Results>,
    pub doc: Option<Document>,
    pub shown: Vec<usize>,
    pub scroll: UniformListScrollHandle,
    pub stale: bool,
    pub blocked: bool,
    pub conflict: bool,
    pub editing: bool,
    pub(super) next: Option<Destination>,
    pub tool: Tool,
    pub ink: Ink,
    pub bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub gesture: Option<Gesture>,
    pub inspector: bool,
    pub connecting: Option<String>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Visual {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Visual {
    fn new(loc: Location, cx: &mut App) -> Self {
        Self {
            search: cx.new(|cx| TextInput::filled("Find", &loc.query, cx)),
            loc,
            form: None,
            source: None,
            results: Default::default(),
            doc: None,
            shown: vec![],
            scroll: Default::default(),
            stale: false,
            blocked: false,
            conflict: false,
            editing: false,
            next: None,
            tool: Tool::Select,
            ink: (52, 138, 210),
            bounds: Default::default(),
            gesture: None,
            inspector: false,
            connecting: None,
            cancel: Default::default(),
        }
    }
    pub fn dirty(&self) -> bool {
        self.doc.as_ref().is_some_and(Document::dirty)
    }
    pub fn status(&self) -> &'static str {
        if self.blocked {
            "Verify saved file"
        } else if self.conflict {
            "Conflict"
        } else if self.stale {
            "Stale"
        } else if self.dirty() {
            "Unsaved"
        } else if self.doc.is_some() {
            "Saved"
        } else {
            "Read-only"
        }
    }
    pub fn rows(&self) -> &[Row] {
        self.doc
            .as_ref()
            .map_or(&self.results.rows, |doc| &doc.current.rows)
    }
    pub fn selected(&self) -> Option<&Row> {
        let id = self.loc.selection.as_ref()?;
        self.rows().iter().find(|r| &r.id == id)
    }
    pub fn filter(&mut self) {
        let q = self.loc.query.to_lowercase();
        let all = self.results.base.is_some() || q.is_empty();
        self.shown = self
            .rows()
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                all || r.id.to_lowercase().contains(&q) || r.label.to_lowercase().contains(&q)
            })
            .map(|(i, _)| i)
            .collect();
        if let Some(i) = self
            .shown
            .iter()
            .position(|&i| Some(&self.rows()[i].id) == self.loc.selection.as_ref())
        {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        } else {
            self.loc.selection = None;
            self.scroll.scroll_to_item(0, ScrollStrategy::Nearest);
        }
    }
    pub fn stop_gesture(&mut self) {
        if let Some(g) = self.gesture.take() {
            self.loc.camera = g.camera;
        }
    }
    pub fn input(&self) -> &Entity<TextInput> {
        self.form.as_ref().map_or(&self.search, |f| &f.input)
    }
    pub fn select(&mut self, i: usize) {
        self.loc.selection = self.rows().get(i).map(|r| r.id.clone());
    }
}

struct Loaded {
    results: Results,
    source: Option<Arc<DocumentSnapshot>>,
    doc: Option<Document>,
}
fn load(v: &Vault, loc: &Location, cancel: &AtomicBool) -> Result<Loaded> {
    let kind = loc.kind;
    ensure!(kind.enabled(v), "Feature disabled");
    let mut source = None;
    let mut doc = None;
    let results = if loc.picker() {
        data::files(v, kind, &loc.folder, cancel)?
    } else if kind == Kind::Graph {
        data::graph(v, cancel)?
    } else {
        ensure!(
            loc.path.ends_with(kind.suffix()) && v.config.features.file_view_enabled(&loc.path),
            "Wrong document type"
        );
        let snapshot = Arc::new(v.storage.load_direct_document(&loc.path)?);
        let results = if kind == Kind::Bases {
            data::base(v, &snapshot, loc.view.as_deref(), &loc.query, cancel)?
        } else {
            doc = Some(Document::new(Version::open(v, kind, &snapshot)?));
            Results::default()
        };
        source = Some(snapshot);
        results
    };
    Ok(Loaded {
        results,
        source,
        doc,
    })
}

impl Browser {
    pub fn visual(&self) -> &Visual {
        self.session.flow.visual.as_ref().unwrap()
    }
    pub fn visual_mut(&mut self) -> &mut Visual {
        self.session.flow.visual.as_mut().unwrap()
    }
    pub(super) fn start_visual(&mut self, kind: Kind, a: Command, cx: &mut Context<Self>) {
        let loc = if a == Command::ReturnVisual {
            self.session.visual_return.clone().unwrap()
        } else {
            Location::new(kind, self.session.tree.scope.clone())
        };
        self.session.flow.visual = Some(Box::new(Visual::new(loc.clone(), cx)));
        if matches!(a, Command::Create(_)) {
            self.new_visual(cx);
        } else {
            self.load_visual(loc, false, cx);
        }
    }
    pub fn load_visual(&mut self, loc: Location, saved: bool, cx: &mut Context<Self>) {
        let vault = self.session.vault.clone().unwrap();
        let state = self.visual_mut();
        state.cancel.store(true, Ordering::Relaxed);
        state.cancel = Arc::default();
        let cancel = state.cancel.clone();
        let request = loc.clone();
        self.session.flow.message = None;
        self.inspect(
            move || load(&vault, &request, &cancel),
            move |b, out, cx| match out {
                Ok(data) => {
                    let mut state = Visual::new(loc, cx);
                    state.results = Arc::new(data.results);
                    state.source = data.source;
                    state.doc = data.doc;
                    if let Some(base) = &state.results.base {
                        state.loc.view = Some(base.views[base.index].clone());
                    }
                    let selected = state.loc.selection.is_some();
                    state.filter();
                    if selected && state.loc.selection.is_none() {
                        b.session.flow.message =
                            Some("Previous selection is no longer displayed.".into());
                    } else if saved {
                        b.session.flow.message = Some("Saved property.".into());
                    }
                    b.session.flow.visual = Some(Box::new(state));
                    b.session.flow.scroll.set_offset(Default::default());
                    b.session.focus = Some(b.focus.workflow.clone());
                }
                Err(e) => {
                    let label = if saved {
                        "Saved; refresh failed"
                    } else {
                        "Could not load"
                    };
                    if b.visual().source.is_none() && !loc.picker() && loc.kind != Kind::Graph {
                        b.load_visual(Location::new(loc.kind, String::new()), false, cx);
                    } else {
                        b.visual_mut().stale = true;
                    }
                    b.session.flow.message = Some(format!("{label} {}: {e:#}", loc.path));
                }
            },
            cx,
        );
    }
    pub fn visual_prompt(
        &mut self,
        prompt: Prompt,
        caption: impl Into<String>,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        if self.session.flow.writing || self.visual().editing {
            return;
        }
        let input = cx.new(|cx| TextInput::filled("Value", value, cx));
        self.session.focus = Some(if matches!(prompt, Prompt::Delete) {
            self.focus.workflow.clone()
        } else {
            input.focus_handle(cx)
        });
        self.visual_mut().form = Some(Form {
            prompt,
            caption: caption.into(),
            input,
        });
        self.session.flow.message = None;
        self.session.flow.scroll.set_offset(Default::default());
        cx.notify();
    }
    pub fn new_visual(&mut self, cx: &mut Context<Self>) {
        let loc = &self.visual().loc;
        let path = if loc.folder.is_empty() {
            String::new()
        } else {
            format!("{}/", loc.folder)
        };
        self.visual_prompt(
            Prompt::Create,
            format!(
                "Create in an existing folder. Enter the full vault path ending in {}.",
                loc.kind.suffix()
            ),
            &path,
            cx,
        );
    }
    pub fn cancel_visual_form(&mut self, cx: &mut Context<Self>) {
        self.visual_mut().form = None;
        self.session.flow.message = None;
        self.session.focus = Some(self.focus.workflow.clone());
        if self.visual().loc.picker() {
            self.load_visual(self.visual().loc.clone(), false, cx);
        }
        cx.notify();
    }
    pub fn prepare_cell(&mut self, column: String, cx: &mut Context<Self>) {
        let s = self.visual();
        let Some(row) = s.selected() else { return };
        if s.stale || s.form.is_some() {
            return;
        }
        let id = row.id.clone();
        let source = s.source.clone().unwrap();
        let metadata = s.results.base.as_ref().unwrap().metadata.clone();
        let v = self.session.vault.clone().unwrap();
        let cancel = s.cancel.clone();
        self.inspect(
            move || Cell::prepare(&v, source, metadata, &id, &column, &cancel),
            |b, res, cx| match res {
                Ok(cell) => {
                    let value = cell.original.clone();
                    let caption = format!(
                        "{} · {} ({}) · Original: {}",
                        cell.note.id(),
                        cell.key,
                        cell.declared,
                        value
                    );
                    b.visual_prompt(Prompt::Property(Arc::new(cell)), caption, &value, cx);
                }
                Err(e) => b.session.flow.message = Some(e.to_string()),
            },
            cx,
        );
    }
    pub fn apply_visual(&mut self, clear: bool, cx: &mut Context<Self>) {
        let s = self.visual();
        let Some(form) = &s.form else { return };
        if s.editing || self.session.flow.writing || self.session.flow.composing(cx) || s.blocked {
            return;
        }
        let prompt = form.prompt.clone();
        let text = form.input.read(cx).content.to_string();
        let v = self.session.vault.clone().unwrap();
        let kind = s.loc.kind;
        let mut center = s.loc.camera.center;
        if let Some(doc) = &s.doc
            && let Model::Canvas(board) = &doc.current.model
            && let Some(n) = board.nodes.last()
        {
            let (x, y) = n.pos();
            center = (x + n.size().0 + 50., y);
        }
        let points = |text: &str| -> Result<Vec<XY>> {
            let numbers = text
                .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
                .filter(|s| !s.is_empty())
                .map(str::parse::<f64>)
                .collect::<std::result::Result<Vec<_>, _>>()?;
            ensure!(
                numbers.len().is_multiple_of(2) && numbers.iter().all(|n| n.is_finite()),
                "Enter pairs of finite coordinates"
            );
            Ok(numbers
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| (p[0], p[1]))
                .collect())
        };
        let change = (|| -> Result<Option<Edit>> {
            Ok(Some(match &prompt {
                Prompt::Create => {
                    let source = DocumentSnapshot::new(text.clone());
                    self.publish(
                        move || {
                            let version = Version::open(&v, kind, &source)?;
                            let result = version.publish(&v, kind, &source)?;
                            Ok((version, result))
                        },
                        move |b, result: Result<_>, cx| match result {
                            Ok((version, result)) => {
                                let state = b.visual_mut();
                                let mut loc = Location::new(kind, state.loc.folder.clone());
                                loc.path = text;
                                *state = Visual::new(loc, cx);
                                state.doc = Some(Document::new(version));
                                state.source = Some(Arc::new(result.snapshot));
                                state.filter();
                                b.session.flow.message = Some(
                                    if result.reconciled {
                                        "Created; directory sync retried."
                                    } else {
                                        "Created. Use Save to keep edits."
                                    }
                                    .into(),
                                );
                            }
                            Err(e) => b.visual_error(e),
                        },
                        cx,
                    );
                    return Ok(None);
                }
                Prompt::Property(cell) => {
                    let cell = cell.clone();
                    let loc = self.visual().loc.clone();
                    self.publish(
                        move || cell.apply(&v, (!clear).then_some(text.as_str())),
                        move |b, result, cx| match result {
                            Err(e) => b.visual_error(e),
                            Ok(()) => {
                                b.visual_mut().form = None;
                                b.refresh(cx);
                                b.load_visual(loc, true, cx);
                            }
                        },
                        cx,
                    );
                    return Ok(None);
                }
                Prompt::AddText => Edit::AddText(text.clone(), center),
                Prompt::Text => Edit::Text(text.clone()),
                Prompt::File(replace) => {
                    ensure!(
                        self.session.catalog.notes.iter().any(|n| n.id == text),
                        "Select a visible note path"
                    );
                    if !replace {
                        self.visual_mut().loc.selection = None;
                    }
                    Edit::File(text.clone(), center)
                }
                Prompt::Connect(to) => Edit::Connect(to.clone(), text.clone()),
                Prompt::Delete => Edit::Delete,
                Prompt::Points(tool) => {
                    let list = points(&text)?;
                    ensure!(*tool == Tool::Pen || list.len() == 2, "Enter two endpoints");
                    Edit::Paint(*tool, list)
                }
                Prompt::Size | Prompt::Move => {
                    let list = points(&text)?;
                    ensure!(list.len() == 1, "Enter one pair");
                    if matches!(prompt, Prompt::Size) {
                        Edit::Size(list[0])
                    } else {
                        Edit::Move(list[0])
                    }
                }
                Prompt::Color => {
                    let hex = text.trim_start_matches('#');
                    ensure!(hex.len() == 6, "Enter #RRGGBB");
                    let n = u32::from_str_radix(hex, 16)?;
                    self.visual_mut().ink = ((n >> 16) as u8, (n >> 8) as u8, n as u8);
                    self.cancel_visual_form(cx);
                    return Ok(None);
                }
            }))
        })();
        match change {
            Err(e) => self.session.flow.message = Some(e.to_string()),
            Ok(Some(edit)) => self.edit_visual(edit, cx),
            Ok(None) => {}
        }
    }
    fn visual_error(&mut self, e: anyhow::Error) {
        let code = error_code(&e);
        let state = self.visual_mut();
        state.next = None;
        state.blocked = code == ErrorCode::PartialCompletion;
        state.conflict = matches!(code, ErrorCode::StaleRevision | ErrorCode::NotFound);
        let advice = if code == ErrorCode::DestinationExists {
            "File already exists. Choose a different path."
        } else {
            workflow::failure(code)
        };
        let path = &state.loc.path;
        self.session.flow.message = Some(if path.is_empty() {
            format!("{e:#}. {advice}")
        } else {
            format!("{path}: {e:#}. {advice}")
        });
    }
    pub fn edit_visual(&mut self, edit: Edit, cx: &mut Context<Self>) {
        if self.session.flow.writing
            || self.session.flow.confirm.is_some()
            || self.session.flow.job.task.is_some()
        {
            return;
        }
        let v = self.session.vault.clone().unwrap();
        let s = self.visual_mut();
        if s.stale || s.blocked || !s.loc.kind.enabled(&v) || s.gesture.is_some() {
            return;
        }
        let Some(doc) = &s.doc else { return };
        let current = doc.current.clone();
        let saved = doc.saved.clone();
        let source = s.source.clone().unwrap();
        let id = s.loc.selection.clone().unwrap_or_default();
        let color = s.ink;
        s.editing = true;
        self.inspect(
            move || {
                let version = current.edit(&v, &source, &id, edit, color)?;
                Ok(if version.model == saved.model {
                    saved
                } else if version.model == current.model {
                    current
                } else {
                    version
                })
            },
            |b, out: Result<_>, cx| {
                let s = b.visual_mut();
                s.editing = false;
                match out {
                    Err(e) => b.session.flow.message = Some(e.to_string()),
                    Ok(version) => {
                        let doc = s.doc.as_mut().unwrap();
                        if !Arc::ptr_eq(&version, &doc.current) {
                            s.loc.selection = version.selected.clone();
                            doc.push(version);
                        }
                        s.form = None;
                        s.connecting = None;
                        s.filter();
                        b.session.flow.message = None;
                        b.session.focus = Some(b.focus.workflow.clone());
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
    pub fn visual_history(&mut self, redo: bool, cx: &mut Context<Self>) {
        if self.session.flow.writing || self.session.flow.job.task.is_some() {
            return;
        }
        let s = self.visual_mut();
        if s.form.is_some() || s.editing || s.gesture.is_some() {
            return;
        }
        if let Some(doc) = &mut s.doc {
            doc.history(redo);
            s.loc.selection = doc.current.selected.clone();
            s.filter();
            cx.notify();
        }
    }
    pub fn save_visual(&mut self, cx: &mut Context<Self>) {
        let v = self.session.vault.clone().unwrap();
        let s = self.visual();
        if self.session.flow.writing
            || self.session.flow.job.task.is_some()
            || s.editing
            || s.gesture.is_some()
            || s.form.is_some()
            || !s.dirty()
            || s.blocked
            || s.stale
            || !s.loc.kind.enabled(&v)
        {
            return;
        }
        let kind = s.loc.kind;
        let version = s.doc.as_ref().unwrap().current.clone();
        let source = s.source.clone().unwrap();
        self.session.flow.confirm = None;
        self.publish(
            move || version.publish(&v, kind, &source),
            |b, res, cx| match res {
                Err(e) => b.visual_error(e),
                Ok(publication) => {
                    let s = b.visual_mut();
                    s.source = Some(Arc::new(publication.snapshot));
                    s.conflict = false;
                    let doc = s.doc.as_mut().unwrap();
                    *doc = Document::new(doc.current.clone());
                    let next = s.next.take();
                    b.session.flow.message = Some(
                        if publication.reconciled {
                            "Saved after retrying directory sync. History cleared."
                        } else {
                            "Saved. History cleared."
                        }
                        .into(),
                    );
                    if let Some(next) = next {
                        b.finish_visual(next, cx);
                    }
                }
            },
            cx,
        );
    }
    pub(super) fn visual_depart(&mut self, dest: Destination, cx: &mut Context<Self>) {
        let f = &self.session.flow;
        if f.writing || f.confirm.is_some() || f.composing(cx) || self.visual().editing {
            return;
        }
        self.visual_mut().stop_gesture();
        if self.visual().form.is_some() {
            self.session.flow.message = Some("Apply or cancel the form first.".into());
            cx.notify();
            return;
        }
        if self.visual().dirty() {
            self.visual_mut().next = Some(dest);
            self.confirm(Confirm::Visual, cx);
        } else {
            self.finish_visual(dest, cx);
        }
    }
    pub(super) fn finish_visual(&mut self, dest: Destination, cx: &mut Context<Self>) {
        match dest {
            Destination::Quit => cx.quit(),
            Destination::Close => self.leave(true, cx),
            Destination::Switch => {
                self.leave(true, cx);
                self.pick(cx);
            }
            Destination::Workflow(a) => self.enter_workflow(a, None, cx),
            Destination::Load(loc) => self.load_visual(loc, false, cx),
            Destination::Note(id) => {
                let vault = self.session.vault.clone().unwrap();
                let loc = self.visual().loc.clone();
                let version = self.visual().doc.as_ref().map(|d| d.current.clone());
                self.inspect(
                    move || {
                        ensure!(
                            loc.kind.enabled(&vault) && clin_core::notes::is_note(&id),
                            "Note unavailable"
                        );
                        if let Some(version) = version
                            && let Model::Canvas(board) = &version.model
                        {
                            let Some(pinstar_engine::data::CanvasNode::File(n)) =
                                board.node(loc.selection.as_deref().unwrap_or_default())
                            else {
                                anyhow::bail!("Missing node")
                            };
                            ensure!(
                                vault.storage.canvas_reference(&loc.path, &n.file)?.as_ref()
                                    == Some(&id),
                                "Note reference changed"
                            );
                        }
                        vault.storage.load_direct_document(&id)?;
                        vault.storage.load_note(&id)?;
                        Ok((id, loc))
                    },
                    |b, result: Result<_>, cx| match result {
                        Ok((id, loc)) => {
                            b.session.visual_return = Some(loc);
                            b.reveal(id, cx);
                        }
                        Err(e) => b.session.flow.message = Some(format!("Note unavailable: {e}")),
                    },
                    cx,
                );
            }
        }
    }
    pub fn select_visual(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.session.flow.job.task.is_some() {
            return;
        }
        let s = self.visual_mut();
        let Some(row) = s.rows().get(i) else { return };
        let id = row.id.clone();
        if s.loc.picker() {
            let mut loc = Location::new(s.loc.kind, s.loc.folder.clone());
            loc.path = id;
            self.load_visual(loc, false, cx);
        } else if let Some(from) = s.connecting.take() {
            s.loc.selection = Some(from);
            self.visual_prompt(Prompt::Connect(id), "Connection label (optional)", "", cx);
        } else {
            s.select(i);
            s.inspector = true;
            self.session.focus = Some(self.focus.workflow.clone());
            cx.notify();
        }
    }
    pub fn find_visual(&mut self, cx: &mut Context<Self>) {
        let s = self.visual_mut();
        s.loc.query = s.search.read(cx).content.to_string();
        if s.results.base.is_some() {
            let loc = s.loc.clone();
            self.load_visual(loc, false, cx);
        } else {
            s.filter();
            self.session.focus = Some(self.focus.workflow.clone());
            cx.notify();
        }
    }
    pub(super) fn visual_key(&mut self, a: Command, w: &mut Window, cx: &mut Context<Self>) {
        use Command::*;
        let s = self.visual();
        let focused = s.input().focus_handle(cx).is_focused(w);
        if s.editing
            || (self.session.flow.job.task.is_some()
                && !matches!(
                    a,
                    Escape | Notes | Back | Quit | Open | Visual(_) | Create(_)
                ))
        {
            return;
        }
        if s.form.is_some() {
            match a {
                Escape | Back => self.cancel_visual_form(cx),
                Enter if focused => self.apply_visual(false, cx),
                Enter => cx.propagate(),
                _ => {}
            }
            return;
        }
        match a {
            Escape if s.gesture.is_some() => self.visual_mut().stop_gesture(),
            _ if s.gesture.is_some() => {}
            Left | Right | Up | Down if s.tool == Tool::Pan && !focused => self.pan_visual(a),
            Escape if s.connecting.is_some() => self.visual_mut().connecting = None,
            Escape | Notes | Back => self.visual_depart(Destination::Close, cx),
            Quit => self.visual_depart(Destination::Quit, cx),
            Open => self.visual_depart(Destination::Switch, cx),
            Refresh => self.visual_depart(Destination::Load(s.loc.clone()), cx),
            Save => self.save_visual(cx),
            Filter => {
                let input = s.search.focus_handle(cx);
                self.visual_mut().inspector = true;
                self.session.focus = Some(input);
            }
            Enter if focused => self.find_visual(cx),
            Enter if !self.focus.workflow.is_focused(w) => cx.propagate(),
            Enter => {
                if let Some(row) = s.selected() {
                    if s.loc.picker() || s.connecting.is_some() {
                        let i = s.rows().iter().position(|r| r.id == row.id).unwrap();
                        self.select_visual(i, cx);
                    } else if !s.stale
                        && let Some(id) = &row.target
                    {
                        self.visual_depart(Destination::Note(id.clone()), cx);
                    }
                }
            }
            _ if focused
                && !matches!(a, Visual(_) | Create(_) | Calendar | Settings | Templates) => {}
            Undo | Redo => self.visual_history(a == Redo, cx),
            Up | Down if !s.shown.is_empty() => {
                let pos = s
                    .shown
                    .iter()
                    .position(|&i| Some(&s.rows()[i].id) == s.loc.selection.as_ref());
                let n = pos.map_or(0, |p| {
                    if a == Up {
                        p.saturating_sub(1)
                    } else {
                        (p + 1).min(s.shown.len() - 1)
                    }
                });
                let s = self.visual_mut();
                s.select(s.shown[n]);
                s.inspector = true;
                s.scroll.scroll_to_item(n, ScrollStrategy::Nearest);
            }
            Visual(_) | Create(_) | Calendar | ReturnCalendar | Settings | Templates => {
                self.visual_depart(Destination::Workflow(a), cx)
            }
            _ => {}
        }
        cx.notify();
    }
}
