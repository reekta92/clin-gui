use super::*;
use clin_core::{
    search::{MatchMode, TextMatcher},
    search_worker::{SearchEvent, SearchRequest, SearchWorker},
};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{TryRecvError, TrySendError},
    },
    time::Duration,
};

#[derive(Clone)]
pub(super) struct Hit {
    pub id: String,
    pub revision: String,
    pub title: SharedString,
    pub line: usize,
    pub snippet: String,
}
pub(super) struct Search {
    pub input: Entity<TextInput>,
    pub query: SharedString,
    pub hits: Vec<Hit>,
    pub cursor: usize,
    pub scroll: UniformListScrollHandle,
    pub status: String,
    pub generation: Arc<AtomicU64>,
    pub errors: usize,
    pub matched: usize,
    candidate: usize,
    pub truncated: bool,
    worker: Option<SearchWorker>,
    pending: Option<SearchRequest>,
    task: Option<Task<()>>,
    _watch: Subscription,
}
impl Drop for Search {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
}

pub(super) struct Find {
    pub input: Entity<TextInput>,
    pub query: SharedString,
    pub lines: Vec<usize>,
    pub cursor: usize,
    _watch: Subscription,
}

impl Session {
    pub(super) fn cancel_jump(&mut self) {
        if self.loading_hit {
            self.entry.cancel();
            self.loading_hit = false;
        }
        if let Some(e) = &mut self.edit
            && matches!(e.departure, Some(edit::Departure::Hit(_)))
        {
            e.departure = None;
        }
    }
}

impl Browser {
    pub(super) fn find(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.session.find.is_none() {
            let input = cx.new(|cx| TextInput::search("Find in note", cx));
            let watch = cx.observe(&input, |b, input, cx| {
                let field = input.read(cx);
                if let Some(find) = &mut b.session.find
                    && field.marked_range.is_none()
                    && field.content != find.query
                {
                    find.query = field.content.clone();
                    b.update_find(true, cx);
                }
            });
            self.session.find = Some(Find {
                input,
                query: "".into(),
                lines: Vec::new(),
                cursor: 0,
                _watch: watch,
            });
        }
        self.session.reading = true;
        self.session.workspace.open(workspace::Widget::Note, false);
        self.session
            .find
            .as_ref()
            .unwrap()
            .input
            .focus_handle(cx)
            .focus(w, cx);
        self.update_find(true, cx);
    }

    pub(super) fn close_find(&mut self) {
        self.session.find = None;
    }

    pub(super) fn update_find(&mut self, jump: bool, cx: &mut Context<Self>) {
        let s = &mut self.session;
        let (Some(e), Some(f)) = (&s.edit, &mut s.find) else {
            return;
        };
        if e.composing(cx) {
            return;
        }
        f.lines.clear();
        f.cursor = 0;
        if !f.query.trim().is_empty() {
            let matcher = TextMatcher::new(f.query.trim(), MatchMode::Literal);
            f.lines = e
                .body
                .read(cx)
                .buffer
                .text
                .lines()
                .enumerate()
                .filter_map(|(i, l)| matcher.matches(l.trim()).then_some(i + 1))
                .collect();
            if jump && let Some(&line) = f.lines.first() {
                e.body
                    .update(cx, |field, cx| field.jump(line, Some(&f.query), cx));
            }
        }
        cx.notify();
    }

    pub(super) fn step_find(&mut self, back: bool, cx: &mut Context<Self>) {
        let s = &mut self.session;
        if let (Some(e), Some(f)) = (&s.edit, &mut s.find)
            && !f.lines.is_empty()
            && !e.composing(cx)
        {
            let count = f.lines.len();
            f.cursor = if back {
                f.cursor + count - 1
            } else {
                f.cursor + 1
            } % count;
            e.body.update(cx, |field, cx| {
                field.jump(f.lines[f.cursor], Some(&f.query), cx)
            });
        }
        cx.notify();
    }

