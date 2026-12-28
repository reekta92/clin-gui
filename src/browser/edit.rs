use super::*;
use crate::{
    editor::{Field, supported},
    vault::Catalog,
};
use clin_core::{
    frontmatter::properties::PropertyFrame,
    notes::NoteEdit,
    operation::{ErrorCode, error_code},
    storage::{
        Note,
        document_recovery::EditorRecovery,
        documents::DocumentSnapshot,
        drafts::DraftWorker,
        editing::{idle_deadline, retry_deadline},
    },
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(super) enum Departure {
    Done,
    CloseWidget,
    Workflow(view::Command),
    Back,
    Select(String),
    Switch(Arc<Vault>, Catalog),
    Hit(super::search::Hit),
    Quit,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Problem {
    Busy,
    Invalid,
    Draft,
    Cleanup,
    Conflict,
    Uncertain,
    Denied,
    Failed,
}

impl Problem {
    fn from(code: ErrorCode) -> Self {
        match code {
            ErrorCode::Busy => Self::Busy,
            ErrorCode::StaleRevision | ErrorCode::NotFound | ErrorCode::Unsupported => {
                Self::Conflict
            }
            ErrorCode::PartialCompletion => Self::Uncertain,
            ErrorCode::PermissionDenied => Self::Denied,
            ErrorCode::InvalidInput => Self::Invalid,
            _ => Self::Failed,
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Busy => "Another writer is busy. Retrying in five seconds.",
            Self::Invalid => "Cannot save. Check the title, opening lines and frontmatter.",
            Self::Draft => "Draft unavailable. Retry or explicitly save without a checkpoint.",
            Self::Cleanup => "Recovery cleanup failed. Retry before leaving.",
            Self::Conflict => "Changed on disk or unavailable. Autosave stopped.",
            Self::Uncertain => "Publication uncertain. Review disk before leaving.",
            Self::Denied => "Save denied. Check write permissions, then retry.",
            Self::Failed => "Cannot save. Check free space and vault access, then retry.",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Work {
    Draft,
    Save,
    Unprotected,
    Clear,
    Discard,
}

struct Saved {
    snapshot: DocumentSnapshot,
    title: String,
    body: Arc<str>,
}

struct Writer {
    vault: Arc<Vault>,
    saved: Saved,
    worker: Option<DraftWorker>,
}

impl Writer {
    fn run(
        &mut self,
        work: Work,
        title: String,
        body: Arc<str>,
    ) -> Result<Option<&'static str>, Problem> {
        let storage = &self.vault.storage;
        let base = &self.saved.snapshot;
        if matches!(work, Work::Clear | Work::Discard) {
            if let Some(worker) = &self.worker {
                storage
                    .finish_draft(Some(worker), base)
                    .map_err(|_| Problem::Cleanup)?;
                self.worker = None;
            }
            return Ok(None);
        }
        if self.worker.is_none() {
            self.worker =
                Some(
                    DraftWorker::for_edit(storage).map_err(|e| match error_code(&e) {
                        ErrorCode::Busy => Problem::Busy,
                        ErrorCode::RecoveryRequired => Problem::Conflict,
                        _ => Problem::Draft,
                    })?,
                );
        }
        let worker = self.worker.as_ref().unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let edit = NoteEdit {
            baseline: base,
            title: title.as_str().into(),
            loaded_title: Some(&self.saved.title),
            body: body.clone(),
            yaml: None,
            property_pending: false,
        };
        let prepared = edit.prepare(storage, now).and_then(|source| {
            clin_core::notes::validate_source(storage, &source)?;
            Ok(source)
        });
        if work != Work::Unprotected {
            let queued = match &prepared {
                Ok(source) => worker.submit(base.clone(), source.clone()),
                Err(_) => worker.submit_editor(
                    base.clone(),
                    EditorRecovery {
                        id: base.id().into(),
                        before: Some(base.source().into()),
                        title: title.clone(),
                        loaded_title: self.saved.title.clone(),
                        yaml: PropertyFrame::parse(base.source())
                            .map_err(|_| Problem::Invalid)?
                            .yaml()
                            .into(),
                        body: body.to_string(),
                        input: None,
                    },
                ),
            };
            let flushed = queued.and_then(|_| worker.flush());
            if worker.take_error().is_some() || flushed.is_err() {
                return Err(Problem::Draft);
            }
        }
        let prepared = prepared.map_err(|_| Problem::Invalid)?;
        if work == Work::Draft {
            return Ok(None);
        }
        let published = storage
            .publish_edit(base, &prepared)
            .map_err(|e| Problem::from(error_code(&e)))?;
        let mut warning = published
            .reconciled
            .then_some("Note saved after retrying directory sync.");
        if self.saved.body != body
            && !self
                .vault
                .record_goals(base.id(), Some(base.source()), published.snapshot.source())
        {
            warning = Some("Note saved; could not update writing goals.");
        }
        self.saved = Saved {
            snapshot: published.snapshot,
            title,
            body,
        };
        Ok(warning)
    }
}

pub(super) struct Edit {
    pub title: Entity<Field>,
    pub body: Entity<Field>,
    pub readonly: bool,
    pub dirty: bool,
    pub problem: Option<Problem>,
    pub warning: Option<&'static str>,
    pub discard: bool,
    pub departure: Option<Departure>,
    pub generation: u64,
    pub revision: String,
    writer: Option<Writer>,
    running: Option<Work>,
    checkpoint: Option<u64>,
    attempted: Option<u64>,
    save: bool,
    bypass: bool,
    discarding: bool,
    draft_timer: Option<Task<()>>,
    idle: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl Edit {
    pub fn composing(&self, cx: &App) -> bool {
        self.title.read(cx).buffer.composing() || self.body.read(cx).buffer.composing()
    }
    pub fn can_reload(&self, cx: &App) -> bool {
        !self.readonly
            && !self.composing(cx)
            && !self.dirty(cx)
            && self.problem.is_none()
            && self.departure.is_none()
            && self
                .writer
                .as_ref()
                .is_some_and(|writer| writer.worker.is_none())
    }
    pub fn publishing(&self) -> bool {
        matches!(self.running, Some(Work::Save | Work::Unprotected))
    }
    pub fn status(&self) -> &'static str {
        if self.readonly {
            "Saved source"
        } else if self.discarding {
            "Discarding…"
        } else if self.publishing() {
            "Saving…"
        } else if self.dirty && self.checkpoint == Some(self.generation) {
            "Draft checkpointed"
        } else if self.dirty {
            "Unsaved"
        } else {
            "Saved"
        }
    }
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }
    fn generation(&self, cx: &App) -> u64 {
        self.title.read(cx).buffer.generation + self.body.read(cx).buffer.generation
    }
    fn timer(&mut self, duration: Duration, cx: &Context<Browser>) {
        let timer = cx.background_executor().timer(duration);
        self.idle = Some(cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |b, cx| b.request_save(false, cx));
        }));
    }
    fn dirty(&self, cx: &App) -> bool {
        self.writer.as_ref().is_none_or(|writer| {
            writer.saved.title != self.title.read(cx).buffer.text
                || writer.saved.body.as_ref() != self.body.read(cx).buffer.text
        })
    }
}

