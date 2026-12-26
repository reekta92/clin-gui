use super::*;
use clin_core::{
    notes::validate_source,
    operation::{ErrorCode, error_code},
    storage::Note,
    templates::{Template, TemplateSummary},
};
use std::collections::BTreeMap;

pub(super) struct Form {
    pub items: Vec<TemplateSummary>,
    pub selected: Option<usize>,
    pub folder: String,
    initial: String,
    pub title: Entity<TextInput>,
    pub preview: Option<Arc<Prepared>>,
    pub partial: bool,
    pub folders: bool,
    pub page: usize,
    pub uncertain: bool,
    _watch: Subscription,
}
pub(super) struct Prepared {
    pub id: String,
    pub title: String,
    pub warning: Option<String>,
    pub source: String,
    typed: String,
    variables: BTreeMap<String, String>,
}
impl Form {
    pub fn dirty(&self, cx: &App) -> bool {
        self.selected.is_some()
            || self.folder != self.initial
            || !self.title.read(cx).content.is_empty()
    }
    pub fn current(&self, cx: &App) -> Option<&Arc<Prepared>> {
        let field = self.title.read(cx);
        self.preview
            .as_ref()
            .filter(|p| field.marked_range.is_none() && field.content.as_ref() == p.typed)
    }
}
fn prepare(
    v: &Vault,
    item: TemplateSummary,
    folder: String,
    typed: String,
) -> Result<Prepared, &'static str> {
    let s = &v.storage;
    let path = s
        .template_file_path(&format!("{}.toml", item.filename))
        .map_err(|_| "Invalid template path.")?;
    let doc = s
        .load_template_document(&path)
        .map_err(|_| "Template unavailable. Reload templates.")?;
    doc.check_revision(&item.revision)
        .map_err(|_| "Template changed. Reload templates.")?;
    let mut template = Template::parse(doc.source()).map_err(|_| "Invalid template.")?;
    if !folder.is_empty() && !v.direct_path(&folder).is_some_and(|p| p.is_dir()) {
        return Err("Choose an existing, direct vault folder.");
    }
    let variables = s
        .folder_template_variables(&folder)
        .map_err(|_| "Check folder variables and permissions.")?;
    if !typed.is_empty() {
        template.title.template = None
    }
    let rendered = template
        .render_checked(&variables)
        .map_err(|_| "Invalid header or template expansion exceeds 16 MiB.")?;
    let warning = rendered.warning();
    let title = if typed.is_empty() {
        rendered.title.unwrap_or_else(|| "New Note".into())
    } else {
        typed.clone()
    };
    let name = format!("{}.md", s.note_file_stem_from_title(&title));
    let id = if folder.is_empty() {
        name
    } else {
        format!("{folder}/{name}")
    };
    if !s.catalog_file_visible(&id, false, &v.config.list.file_extensions) {
        return Err("Choose a visible Markdown destination.");
    }
    let source = s
        .note_source(
            &id,
            &Note {
                baseline: None,
                title: title.clone(),
                content: rendered.content,
                updated_at: jiff::Timestamp::now().as_second() as u64,
                tags: vec![],
            },
        )
        .map_err(|_| "Cannot prepare this note. Check title and header.")?;
    if source.len() > 16 * 1024 * 1024 {
        return Err("Note exceeds 16 MiB.");
    }
    validate_source(s, &source).map_err(|_| "Invalid note properties.")?;
    Ok(Prepared {
        id,
        title,
        warning,
        source,
        typed,
        variables,
    })
}

fn create(
    v: &Vault,
    item: TemplateSummary,
    folder: &str,
    p: &Prepared,
) -> Result<Option<&'static str>, ErrorCode> {
    let s = &v.storage;
    let sync_warning = {
        let writer = s.saved_data_writer().map_err(|e| error_code(&e))?;
        v.config
            .check_current(&v.config_path)
            .map_err(|_| ErrorCode::StaleRevision)?;
        let doc = s
            .template_file_path(&format!("{}.toml", item.filename))
            .and_then(|path| s.load_template_document(&path))
            .map_err(|_| ErrorCode::StaleRevision)?;
        if doc.revision() != item.revision
            || (!folder.is_empty() && !v.direct_path(folder).is_some_and(|p| p.is_dir()))
            || s.folder_template_variables(folder).as_ref().ok() != Some(&p.variables)
        {
            return Err(ErrorCode::StaleRevision);
        }
        match writer.create_markdown(&p.id, &p.source) {
            Ok(_) => false,
            Err(e)
                if error_code(&e) == ErrorCode::PartialCompletion
                    && s.load_document(&p.id).is_ok_and(|d| d.source() == p.source) =>
            {
                true
            }
            Err(e) => return Err(error_code(&e)),
        }
    };
    let goals = v.record_goals(&p.id, None, &p.source);
    Ok(if sync_warning {
        Some("Note created; directory sync failed. Check the saved file.")
    } else if !goals {
        Some("Note created; writing goals unavailable.")
    } else {
        None
    })
}