    pub(super) fn search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.session.vault.is_none() {
            return;
        }
        self.session.folders = false;
        self.session.reading = false;
        self.session.workspace.open(workspace::Widget::Notes, false);
        if self.session.search.is_none() {
            let input = cx.new(|cx| TextInput::search("Search saved bodies", cx));
            let watch = cx.observe(&input, |b, input, cx| {
                let field = input.read(cx);
                if let Some(search) = &mut b.session.search
                    && field.marked_range.is_none()
                    && field.content != search.query
                {
                    search.query = field.content.clone();
                    b.session.cancel_jump();
                    b.rerun(cx);
                }
            });
            self.session.search = Some(Search {
                input,
                query: "".into(),
                hits: Vec::new(),
                cursor: 0,
                scroll: Default::default(),
                status: String::new(),
                generation: Default::default(),
                errors: 0,
                matched: 0,
                candidate: 0,
                truncated: false,
                worker: None,
                pending: None,
                task: None,
                _watch: watch,
            });
        }
        self.session
            .search
            .as_ref()
            .unwrap()
            .input
            .focus_handle(cx)
            .focus(w, cx);
        self.rerun(cx);
    }

    pub(super) fn rerun(&mut self, cx: &mut Context<Self>) {
        let Some(search) = &mut self.session.search else {
            return;
        };
        let generation = search.generation.fetch_add(1, Ordering::SeqCst) + 1;
        search.cursor = 0;
        search.errors = 0;
        search.matched = 0;
        search.candidate = 0;
        search.scroll.scroll_to_item(0, ScrollStrategy::Top);
        search.truncated = false;
        search.hits.clear();
        search.pending = None;
        search.task = None;
        search.status = "Type to search saved bodies".into();
        cx.notify();
        if search.query.trim().is_empty() {
            return;
        }
        search.status = "Searching…".into();
        if self.session.filter.task.is_some() {
            return;
        }
        let executor = cx.background_executor().clone();
        search.task = Some(cx.spawn(async move |this, cx| {
            executor.timer(Duration::from_millis(150)).await;
            let mut first = true;
            while this
                .update(cx, |b, cx| b.poll_search(generation, first, cx))
                .unwrap_or(false)
            {
                first = false;
                executor.timer(Duration::from_millis(16)).await;
            }
        }));
    }

    fn poll_search(&mut self, generation: u64, first: bool, cx: &mut Context<Self>) -> bool {
        let s = &mut self.session;
        let Some(search) = &mut s.search else {
            return false;
        };
        if generation != search.generation.load(Ordering::SeqCst) {
            return false;
        }
        if first {
            if search.worker.is_none() {
                search.worker = SearchWorker::standalone(
                    s.vault.as_ref().unwrap().storage.clone(),
                    search.generation.clone(),
                )
                .ok();
            }
            search.pending = Some(SearchRequest {
                generation,
                query: search.query.trim().to_owned(),
                candidate_ids: s
                    .visible
                    .iter()
                    .map(|&i| Arc::from(s.catalog.notes[i].id.as_str()))
                    .collect(),
            });
        }
        let failed = "Search unavailable. Ctrl+Shift+F to retry.";
        let Some(worker) = &search.worker else {
            search.status = failed.into();
            cx.notify();
            return false;
        };
        if let Some(req) = search.pending.take() {
            match worker.req_tx.try_send(req) {
                Ok(()) => {}
                Err(TrySendError::Full(req)) => search.pending = Some(req),
                Err(TrySendError::Disconnected(_)) => {
                    search.status = failed.into();
                    search.worker = None;
                    cx.notify();
                    return false;
                }
            }
        }
        for _ in 0..2 {
            match worker.event_rx.try_recv() {
                Ok(SearchEvent::Batch {
                    generation: g,
                    hits,
                    finished,
                    errors,
                    globally_truncated,
                }) if generation == g => {
                    for hit in hits {
                        // Results follow candidate order. Scan the catalog once across all batches.
                        let Some(relative) = s.visible[search.candidate..]
                            .iter()
                            .position(|&i| s.catalog.notes[i].id == hit.note_id.as_ref())
                        else {
                            continue;
                        };
                        search.candidate += relative;
                        let title: SharedString = s.catalog.notes[s.visible[search.candidate]]
                            .title
                            .clone()
                            .into();
                        search.candidate += 1;
                        search.matched += hit.match_count;
                        search.truncated |= hit.truncated;
                        search.hits.extend(hit.lines.into_iter().map(|line| Hit {
                            id: hit.note_id.to_string(),
                            revision: hit.revision.clone(),
                            title: title.clone(),
                            line: line.line_number,
                            snippet: line.snippet,
                        }));
                    }
                    search.errors = errors;
                    search.truncated |= globally_truncated;
                    cx.notify();
                    if finished {
                        search.status = if search.truncated {
                            format!("{} shown · {} matched", search.hits.len(), search.matched)
                        } else if search.hits.is_empty() {
                            if search.errors > 0
                                || s.catalog.incomplete
                                || !s.catalog.failed.is_empty()
                            {
                                "No matches in readable notes".into()
                            } else {
                                "No matching lines".into()
                            }
                        } else {
                            format!("{} lines", search.hits.len())
                        };
                        return false;
                    }
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    search.status = failed.into();
                    search.worker = None;
                    cx.notify();
                    return false;
                }
            }
        }
        true
    }

    pub(super) fn activate_hit(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(search) = &mut self.session.search else {
            return;
        };
        let Some(hit) = search.hits.get(i).cloned() else {
            return;
        };
        search.cursor = i;
        if let Some(e) = &self.session.edit
            && !e.readonly
            && self.session.selected.as_ref() == Some(&hit.id)
        {
            self.session.notice =
                Some("Already editing this note. Use Ctrl+F to find in unsaved text.");
            self.session.reading = true;
            self.session.focus = Some(e.body.focus_handle(cx));
            cx.notify();
        } else {
            self.depart(edit::Departure::Hit(hit), cx);
        }
    }
}