impl Browser {
    pub(super) fn open_editor(&mut self, hit: Option<super::search::Hit>, cx: &mut Context<Self>) {
        if self.session.flow.active() {
            if self.session.flow.writing
                || self.session.flow.confirm.is_some()
                || self.session.unsaved(cx)
            {
                self.back(true, cx);
                return;
            }
            self.leave(true, cx);
        }
        let s = &mut self.session;
        let Some(vault) = s.vault.clone() else { return };
        if s.edit.as_ref().is_some_and(|e| !e.readonly) || s.resolving {
            return;
        }
        let (id, revision, line, readonly) = if let Some(hit) = hit {
            (hit.id, hit.revision, Some(hit.line), true)
        } else {
            let Some(id) = s.selected.clone() else { return };
            let Some(revision) = s
                .edit
                .as_ref()
                .map(|e| e.revision.clone())
                .or_else(|| s.preview.as_ref().map(|p| p.revision.clone()))
            else {
                return;
            };
            if !s.consent {
                s.disclosure = Some((id, revision));
                cx.notify();
                return;
            }
            (id, revision, s.source_line, false)
        };
        s.disclosure = None;
        s.notice = None;
        s.loading_hit = readonly;
        let ticket = s.entry.start();
        let work = cx.background_executor().spawn(async move {
            let result = if readonly {
                vault.storage.load_note(&id)
            } else {
                vault.storage.open_edit(&id, &revision)
            };
            let note = result.map_err(|err| match error_code(&err) {
                ErrorCode::RecoveryRequired => "Pending recovery. Review drafts before editing.",
                ErrorCode::Busy => "Vault busy. Retry when the other writer finishes.",
                ErrorCode::StaleRevision => "File changed. Refresh and try again.",
                ErrorCode::PermissionDenied | ErrorCode::Unsupported => {
                    "Read-only note or alias. Check permissions and path."
                }
                _ => "Cannot open source. Check file access and frontmatter.",
            })?;
            if note
                .baseline
                .as_ref()
                .is_none_or(|b| b.revision() != revision)
            {
                return Err("File changed. Search again.");
            }
            if !supported(&note.content, false) || !supported(&note.title, true) {
                return Err(
                    "Read-only: source exceeds 1 MiB, a line exceeds 8 KiB, or title spans lines.",
                );
            }
            Ok((note, revision))
        });
        s.entry.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            if ticket.upgrade().is_none() {
                return;
            }
            let _ = this.update(cx, |b, cx| {
                b.session.entry.task = None;
                b.session.loading_hit = false;
                match result {
                    Ok((note, rev)) => b.install_editor(note, rev, line, readonly, cx),
                    Err(message) => {
                        b.session.notice = Some(message);
                        b.refresh(cx);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn install_editor(
        &mut self,
        note: Note,
        revision: String,
        line: Option<usize>,
        readonly: bool,
        cx: &mut Context<Self>,
    ) {
        let vault = self.session.vault.clone().unwrap();
        let snapshot = note.baseline.unwrap();
        let saved = Saved {
            snapshot,
            title: note.title.clone(),
            body: note.content.as_str().into(),
        };
        let title = cx.new(|cx| Field::new(note.title, true, false, readonly, false, cx));
        let body = cx.new(|cx| {
            Field::new(
                note.content,
                false,
                vault.config.editor.soft_wrap,
                readonly,
                saved.snapshot.id().ends_with(".md"),
                cx,
            )
        });
        if let Some(line) = line {
            body.update(cx, |f, cx| f.jump(line, None, cx));
        }
        let subscriptions = [&title, &body]
            .into_iter()
            .map(|field| {
                cx.observe(field, |this, _, cx| {
                    this.edited(cx);
                })
            })
            .collect();
        let s = &mut self.session;
        s.read.cancel();
        s.missing = false;
        if s.selected.as_deref() != Some(saved.snapshot.id()) {
            s.preview = None;
            s.selected = Some(saved.snapshot.id().to_owned());
            s.row = s
                .visible
                .iter()
                .position(|&i| s.catalog.notes[i].id == saved.snapshot.id());
        }
        s.menu = None;
        s.reading = true;
        s.folders = false;
        s.workspace.open(workspace::Widget::Note, false);
        s.source_line = line;
        s.focus = Some(body.focus_handle(cx));
        s.edit = Some(Edit {
            title,
            body,
            readonly,
            dirty: false,
            problem: None,
            warning: None,
            discard: false,
            departure: None,
            generation: 0,
            revision,
            writer: Some(Writer {
                vault,
                saved,
                worker: None,
            }),
            running: None,
            checkpoint: None,
            attempted: None,
            save: false,
            bypass: false,
            discarding: false,
            draft_timer: None,
            idle: None,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        let Some(e) = &mut self.session.edit else {
            return;
        };
        cx.notify();
        if e.readonly || e.composing(cx) || e.discarding {
            return;
        }
        let generation = e.generation(cx);
        if e.generation != generation {
            e.generation = generation;
            e.dirty = e.dirty(cx);
            e.discard = false;
            e.bypass = false;
            if !matches!(e.problem, Some(Problem::Conflict | Problem::Uncertain)) {
                e.problem = None;
                let now = Instant::now();
                e.timer(idle_deadline(now) - now, cx);
            }
            if e.draft_timer.is_none() {
                let timer = cx.background_executor().timer(Duration::from_millis(150));
                e.draft_timer = Some(cx.spawn(async move |this, cx| {
                    timer.await;
                    let _ = this.update(cx, |b, cx| {
                        if let Some(e) = &mut b.session.edit {
                            e.draft_timer = None;
                        }
                        b.pump(cx);
                    });
                }));
            }
            self.update_find(false, cx);
        }
        self.pump(cx);
    }

    pub(super) fn request_save(&mut self, bypass: bool, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.session.edit {
            if matches!(e.problem, Some(Problem::Conflict | Problem::Uncertain)) {
                return;
            }
            e.problem = None;
            e.idle = None;
            e.save = true;
            e.bypass = bypass;
            self.pump(cx);
        }
    }

    // One writer leaves the UI at a time. Latest fields stay in their entities;
    // completion always adopts the disk baseline before choosing the next job.
    fn pump(&mut self, cx: &mut Context<Self>) {
        let Some(e) = &mut self.session.edit else {
            return;
        };
        if e.busy() || e.composing(cx) {
            return;
        }
        e.dirty = e.dirty(cx);
        let work = if e.discarding {
            Work::Discard
        } else if !e.dirty {
            e.save = false;
            e.idle = None;
            if e.problem.is_some() {
                return;
            }
            if e.writer.as_ref().unwrap().worker.is_none() {
                if let Some(intent) = e.departure.take() {
                    self.finish_departure(intent, cx);
                }
                return;
            }
            Work::Clear
        } else if e.save && e.problem.is_none() {
            if e.bypass {
                Work::Unprotected
            } else {
                Work::Save
            }
        } else if e.checkpoint != Some(e.generation)
            && e.attempted != Some(e.generation)
            && e.draft_timer.is_none()
            && !matches!(
                e.problem,
                Some(Problem::Draft | Problem::Invalid | Problem::Uncertain)
            )
        {
            Work::Draft
        } else {
            return;
        };
        e.save = false;
        e.bypass = false;
        e.running = Some(work);
        e.attempted = Some(e.generation);
        e.draft_timer = None;
        let generation = e.generation;
        let mut writer = e.writer.take().unwrap();
        let title = e.title.read(cx).buffer.text.clone();
        let body: Arc<str> = e.body.read(cx).buffer.text.as_str().into();
        let task = cx.background_executor().spawn(async move {
            let result = writer.run(work, title, body);
            let revision = writer.saved.snapshot.revision();
            (writer, result, revision)
        });
        cx.spawn(async move |this, cx| {
            let (writer, result, revision) = task.await;
            let _ = this.update(cx, |this, cx| {
                let e = this.session.edit.as_mut().expect("active writer");
                e.writer = Some(writer);
                e.running = None;
                e.revision = revision;
                let refresh_ui = work != Work::Draft || result.is_err() || e.problem.is_some();
                let mut refresh = false;
                match result {
                    Ok(warning) => {
                        if warning.is_some() {
                            e.warning = warning;
                        }
                        match work {
                            Work::Discard => {
                                let intent = e.departure.take().unwrap_or(Departure::Done);
                                this.finish_departure(intent, cx);
                                return;
                            }
                            Work::Clear => e.checkpoint = None,
                            Work::Draft => e.checkpoint = Some(generation),
                            Work::Save | Work::Unprotected => {
                                e.checkpoint = Some(generation);
                                e.draft_timer = None;
                                if e.departure.is_some() {
                                    e.save = true;
                                }
                                refresh = true;
                            }
                        }
                    }
                    Err(Problem::Invalid | Problem::Draft) if generation != e.generation => {
                        e.draft_timer = None;
                        if e.departure.is_some() {
                            e.save = true;
                        }
                    }
                    Err(problem) => {
                        if e.discarding {
                            e.discarding = false;
                            e.title.update(cx, |f, _| f.readonly = false);
                            e.body.update(cx, |f, _| f.readonly = false);
                        }
                        e.save = false;
                        e.idle = None;
                        if problem == Problem::Busy {
                            let now = Instant::now();
                            e.timer(retry_deadline(now, ErrorCode::Busy).unwrap() - now, cx);
                        }
                        e.problem = Some(problem);
                    }
                }
                if refresh {
                    this.rerun(cx);
                    this.refresh(cx);
                }
                this.pump(cx);
                if refresh_ui {
                    cx.notify();
                }
            });
        })
        .detach();
        if work != Work::Draft || e.problem.is_some() {
            cx.notify();
        }
    }

    pub(super) fn discard(&mut self, cx: &mut Context<Self>) {
        let Some(e) = &mut self.session.edit else {
            return;
        };
        if e.busy() || e.composing(cx) || e.problem.is_none() {
            return;
        }
        if !e.discard {
            e.discard = true;
            cx.notify();
            return;
        }
        e.title.update(cx, |f, _| f.readonly = true);
        e.body.update(cx, |f, _| f.readonly = true);
        e.discarding = true;
        e.idle = None;
        e.draft_timer = None;
        e.departure = Some(Departure::Done);
        self.pump(cx);
    }

    pub(super) fn depart(&mut self, intent: Departure, cx: &mut Context<Self>) {
        if self.session.resolving {
            return;
        }
        if let Some(e) = &mut self.session.edit {
            if e.departure.is_some() || e.discarding {
                return;
            }
            e.departure = Some(intent);
            self.session.reading = true;
            if e.problem.is_none() {
                e.save = true;
                self.pump(cx);
            }
            cx.notify();
        } else {
            self.finish_departure(intent, cx);
        }
    }

    fn finish_departure(&mut self, intent: Departure, cx: &mut Context<Self>) {
        let s = &mut self.session;
        s.entry.cancel();
        s.loading_hit = false;
        s.read.cancel();
        s.disk = None;
        s.workspace.sync_recovery(s.review.is_some());
        s.disclosure = None;
        let saved_revision = s.edit.as_ref().map(|e| e.revision.clone());
        if let Some(e) = s.edit.take() {
            s.notice = e.warning;
            if matches!(
                intent,
                Departure::Done | Departure::Back | Departure::CloseWidget
            ) {
                s.return_line = Some((e.revision, e.body.read(cx).current_line()));
            }
            s.source_line = None;
            self.close_find();
        }
        match intent {
            Departure::Quit => cx.quit(),
            Departure::Workflow(action) => self.enter_workflow(action, saved_revision, cx),
            Departure::Switch(v, c) => self.install(v, c, true, cx),
            Departure::Hit(hit) => self.open_editor(Some(hit), cx),
            Departure::Select(id) => {
                let s = &mut self.session;
                s.selected = Some(id.clone());
                s.row = s.visible.iter().position(|&i| s.catalog.notes[i].id == id);
                s.preview = None;
                s.reading = true;
                s.workspace.open(workspace::Widget::Note, false);
                s.menu = None;
                s.anchor = None;
                self.body.reset(0);
                self.read(cx);
            }
            Departure::CloseWidget => {
                let s = &mut self.session;
                s.reading = false;
                s.workspace.close(workspace::Widget::Note, true);
                s.focus = Some(if s.workspace.contains(workspace::Widget::Notes) {
                    self.focus.notes.clone()
                } else if s.workspace.contains(workspace::Widget::Folders) {
                    self.focus.tree.clone()
                } else {
                    self.focus.open.clone()
                });
                self.read(cx);
            }
            Departure::Done | Departure::Back => {
                let s = &mut self.session;
                s.reading = matches!(intent, Departure::Done);
                s.focus = Some(if s.reading {
                    self.focus.reader.clone()
                } else {
                    self.focus.notes.clone()
                });
                self.read(cx);
            }
        }
        cx.notify();
    }
}