impl Browser {
    pub fn open_templates(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.session;
        let folder = if s.search.is_some() {
            String::new()
        } else {
            s.tree.scope.clone()
        };
        let title = cx.new(|cx| TextInput::search("Title override (optional)", cx));
        let watch = cx.observe(&title, |b, _, cx| {
            let flow = &mut b.session.flow;
            if let Some(t) = &mut flow.templates
                && t.current(cx).is_none()
            {
                t.preview = None;
                cx.notify();
            }
        });
        s.flow.templates = Some(Form {
            items: vec![],
            selected: None,
            initial: folder.clone(),
            folder,
            title,
            preview: None,
            partial: false,
            folders: false,
            page: 0,
            uncertain: false,
            _watch: watch,
        });
        self.scan_templates(cx)
    }
    pub fn scan_templates(&mut self, cx: &mut Context<Self>) {
        let v = self.session.vault.clone().unwrap();
        let f = &mut self.session.flow;
        f.message = None;
        let t = f.templates.as_mut().unwrap();
        t.selected = None;
        t.preview = None;
        t.items.clear();
        t.page = 0;
        self.inspect(
            move || {
                v.storage.scan_templates().map(|mut scan| {
                    scan.items
                        .sort_by_cached_key(|i| (i.name.to_lowercase(), i.filename.clone()));
                    scan
                })
            },
            |b, result, _| {
                let flow = &mut b.session.flow;
                let t = flow.templates.as_mut().unwrap();
                match result {
                    Ok(scan) => {
                        t.items = scan.items;
                        t.partial = !scan.warnings.is_empty();
                    }
                    Err(_) => {
                        flow.message =
                            Some("Templates unavailable. Check access and reload.".into())
                    }
                }
            },
            cx,
        )
    }
    pub fn template_preview(&mut self, cx: &mut Context<Self>) {
        let v = self.session.vault.clone().unwrap();
        let f = &mut self.session.flow;
        let t = f.templates.as_mut().unwrap();
        let Some(i) = t.selected else { return };
        let item = t.items[i].clone();
        let folder = t.folder.clone();
        let typed = t.title.read(cx).content.to_string();
        t.preview = None;
        f.message = None;
        self.inspect(
            move || prepare(&v, item, folder, typed),
            |b, result, cx| {
                let f = &mut b.session.flow;
                let t = f.templates.as_mut().unwrap();
                match result {
                    Ok(p) if p.typed == t.title.read(cx).content.as_ref() => {
                        t.preview = Some(Arc::new(p))
                    }
                    Ok(_) => {}
                    Err(e) => f.message = Some(e.into()),
                }
            },
            cx,
        )
    }
    pub fn create_template(&mut self, cx: &mut Context<Self>) {
        let v = self.session.vault.clone().unwrap();
        let Some(t) = &self.session.flow.templates else {
            return;
        };
        let Some(p) = t.current(cx).cloned() else {
            return;
        };
        if t.uncertain || self.session.flow.writing {
            return;
        }
        let id = p.id.clone();
        let folder = t.folder.clone();
        let item = t.items[t.selected.unwrap()].clone();
        self.publish(
            move || create(&v, item, &folder, &p),
            move |b, result, cx| {
                let s = &mut b.session;
                match result {
                    Err(code) => {
                        let t = s.flow.templates.as_mut().unwrap();
                        t.uncertain = code == ErrorCode::PartialCompletion;
                        if code == ErrorCode::StaleRevision {
                            t.preview = None;
                        }
                        s.flow.message = Some(workflow::failure(code).into());
                    }
                    Ok(warning) => {
                        s.flow = Default::default();
                        s.workspace.replace_workflow(None);
                        s.notice = warning.or(Some("Note created."));
                        s.refresh.cancel();
                        s.refresh_again = false;
                        if s.query.is_empty()
                            && s.search.is_none()
                            && (s.tree.scope.is_empty()
                                || id.starts_with(&format!("{}/", s.tree.scope)))
                        {
                            s.focus = Some(b.focus.reader.clone());
                            s.filter.cancel();
                            b.depart(edit::Departure::Select(id), cx);
                        } else {
                            s.created = Some(id);
                            s.focus = Some(b.focus.notes.clone());
                        }
                        b.refresh(cx);
                    }
                }
            },
            cx,
        );
    }
}
