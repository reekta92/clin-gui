use super::*;
use super::{
    view::Command::{self, *},
    workflow::{Confirm, failure},
};
use clin_core::{
    calendar::{
        ical::{Draft, Occurrence},
        store::{self, Resource, Store},
    },
    config::WeekStart,
    operation::{ErrorCode, error_code},
};
use jiff::{
    Timestamp, ToSpan, Zoned,
    civil::{Date, DateTime},
};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone)]
pub(super) struct Location {
    pub date: Date,
    pub agenda: bool,
    pub resource: Option<String>,
    start: Option<(DateTime, Option<Timestamp>)>,
}
impl Default for Location {
    fn default() -> Self {
        Self {
            date: Zoned::now().date(),
            agenda: false,
            resource: None,
            start: None,
        }
    }
}
impl Location {
    pub fn range(&self, week: WeekStart) -> Option<(Date, Date)> {
        if self.agenda {
            return Some((self.date, self.date.checked_add(30.days()).ok()?));
        }
        let first = self.date.first_of_month();
        let offset = match week {
            WeekStart::Monday => first.weekday().to_monday_zero_offset(),
            WeekStart::Sunday => first.weekday().to_sunday_zero_offset(),
        };
        let from = first.checked_sub(offset.days()).ok()?;
        Some((from, from.checked_add(42.days()).ok()?))
    }
    fn clear(&mut self) {
        self.resource = None;
        self.start = None;
    }
}

#[derive(Clone)]
pub(super) struct Target {
    pub id: String,
    pub revision: String,
    pub ids: Vec<String>,
}
pub(super) const LABELS: [&str; 6] = [
    "Title",
    "Start",
    "End (exclusive for all-day)",
    "Location",
    "Description",
    "RRULE (optional)",
];
pub(super) struct EventForm {
    pub fields: [Entity<TextInput>; 6],
    pub edit: Option<String>,
    pub schedule: bool,
    initial: Draft,
    pub blocked: bool,
    pub comparison: Option<String>,
}
impl EventForm {
    fn new(
        initial: Draft,
        edit: Option<String>,
        schedule: bool,
        cx: &mut Context<Browser>,
    ) -> Self {
        let values = [
            &initial.title,
            &initial.start,
            &initial.end,
            &initial.location,
            &initial.description,
            &initial.repeat,
        ];
        let fields =
            std::array::from_fn(|i| cx.new(|cx| TextInput::filled(LABELS[i], values[i], cx)));
        Self {
            fields,
            edit,
            schedule,
            initial,
            blocked: false,
            comparison: None,
        }
    }
    fn draft(&self, cx: &App) -> Draft {
        let [title, start, end, location, description, repeat] = self
            .fields
            .each_ref()
            .map(|f| f.read(cx).content.to_string());
        Draft {
            title,
            start,
            end,
            location,
            description,
            repeat,
        }
    }
    pub fn dirty(&self, cx: &App) -> bool {
        self.initial != self.draft(cx)
    }
}

#[derive(Default)]
struct Load {
    job: Job,
    cancel: Arc<AtomicBool>,
}
impl Load {
    fn restart(&mut self) -> (Arc<AtomicBool>, std::sync::Weak<()>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        (self.cancel.clone(), self.job.start())
    }
}
impl Drop for Load {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}

