//! Saved-state projections. All catalog, metadata and query work runs on a worker.
use super::Kind;
use crate::vault::Vault;
use anyhow::{Context, Result, ensure};
use clin_core::{
    bases::{edits, eval::Environment, format::BaseDocument, query::Query, value::Value},
    notes,
    storage::{documents::DocumentSnapshot, metadata::VaultMetadata},
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub type XY = (f64, f64);

#[derive(Default)]
pub struct Row {
    pub id: String,
    pub label: String,
    pub cells: Vec<String>,
    pub group: String,
    pub target: Option<String>,
}
impl Row {
    pub fn new(id: &str, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            ..Self::default()
        }
    }
}

pub struct Base {
    pub metadata: Arc<VaultMetadata>,
    pub views: Vec<String>,
    pub index: usize,
    pub columns: Vec<String>,
    pub labels: Vec<String>,
    pub table: bool,
}

#[derive(Default)]
pub struct Map {
    pub points: Vec<XY>,
    pub edges: Vec<(usize, usize)>,
}

#[derive(Default)]
pub struct Results {
    pub rows: Vec<Row>,
    pub status: String,
    pub base: Option<Base>,
    pub map: Option<Map>,
}

pub fn files(v: &Vault, kind: Kind, folder: &str, cancel: &AtomicBool) -> Result<Results> {
    let scan = v
        .storage
        .scan_catalog(false, &v.config.list.file_extensions)?;
    let mut rows = vec![];
    for entry in scan.files {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        let id = entry.id;
        if id.ends_with(kind.suffix())
            && (folder.is_empty() || id.strip_prefix(folder).is_some_and(|s| s.starts_with('/')))
            && v.config.features.file_view_enabled(&id)
            && v.storage.move_path(&id).is_ok()
        {
            rows.push(Row::new(&id, &id));
        }
    }
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    let status = format!(
        "{} files in {}{}",
        rows.len(),
        if folder.is_empty() { "vault" } else { folder },
        if scan.complete {
            ""
        } else {
            " · incomplete scan"
        }
    );
    Ok(Results {
        rows,
        status,
        ..Default::default()
    })
}

fn metadata_warning(metadata: &VaultMetadata) -> String {
    let count = metadata
        .files()
        .filter(|f| f.property_error().is_some())
        .count();
    if count == 0 {
        String::new()
    } else {
        format!(" · Incomplete metadata for {count} files")
    }
}

fn totals(values: &BTreeMap<String, Value>) -> String {
    values
        .iter()
        .map(|(k, v)| format!("{k}: {}", v.to_text().display()))
        .collect::<Vec<_>>()
        .join("   ")
}

pub fn base(
    v: &Vault,
    source: &DocumentSnapshot,
    view: Option<&str>,
    search: &str,
    cancel: &AtomicBool,
) -> Result<Results> {
    let doc = BaseDocument::parse(source.source())?;
    let (index, config) = doc.view(view)?;
    let metadata = Arc::new(v.storage.load_vault_metadata(cancel)?);
    let mut base = Base {
        metadata,
        views: doc.config.views.iter().map(|v| v.name.clone()).collect(),
        index,
        columns: vec![],
        labels: vec![],
        table: config.layout.name() == "table",
    };
    let layout = match config.layout.name() {
        "table" => "Table",
        "list" => "List",
        _ => "List preview",
    };
    let mut rows = vec![];
    let mut run = || -> Result<String> {
        ensure!(
            config.layout.supported(),
            "Unsupported view: {}. Choose another view.",
            config.layout.name()
        );
        let mut query = Query::compile(&doc, index)?;
        query.set_search(search)?;
        let result = query.execute(
            &base.metadata,
            &Environment {
                host: Some(source.id().into()),
                ..Default::default()
            },
            cancel,
        )?;
        base.columns = query.columns;
        base.labels = base
            .columns
            .iter()
            .map(|k| doc.config.labels.get(k).unwrap_or(k).clone())
            .collect();
        for group in &result.groups {
            let heading = if config.group_by.is_some() {
                format!(
                    "{}   {}",
                    group.value.to_text().display(),
                    totals(&group.summaries)
                )
            } else {
                String::new()
            };
            for i in &group.rows {
                let item = &result.rows[*i];
                let cells = base
                    .columns
                    .iter()
                    .map(|column| {
                        item.values
                            .get(column)
                            .map(|v| v.to_text().display())
                            .unwrap_or_default()
                    })
                    .collect();
                rows.push(Row {
                    id: item.id.clone(),
                    label: item.id.clone(),
                    cells,
                    group: heading.clone(),
                    target: notes::is_note(&item.id).then(|| item.id.clone()),
                });
            }
        }
        let mut status = format!(
            "{layout} · {} shown / {} matched   {}",
            rows.len(),
            result.matched,
            totals(&result.summaries)
        );
        if let Some(first) = result.diagnostics.first() {
            status.push_str(&format!(
                " · {} diagnostics. {first}",
                result.diagnostics.len()
            ));
        }
        Ok(status)
    };
    let mut status = run().unwrap_or_else(|e| format!("Query unavailable: {e}"));
    status.push_str(&metadata_warning(&base.metadata));
    Ok(Results {
        rows,
        status,
        base: Some(base),
        map: None,
    })
}

