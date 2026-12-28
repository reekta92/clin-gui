use crate::{
    Options,
    filter::TextInput,
    navigation::Tree,
    preview::Preview,
    vault::{Catalog, Progress, Vault},
};
use gpui::{prelude::*, *};
use std::{path::PathBuf, sync::Arc};

mod calendar;
mod edit;
mod recovery;
mod search;
mod templates;
#[cfg(test)]
mod tests;
mod view;
mod visual;
mod workflow;
mod workspace;
pub use view::bind;

// Dropping a GPUI task cancels its continuation. Tickets also invalidate in-flight
// computations between blocking operations, including A -> B -> A.
#[derive(Default)]
struct Job {
    ticket: Arc<()>,
    task: Option<Task<()>>,
    serial: Arc<async_lock::Mutex<()>>,
}

impl Job {
    fn cancel(&mut self) {
        self.ticket = Arc::new(());
        self.task = None;
    }
    fn start(&mut self) -> std::sync::Weak<()> {
        self.cancel();
        Arc::downgrade(&self.ticket)
    }
}

#[derive(Default)]
struct Session {
    vault: Option<Arc<Vault>>,
    flow: workflow::Flow,
    visual_return: Option<visual::Location>,
    calendar_return: Option<calendar::Location>,
    created: Option<String>,
    palette: Option<workflow::Palette>,
    edit: Option<edit::Edit>,
    consent: bool,
    disclosure: Option<(String, String)>,
    notice: Option<&'static str>,
    entry: Job,
    loading_hit: bool,
    focus: Option<FocusHandle>,
    source_line: Option<usize>,
    return_line: Option<(String, usize)>,
    search: Option<search::Search>,
    find: Option<search::Find>,
    review: Option<recovery::Review>,
    resolving: bool,
    disk: Option<String>,
    catalog: Arc<Catalog>,
    tree: Tree,
    query: SharedString,
    visible: Vec<usize>,
    selected: Option<String>,
    row: Option<usize>,
    missing: bool,
    preview: Option<Arc<Preview>>,
    read_failed: bool,
    menu: Option<usize>,
    panels: Option<usize>,
    panel_scroll: ScrollHandle,
    folder_counts: std::collections::HashMap<String, usize>,
    anchor: Option<usize>,
    folders: bool,
    reading: bool,
    workspace: workspace::Workspace,
    notes_scroll: UniformListScrollHandle,
    tree_scroll: UniformListScrollHandle,
    heading_scroll: UniformListScrollHandle,
    refresh: Job,
    refresh_again: bool,
    filter: Job,
    read: Job,
}