pub(super) struct Calendar {
    pub location: Location,
    pub events: Vec<Occurrence>,
    pub cursor: usize,
    pub partial: bool,
    pub counts: [usize; 42],
    pub store: Option<Arc<Store>>,
    pub revision: String,
    pub links: Option<BTreeMap<String, Vec<String>>>,
    pub links_failed: bool,
    pub note: Option<Target>,
    pub target: Option<String>,
    pub stale_note: bool,
    pub manage: bool,
    pub form: Option<EventForm>,
    pub retry: Option<String>,
    pub scroll: UniformListScrollHandle,
    period: Load,
    associations: Load,
}
pub(super) fn local(r: &Resource) -> bool {
    !r.deleted && r.collection.is_none() && r.remote.is_none() && r.conflict.is_none()
}
impl Calendar {
    pub fn loaded(&self) -> bool {
        self.store.is_some() && self.period.job.task.is_none()
    }
    pub fn loading(&self) -> bool {
        self.period.job.task.is_some()
    }
    pub fn editable(&self) -> bool {
        self.location
            .resource
            .as_ref()
            .and_then(|id| self.store.as_ref()?.data.resource(id).ok())
            .is_some_and(local)
    }
    pub fn detail(&self) -> Option<&Occurrence> {
        self.events.get(self.cursor).filter(|e| {
            Some(&e.resource) == self.location.resource.as_ref()
                && self.location.start == Some((e.start, e.start_utc))
        })
    }
    pub fn select(&mut self, index: usize) {
        if let Some(e) = self.events.get(index) {
            self.cursor = index;
            self.location.resource = Some(e.resource.clone());
            self.location.start = Some((e.start, e.start_utc));
        }
    }
    fn first(&mut self) {
        self.cursor = if self.location.agenda {
            0
        } else {
            self.events
                .iter()
                .position(|e| e.on_date(self.location.date))
                .unwrap_or(0)
        };
    }
}
fn load_target(v: &Vault, id: String) -> Option<Target> {
    v.direct_path(&id)?;
    let doc = v.storage.load_document(&id).ok()?;
    let ids = store::note_link_ids(doc.source()).ok()?;
    Some(Target {
        id,
        revision: doc.revision(),
        ids,
    })
}