pub struct Cell {
    base: Arc<DocumentSnapshot>,
    metadata: Arc<VaultMetadata>,
    pub note: DocumentSnapshot,
    pub key: String,
    pub original: String,
    pub declared: String,
}
impl Cell {
    pub fn prepare(
        v: &Vault,
        base: Arc<DocumentSnapshot>,
        metadata: Arc<VaultMetadata>,
        id: &str,
        column: &str,
        cancel: &AtomicBool,
    ) -> Result<Self> {
        let key = edits::property_key(column)?.to_owned();
        let note = edits::prepare(&v.storage, &metadata, &[id.to_owned()], cancel)?.remove(0);
        v.storage
            .load_direct_document(id)?
            .check_revision(&note.revision())?;
        v.storage
            .load_direct_document(base.id())?
            .check_revision(&base.revision())?;
        let value = metadata
            .file(id)
            .context("Missing row")?
            .properties()?
            .get(key.as_str());
        ensure!(
            value.is_none_or(|v| !v.is_mapping() && !v.is_sequence()),
            "Compound properties are read-only"
        );
        let original = match value {
            Some(v) => match v.as_str() {
                Some(s) => s.to_owned(),
                None => serde_json::to_string(v)?,
            },
            None => String::new(),
        };
        ensure!(
            !original.contains(['\n', '\r']),
            "Multiline properties are read-only"
        );
        let declared = metadata
            .property_types
            .declared_type(&key)
            .unwrap_or("inferred")
            .to_owned();
        Ok(Self {
            base,
            metadata,
            note,
            key,
            original,
            declared,
        })
    }
    pub fn apply(&self, v: &Vault, input: Option<&str>) -> Result<()> {
        ensure!(Kind::Bases.enabled(v), "Bases disabled");
        let types = &self.metadata.property_types;
        let old = self
            .metadata
            .file(self.note.id())
            .context("Missing row")?
            .properties()?
            .get(self.key.as_str());
        let proposed = input
            .map(|s| edits::parse_input(types, &self.key, s, old))
            .transpose()?;
        ensure!(
            proposed
                .as_ref()
                .is_none_or(|v| !v.is_mapping() && !v.is_sequence()),
            "Enter one scalar value"
        );
        let writer = v.storage.saved_data_writer()?;
        v.storage
            .load_direct_document(self.base.id())?
            .check_revision(&self.base.revision())?;
        v.storage
            .load_direct_document(self.note.id())?
            .check_revision(&self.note.revision())?;
        ensure!(
            v.storage.load_property_types()?.declared_type(&self.key)
                == types.declared_type(&self.key),
            "Property type changed. Cancel and refresh."
        );
        if old != proposed.as_ref() {
            edits::commit_saved(
                &writer,
                vec![self.note.clone()],
                &[(self.key.clone(), proposed)],
                &AtomicBool::new(false),
            )?;
        }
        Ok(())
    }
}

pub fn graph(v: &Vault, cancel: &AtomicBool) -> Result<Results> {
    use graf_engine as graf;
    let metadata = v.storage.load_vault_metadata(cancel)?;
    let mut specs = vec![];
    let mut links = HashMap::new();
    let mut unresolved = 0;
    for file in metadata.files().filter(|f| notes::is_note(&f.id)) {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        if !v.storage.catalog_file_visible(&file.id, false, &[]) {
            continue;
        }
        let summary = v.storage.load_note_summary(&file.id)?;
        let mut ids = vec![];
        for link in file.links.iter().chain(&file.embeds) {
            if let Some(other) = metadata.resolve_link(&file.id, link) {
                if other.id != file.id {
                    ids.push(other.id.clone());
                }
            } else {
                unresolved += 1;
            }
        }
        ids.sort();
        ids.dedup();
        links.insert(file.id.clone(), ids);
        specs.push(graf::NodeSpec {
            id: file.id.clone(),
            title: summary.title,
            folder: file.folder.clone(),
            tags: file.tags.clone(),
            links: vec![],
        });
    }
    specs.sort_by(|a, b| a.id.cmp(&b.id));
    let cfg = &v.config.graf;
    let mut settings = graf::Settings {
        max_node: cfg.max_node,
        ..Default::default()
    };
    settings.filter.show_orphan = cfg.filter.show_orphan;
    settings
        .filter
        .exclude_tags
        .clone_from(&cfg.filter.exclude_tags);
    settings.physics.ideal_distance = cfg.physics.ideal_distance;
    ensure!(
        settings.physics.ideal_distance.is_finite() && settings.physics.ideal_distance > 0.,
        "Invalid Graph spacing"
    );
    let graph = graf::build_graph_resolved(&specs, &links, &settings)?;
    let count = graph.node_count();
    let mut sim = graf::create_simulation(graph, &settings);
    let ideal = settings.physics.ideal_distance;
    if count > graf::MAX_DYNAMIC_NODES {
        ensure!(
            graf::static_layout(&mut sim, ideal),
            "Static layout unavailable"
        );
    } else if count > 0 {
        let mut heat = 0.4;
        for _ in 0..32 {
            ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
            heat = graf::step(
                &mut sim,
                settings.physics.timestep as f32,
                ideal,
                heat,
                None,
                None,
                true,
            );
        }
    }
    let mut map = Map::default();
    let mut rows = vec![];
    let mut index = HashMap::new();
    for n in sim.get_graph().node_weights() {
        let id = &n.data.id;
        index.insert(id.as_str(), rows.len());
        ensure!(
            n.location.x.is_finite() && n.location.y.is_finite(),
            "Invalid Graph layout"
        );
        map.points.push((n.location.x.into(), n.location.y.into()));
        let mut row = Row::new(id, &n.data.title);
        row.target = Some(id.clone());
        rows.push(row);
    }
    for (i, row) in rows.iter().enumerate() {
        for target in &links[&row.id] {
            if let Some(&j) = index.get(target.as_str()) {
                map.edges.push((i, j));
            }
        }
    }
    Ok(Results {
        rows,
        status: format!(
            "{count} / {} notes · {} links · {unresolved} unresolved{}",
            specs.len(),
            map.edges.len(),
            metadata_warning(&metadata)
        ),
        map: Some(map),
        base: None,
    })
}