pub struct Browser {
    options: Options,
    picked: Option<PathBuf>,
    picker: Option<Task<()>>,
    open: Job,
    progress: Option<String>,
    error: Option<(&'static str, view::Command)>,
    session: Session,
    input: Entity<TextInput>,
    body: ListState,
    focus: view::Focus,
    fonts: view::Fonts,
}

impl Browser {
    pub fn new(options: Options, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let owner = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            owner
                .update(cx, |b, cx| {
                    if b.session.resolving || b.guard_close(cx) {
                        return false;
                    }
                    if b.session.edit.is_some() {
                        b.depart(edit::Departure::Quit, cx);
                        false
                    } else {
                        true
                    }
                })
                .unwrap_or(true)
        });
        cx.observe_window_activation(window, |b, w, cx| {
            if !w.is_window_active()
                && let Some(v) = &mut b.session.flow.visual
                && v.gesture.is_some()
            {
                v.stop_gesture();
                cx.notify();
            }
        })
        .detach();
        let input = cx.new(|cx| TextInput::new(cx));
        let focus = view::Focus::new(cx);
        focus.open.focus(window, cx);
        cx.observe(&input, |this, input, cx| {
            let field = input.read(cx);
            if field.marked_range.is_none() && field.content != this.session.query {
                this.session.cancel_jump();
                this.session.query = field.content.clone();
                this.filter(cx);
            }
        })
        .detach();
        let mut this = Self {
            options,
            picked: None,
            picker: None,
            open: Job::default(),
            progress: None,
            error: None,
            session: Session::default(),
            input,
            focus,
            fonts: view::Fonts::new(cx),
            body: ListState::new(0, ListAlignment::Top, px(300.)),
        };
        this.scan(false, cx);
        this
    }

    fn pick(&mut self, cx: &mut Context<Self>) {
        if self.picker.is_some() || self.session.flow.active() {
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Open vault".into()),
        });
        self.picker = Some(cx.spawn(async move |this, cx| {
            let result = paths.await;
            let _ = this.update(cx, |this, cx| {
                this.picker = None;
                if this.session.flow.active() || this.session.resolving {
                    return;
                }
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            this.picked = Some(path);
                            this.scan(false, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => {
                        this.error = Some((
                            "Folder picker unavailable. Start Clin with --vault DIR.",
                            view::Command::Open,
                        ));
                        cx.notify();
                    }
                }
            });
        }));
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.session.refresh.task.is_some() || self.open.task.is_some() {
            self.session.refresh_again = true;
        } else {
            self.scan(self.session.vault.is_some(), cx);
        }
    }

    fn scan(&mut self, refresh: bool, cx: &mut Context<Self>) {
        let active = self.session.vault.clone();
        let previous = refresh.then(|| self.session.catalog.clone());
        let first = active.is_none();
        let opts = self.options.clone();
        let picked = self.picked.clone();
        self.error = None;
        self.progress = Some(
            if refresh {
                "Refreshing…"
            } else {
                "Opening vault…"
            }
            .into(),
        );
        let job = if refresh {
            &mut self.session.refresh
        } else {
            &mut self.open
        };
        let ticket = job.start();
        let (tx, rx) = async_channel::bounded(2);
        let work = cx.background_executor().spawn(async move {
            let vault = if refresh {
                active.unwrap()
            } else {
                Vault::open(opts, picked)?
            };
            let catalog = vault.scan(&tx, first, previous.as_deref())?;
            Ok::<_, &'static str>((vault, catalog))
        });
        job.task = Some(cx.spawn(async move |this, cx| {
            let mut installed = false;
            while let Ok(progress) = rx.recv().await {
                if ticket.upgrade().is_none() {
                    return;
                }
                if this
                    .update(cx, |this, cx| {
                        match progress {
                            Progress::Counting(_, _) if refresh && this.open.task.is_some() => {}
                            Progress::Counting(n, total) => {
                                this.progress = Some(format!("Reading {n} of {total}…"))
                            }
                            Progress::First(vault, catalog) => {
                                this.install(vault, catalog, true, cx);
                                installed = true;
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = work.await;
            if ticket.upgrade().is_none() {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                if refresh {
                    this.session.refresh.task = None;
                } else {
                    this.open.task = None;
                }
                let current = this.open.task.is_none();
                if current {
                    this.progress = None;
                }
                match result {
                    Ok((vault, catalog)) => {
                        if current {
                            this.error = None;
                        }
                        this.install(vault, catalog, !refresh && !installed, cx);
                    }
                    Err(e) if current => {
                        this.error = Some(if refresh {
                            (
                                "Refresh failed. Displayed notes may be outdated.",
                                view::Command::Refresh,
                            )
                        } else {
                            (e, view::Command::Retry)
                        })
                    }
                    Err(_) => {}
                }
                if std::mem::take(&mut this.session.refresh_again) {
                    this.refresh(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn install(
        &mut self,
        vault: Arc<Vault>,
        catalog: Catalog,
        switch: bool,
        cx: &mut Context<Self>,
    ) {
        if switch && (self.session.resolving || self.session.flow.active()) {
            return;
        }
        if switch && self.session.edit.is_some() {
            self.depart(edit::Departure::Switch(vault, catalog), cx);
            return;
        }
        if switch {
            self.session = Session {
                refresh_again: self.session.refresh_again && self.session.vault.is_none(),
                ..Default::default()
            };
            self.input.update(cx, |field, cx| {
                *field = TextInput::new(cx);
                cx.notify();
            });
            self.body.reset(0);
        }
        let s = &mut self.session;
        s.vault = Some(vault);
        s.tree.rebuild(&catalog.folders);
        let mut counts = std::collections::HashMap::new();
        for note in &catalog.notes {
            for (end, _) in note.id.match_indices('/') {
                *counts.entry(&note.id[..end]).or_default() += 1;
            }
        }
        s.folder_counts = counts.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
        s.catalog = Arc::new(catalog);
        s.visible.clear();
        s.row = None;
        if s.edit.is_some() {
            self.check_disk(false, cx);
        } else if let Some(id) = &s.selected {
            if s.catalog.notes.iter().any(|n| n.id == *id) {
                self.read(cx);
            } else {
                s.missing = true;
                self.select(None, cx);
            }
        }
        self.filter(cx);
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.session;
        let ticket = s.filter.start();
        let serial = s.filter.serial.clone();
        let catalog = s.catalog.clone();
        let folder = s.tree.scope.clone();
        let query = s.query.clone();
        let check = ticket.clone();
        let work = cx.background_executor().spawn(async move {
            let _guard = serial.lock().await;
            check.upgrade()?;
            Some(catalog.matching(&folder, &query))
        });
        s.filter.task = Some(cx.spawn(async move |this, cx| {
            let Some(indices) = work.await else { return };
            if ticket.upgrade().is_none() {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                let s = &mut this.session;
                s.filter.task = None;
                s.visible = indices;
                let row = s
                    .selected
                    .as_ref()
                    .and_then(|id| s.visible.iter().position(|&i| s.catalog.notes[i].id == *id))
                    .or_else(|| (!s.visible.is_empty() && !s.missing).then_some(0));
                if s.edit.is_some() || s.search.is_some() || s.flow.active() {
                    s.row = s.selected.as_ref().and_then(|id| {
                        s.visible.iter().position(|&i| s.catalog.notes[i].id == *id)
                    });
                } else {
                    this.select(row, cx);
                }
                this.rerun(cx);
                cx.notify();
            });
        }));
        cx.notify();
        self.rerun(cx);
    }

    fn select(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let s = &mut self.session;
        let id = row.map(|r| s.catalog.notes[s.visible[r]].id.clone());
        if s.edit.is_some() {
            if let Some(id) = id
                && s.selected.as_ref() != Some(&id)
            {
                self.depart(edit::Departure::Select(id), cx);
            }
            return;
        }
        s.row = row;
        if let Some(i) = row {
            s.missing = false;
            s.notes_scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
        if s.selected != id {
            s.disclosure = None;
            if s.review.is_none() {
                s.loading_hit = false;
                s.entry.cancel();
            }
            s.selected = id;
            s.return_line = None;
            s.preview = None;
            s.menu = None;
            s.anchor = None;
            self.body.reset(0);
            self.read(cx);
        }
        cx.notify();
    }

    fn check_disk(&mut self, show: bool, cx: &mut Context<Self>) {
        let s = &mut self.session;
        let (Some(e), Some(id), Some(vault)) = (&s.edit, s.selected.clone(), s.vault.clone())
        else {
            return;
        };
        let revision = e.revision.clone();
        let generation = e.generation;
        let reload = !show && e.can_reload(cx);
        let ticket = s.read.start();
        let task = cx.background_executor().spawn(async move {
            let disk = vault.storage.load_document(&id).ok();
            let current = disk.as_ref().map(|d| d.revision());
            let changed = current.as_ref() != Some(&revision);
            let fresh = if reload && changed {
                current.and_then(|rev| {
                    let note = vault.storage.open_edit(&id, &rev).ok()?;
                    (crate::editor::supported(&note.content, false)
                        && crate::editor::supported(&note.title, true))
                    .then_some((note, rev))
                })
            } else {
                None
            };
            let text = show.then(|| {
                disk.map_or_else(
                    || "File missing or unreadable".into(),
                    |d| d.source().to_owned(),
                )
            });
            (revision, changed, fresh, text)
        });
        s.read.task = Some(cx.spawn(async move |this, cx| {
            let (revision, changed, fresh, text) = task.await;
            if ticket.upgrade().is_none() {
                return;
            }
            let _ = this.update(cx, |b, cx| {
                let s = &mut b.session;
                s.read.task = None;
                let Some(e) = &mut s.edit else {
                    return;
                };
                if show {
                    s.disk = text;
                    s.workspace
                        .sync_recovery(s.review.is_some() || s.disk.is_some());
                }
                if changed && revision == e.revision {
                    if e.readonly {
                        s.notice =
                            Some("Saved source changed. Search again to open the current version.");
                    } else if let Some((note, rev)) = fresh
                        && e.can_reload(cx)
                        && e.generation == generation
                    {
                        b.install_editor(note, rev, None, false, cx);
                        b.update_find(false, cx);
                    } else if !e.publishing() {
                        e.problem = Some(edit::Problem::Conflict);
                    }
                }
                cx.notify();
            });
        }));
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.session;
        let ticket = s.read.start();
        s.read_failed = false;
        let (Some(id), Some(vault)) = (s.selected.clone(), s.vault.clone()) else {
            return;
        };
        let serial = s.read.serial.clone();
        let check = ticket.clone();
        let work = cx.background_executor().spawn(async move {
            let _guard = serial.lock().await;
            check.upgrade()?;
            let note = vault.storage.load_note(&id).ok()?;
            check.upgrade()?;
            let revision = note.baseline?.revision();
            Some(Arc::new(Preview::new(
                note.title,
                revision,
                &note.content,
                id.ends_with(".md"),
                vault.config.features.outline_view.is_enabled(),
            )))
        });
        s.read.task = Some(cx.spawn(async move |this, cx| {
            let preview = work.await;
            if ticket.upgrade().is_none() {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                let s = &mut this.session;
                s.read.task = None;
                if s.preview.as_ref().map(|p| &p.revision) != preview.as_ref().map(|p| &p.revision)
                {
                    this.body
                        .reset(preview.as_ref().map_or(0, |p| p.blocks.len()));
                    s.menu = None;
                    s.anchor = None;
                }
                if let Some((revision, line)) = s.return_line.take()
                    && let Some(p) = preview.as_ref()
                    && revision == p.revision
                    && !p.excerpt
                    && !p.blocks.is_empty()
                {
                    let index = p
                        .blocks
                        .partition_point(|block| block.source_line <= line)
                        .saturating_sub(1);
                    this.body.scroll_to(ListOffset {
                        item_ix: index,
                        offset_in_item: px(0.),
                    });
                }
                s.read_failed = preview.is_none();
                s.preview = preview;
                cx.notify();
            });
        }));
        cx.notify();
    }
}