impl Browser {
    pub(super) fn open_calendar(
        &mut self,
        a: Command,
        saved_revision: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let s = &mut self.session;
        let target = s.selected.clone().filter(|id| {
            id.ends_with(".md")
                && (saved_revision.is_some()
                    || (s.search.is_none() && s.row.is_some() && s.preview.is_some()))
                && s.catalog.notes.iter().any(|n| n.id == *id)
        });
        let location = s.calendar_return.take().unwrap_or_default();
        s.flow.calendar = Some(Calendar {
            location,
            target,
            manage: a == Manage,
            events: vec![],
            cursor: 0,
            partial: false,
            counts: [0; 42],
            store: None,
            revision: String::new(),
            links: None,
            links_failed: false,
            note: None,
            stale_note: false,
            form: None,
            retry: None,
            scroll: Default::default(),
            period: Default::default(),
            associations: Default::default(),
        });
        self.load_period(cx);
        let expected =
            saved_revision.or_else(|| self.session.preview.as_ref().map(|p| p.revision.clone()));
        self.load_links(expected, cx);
    }
    pub fn load_period(&mut self, cx: &mut Context<Self>) {
        let v = self.session.vault.clone().unwrap();
        let c = self.session.flow.calendar.as_mut().unwrap();
        let (cancel, ticket) = c.period.restart();
        c.store = None;
        c.events.clear();
        c.partial = false;
        let Some((from, until)) = c.location.range(v.config.list.week_start) else {
            return;
        };
        let agenda = c.location.agenda;
        let serial = c.period.job.serial.clone();
        let work = cx.background_executor().spawn(async move {
            let _guard = serial.lock().await;
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let store = Store::load(&v.storage).ok()?;
            let (events, warnings) =
                store::expand_events(&store.data, from, until, &cancel).ok()?;
            let revision = store.source_revision();
            let mut counts = [0; 42];
            if !agenda {
                for (i, count) in counts.iter_mut().enumerate() {
                    if cancel.load(Ordering::Relaxed) {
                        return None;
                    }
                    let day = from + (i as i64).days();
                    *count = events.iter().filter(|e| e.on_date(day)).count();
                }
            }
            Some((
                Arc::new(store),
                revision,
                events,
                !warnings.is_empty(),
                counts,
            ))
        });
        c.period.job.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            if ticket.upgrade().is_none() {
                return;
            }
            let _ = this.update(cx, |b, cx| {
                let flow = &mut b.session.flow;
                let c = flow.calendar.as_mut().unwrap();
                c.period.job.task = None;
                if let Some((store, revision, events, partial, counts)) = result {
                    c.counts = counts;
                    c.store = Some(store);
                    c.revision = revision;
                    c.events = events;
                    c.partial = partial;
                    c.first();
                    if let Some(id) = &c.location.resource {
                        if let Some(i) = c.events.iter().position(|e| {
                            &e.resource == id
                                && c.location
                                    .start
                                    .is_none_or(|start| start == (e.start, e.start_utc))
                        }) {
                            c.select(i);
                        } else {
                            c.location.clear();
                            flow.message.get_or_insert(
                                "Occurrence no longer visible in this period.".into(),
                            );
                        }
                    }
                    c.scroll.scroll_to_item(c.cursor, ScrollStrategy::Nearest);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn load_links(&mut self, expected: Option<String>, cx: &mut Context<Self>) {
        let v = self.session.vault.clone().unwrap();
        let catalog = self.session.catalog.clone();
        let c = self.session.flow.calendar.as_mut().unwrap();
        let (cancel, ticket) = c.associations.restart();
        c.links = None;
        c.links_failed = false;
        c.note = None;
        let target = c.target.clone();
        let work = cx.background_executor().spawn(async move {
            let note = target.and_then(|id| load_target(&v, id));
            let stale = expected.is_some_and(|rev| note.as_ref().is_none_or(|n| n.revision != rev));
            let mut links = BTreeMap::<String, Vec<String>>::new();
            let mut failed = catalog.incomplete || !catalog.failed.is_empty();
            for entry in catalog.notes.iter().filter(|n| n.id.ends_with(".md")) {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if v.direct_path(&entry.id).is_none() {
                    failed = true;
                    continue;
                }
                let Ok(ids) = v
                    .storage
                    .load_document(&entry.id)
                    .and_then(|d| store::note_link_ids(d.source()))
                else {
                    failed = true;
                    continue;
                };
                for id in ids {
                    links.entry(id).or_default().push(entry.id.clone())
                }
            }
            for paths in links.values_mut() {
                paths.sort();
                paths.dedup();
            }
            (note, stale, links, failed)
        });
        c.associations.job.task = Some(cx.spawn(async move |this, cx| {
            let (note, stale, links, failed) = work.await;
            if ticket.upgrade().is_none() {
                return;
            }
            let _ = this.update(cx, |b, cx| {
                let c = b.session.flow.calendar.as_mut().unwrap();
                c.associations.job.task = None;
                c.stale_note = stale;
                c.note = note.filter(|_| !stale);
                c.links = Some(links);
                c.links_failed = failed;
                cx.notify();
            });
        }));
    }
    pub fn calendar_back(&mut self, cx: &mut Context<Self>) -> bool {
        let f = &mut self.session.flow;
        let Some(c) = &mut f.calendar else {
            return false;
        };
        f.job.cancel();
        if c.form.take().is_some() {
            f.scroll.set_offset(Default::default());
        } else if c.location.resource.is_some() {
            c.location.clear()
        } else if c.manage {
            c.manage = false
        } else {
            return false;
        }
        f.message = None;
        cx.notify();
        true
    }
    pub fn date(&mut self, date: Date, agenda: bool, cx: &mut Context<Self>) {
        let c = self.session.flow.calendar.as_mut().unwrap();
        let week = self.session.vault.as_ref().unwrap().config.list.week_start;
        let before = c.location.range(week);
        let location = Location {
            date,
            agenda,
            resource: None,
            start: None,
        };
        let Some(range) = location.range(week) else {
            return;
        };
        c.location = location;
        c.first();
        self.session.focus = Some(self.focus.workflow.clone());
        if before != Some(range) {
            self.load_period(cx)
        }
        cx.notify();
    }
    pub(super) fn calendar_command(&mut self, a: Command, cx: &mut Context<Self>) {
        let f = &mut self.session.flow;
        let c = f.calendar.as_mut().unwrap();
        if c.form.is_some() || f.job.task.is_some() {
            return;
        }
        let agenda = c.location.agenda;
        let date = c.location.date;
        match a {
            Refresh => {
                f.message = None;
                self.load_period(cx);
                self.load_links(None, cx)
            }
            Month | Agenda | Today => self.date(
                if a == Today {
                    Zoned::now().date()
                } else {
                    date
                },
                a == Agenda || (a == Today && agenda),
                cx,
            ),
            Manage if c.loaded() && c.note.is_some() => c.manage = !c.manage,
            NewEvent | Schedule if c.loaded() && (a != Schedule || c.note.is_some()) => {
                let form = EventForm::new(Draft::new(date), None, a == Schedule, cx);
                self.session.focus = Some(form.fields[0].focus_handle(cx));
                c.form = Some(form);
                f.message = None;
            }
            DeleteEvent if c.loaded() && c.editable() => self.confirm(Confirm::DeleteSeries, cx),
            EditEvent if c.loaded() && c.editable() => {
                let id = c.location.resource.clone().unwrap();
                let store = c.store.clone().unwrap();
                self.inspect(
                    move || {
                        Draft::from_source(&store.data.resource(&id).ok()?.source)
                            .ok()
                            .map(|draft| (id, draft))
                    },
                    |b, result, cx| {
                        let flow = &mut b.session.flow;
                        if let Some((id, draft)) = result {
                            let form = EventForm::new(draft, Some(id), false, cx);
                            b.session.focus = Some(form.fields[0].focus_handle(cx));
                            flow.calendar.as_mut().unwrap().form = Some(form);
                        } else {
                            flow.message = Some("Cannot edit this series.".into())
                        }
                    },
                    cx,
                )
            }
            PageUp | PageDown => {
                let step = if a == PageUp { -1 } else { 1 };
                let delta = if agenda {
                    (step * 30).days()
                } else {
                    step.months()
                };
                if let Ok(date) = date.checked_add(delta) {
                    self.date(date, agenda, cx)
                }
            }
            Up | Down if agenda => {
                c.location.clear();
                c.cursor = if a == Up {
                    c.cursor.saturating_sub(1)
                } else {
                    (c.cursor + 1).min(c.events.len().saturating_sub(1))
                };
                c.scroll.scroll_to_item(c.cursor, ScrollStrategy::Nearest);
            }
            Left | Right | Up | Down => {
                let step = match a {
                    Left => -1,
                    Right => 1,
                    Up => -7,
                    _ => 7,
                };
                if let Ok(date) = date.checked_add(step.days()) {
                    self.date(date, agenda, cx)
                }
            }
            Enter if agenda || c.events.get(c.cursor).is_some_and(|e| e.on_date(date)) => {
                c.select(c.cursor)
            }
            _ => {}
        }
        cx.notify()
    }
    pub fn open_link(&mut self, id: String, cx: &mut Context<Self>) {
        if !self
            .session
            .catalog
            .notes
            .iter()
            .any(|n| n.id == id && id.ends_with(".md"))
        {
            return;
        }
        let v = self.session.vault.clone().unwrap();
        let Some(resource) = self
            .session
            .flow
            .calendar
            .as_ref()
            .and_then(|c| c.location.resource.clone())
        else {
            return;
        };
        self.inspect(
            move || load_target(&v, id).filter(|n| n.ids.contains(&resource)),
            |b, n, cx| {
                if let Some(n) = n
                    && b.session.catalog.notes.iter().any(|e| e.id == n.id)
                {
                    b.session.calendar_return = b.session.flow.calendar.take().map(|c| c.location);
                    b.reveal(n.id, cx);
                } else {
                    b.session.flow.message =
                        Some("Linked note unavailable or changed. Reload Calendar.".into())
                }
            },
            cx,
        )
    }
}

struct Saved {
    id: String,
    warning: bool,
    linked: Result<(), ErrorCode>,
}
fn link(v: &Vault, store: &Store, n: &Target, id: &str, linked: bool) -> Result<bool, ErrorCode> {
    let s = &v.storage;
    v.config
        .check_current(&v.config_path)
        .map_err(|_| ErrorCode::StaleRevision)?;
    let result = store
        .link_note(s, &n.id, id, Some(&n.revision), linked, &false.into())
        .map_err(|e| error_code(&e))?;
    if let Err(e) = result.publication {
        if error_code(&e) == ErrorCode::PartialCompletion
            && s.load_document(&n.id)
                .is_ok_and(|d| d.revision() == result.value)
        {
            return Ok(true);
        }
        return Err(error_code(&e));
    }
    Ok(false)
}
fn mutate(
    v: &Vault,
    rev: &str,
    edit: Option<String>,
    draft: Option<Draft>,
    note: Option<Target>,
) -> Result<Saved, ErrorCode> {
    let s = &v.storage;
    v.config
        .check_current(&v.config_path)
        .map_err(|_| ErrorCode::StaleRevision)?;
    let mut store = Store::load(s).map_err(|e| error_code(&e))?;
    let result = store
        .mutate(s, Some(rev), &false.into(), |data| {
            if let Some(id) = edit {
                if !local(data.resource(&id)?) {
                    return Err(clin_core::operation::OperationError::new(
                        ErrorCode::Unsupported,
                        "Local events only",
                    )
                    .into());
                }
                if let Some(draft) = draft {
                    data.update_event(&id, &draft, &[])?
                } else {
                    data.delete_event(&id, &[])?
                }
                Ok(id)
            } else {
                data.create_event(&draft.expect("new event"), None, &[])
            }
        })
        .map_err(|e| error_code(&e))?;
    let mut warning = false;
    if let Err(e) = result.publication {
        if error_code(&e) != ErrorCode::PartialCompletion
            || store.source_revision() == rev
            || !Store::load(s).is_ok_and(|disk| disk.source_revision() == store.source_revision())
        {
            return Err(error_code(&e));
        }
        warning = true;
    }
    let id = result.value;
    let linked = note.map_or(Ok(()), |n| {
        link(v, &store, &n, &id, true).map(|warn| warning |= warn)
    });
    Ok(Saved {
        id,
        warning,
        linked,
    })
}
impl Browser {
    pub fn save_event(&mut self, delete: bool, cx: &mut Context<Self>) {
        let Some(c) = &self.session.flow.calendar else {
            return;
        };
        if !c.loaded() {
            return;
        }
        let (edit, draft, note) = if delete && c.editable() {
            (c.location.resource.clone(), None, None)
        } else if !delete
            && let Some(form) = &c.form
            && !form.blocked
        {
            let note = if form.schedule {
                let Some(n) = c.note.clone() else { return };
                Some(n)
            } else {
                None
            };
            (form.edit.clone(), Some(form.draft(cx)), note)
        } else {
            return;
        };
        let revision = c.revision.clone();
        let v = self.session.vault.clone().unwrap();
        let schedule = note.is_some();
        let original = edit.as_ref().map(|_| c.location.clone());
        let date = draft
            .as_ref()
            .and_then(|d| d.start.get(..10)?.parse::<Date>().ok());
        self.publish(
            move || mutate(&v, &revision, edit, draft, note),
            move |b, result, cx| {
                let f = &mut b.session.flow;
                let c = f.calendar.as_mut().unwrap();
                match result {
                    Err(code) => {
                        let message = match code {
                            ErrorCode::InvalidInput => {
                                "Check title and dates. Series with exceptions cannot be rescheduled."
                            }
                            _ => failure(code),
                        };
                        f.message = Some(message.into());
                        if let Some(form) = &mut c.form {
                            form.blocked = matches!(
                                code, ErrorCode::StaleRevision | ErrorCode::PartialCompletion
                            );
                        }
                    }
                    Ok(saved) => {
                        c.form = None;
                        c.location.clear();
                        if !delete {
                            if let Some(location) = original {
                                c.location = location;
                            } else {
                                if let Some(date) = date {
                                    c.location.date = date;
                                }
                                c.location.resource = Some(saved.id.clone());
                            }
                        }
                        let message = match saved.linked {
                            Err(ErrorCode::PartialCompletion) => {
                                c.stale_note = true;
                                c.note = None;
                                "Event saved; link uncertain. Reload to check the note.".into()
                            }
                            Err(code) => {
                                c.retry = Some(saved.id);
                                if code == ErrorCode::StaleRevision {
                                    c.stale_note = true;
                                    c.note = None;
                                }
                                format!("Event saved; note not linked. {}", failure(code))
                            }
                            Ok(()) if saved.warning => {
                                "Saved; directory sync failed. Check saved data.".into()
                            }
                            Ok(()) if delete => {
                                "Series deleted. Remove remaining links from each note.".into()
                            }
                            Ok(()) => "Event saved.".into(),
                        };
                        f.message = Some(message);
                        b.load_period(cx);
                        if schedule && saved.linked.is_ok() {
                            b.refresh_after_link(cx);
                        }
                    }
                }
            },
            cx,
        )
    }
    pub fn compare_event(&mut self, cx: &mut Context<Self>) {
        let v = self.session.vault.clone().unwrap();
        let form = self
            .session
            .flow
            .calendar
            .as_ref()
            .unwrap()
            .form
            .as_ref()
            .unwrap();
        let id = form.edit.clone();
        self.inspect(
            move || {
                let store = Store::load(&v.storage).ok()?;
                if let Some(id) = id {
                    let r = store.data.resource(&id).ok()?;
                    let d = Draft::from_source(&r.source).ok()?;
                    Some(format!(
                        "Saved: {} · {} to {} · {} · {} · {}",
                        d.title, d.start, d.end, d.location, d.description, d.repeat
                    ))
                } else {
                    Some(format!(
                        "{} saved resources. Check Calendar before creating another event.",
                        store.data.resources.len()
                    ))
                }
            },
            |b, result, _| {
                if let Some(form) = b
                    .session
                    .flow
                    .calendar
                    .as_mut()
                    .and_then(|c| c.form.as_mut())
                {
                    form.comparison = Some(result.unwrap_or_else(|| {
                        "Series unavailable. Return to Calendar and reload.".into()
                    }))
                }
            },
            cx,
        )
    }
    pub fn set_link(&mut self, id: String, linked: bool, cx: &mut Context<Self>) {
        let c = self.session.flow.calendar.as_ref().unwrap();
        let (Some(n), Some(store)) = (c.note.clone(), c.store.clone()) else {
            return;
        };
        let v = self.session.vault.clone().unwrap();
        let target = id.clone();
        self.publish(
            move || link(&v, &store, &n, &target, linked),
            move |b, result, cx| {
                let f = &mut b.session.flow;
                let c = f.calendar.as_mut().unwrap();
                match result {
                    Ok(warning) => {
                        if c.retry.as_ref() == Some(&id) {
                            c.retry = None
                        }
                        f.message = Some(
                            if warning {
                                "Link saved; directory sync failed."
                            } else {
                                "Note links saved."
                            }
                            .into(),
                        );
                        b.refresh_after_link(cx);
                    }
                    Err(code) => {
                        f.message = Some(failure(code).into());
                        if matches!(
                            code,
                            ErrorCode::PartialCompletion | ErrorCode::StaleRevision
                        ) {
                            c.stale_note = true;
                            c.note = None;
                        }
                    }
                }
            },
            cx,
        )
    }
    fn refresh_after_link(&mut self, cx: &mut Context<Self>) {
        self.session.preview = None;
        self.session.search = None;
        self.read(cx);
        self.load_links(None, cx);
        self.refresh(cx);
    }
}
