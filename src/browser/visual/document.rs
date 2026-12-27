use super::{
    Kind,
    data::{Row, XY},
};
use crate::vault::Vault;
use anyhow::{Context, Result, bail, ensure};
use clin_core::{
    notes,
    storage::{Storage, documents::DocumentSnapshot, editing::Publication},
};
use draw_rs_engine::{DrawData, DrawElement, DrawItem, DrawItemId, Shape, Stroke, Text, geometry};
use pinstar_engine::data::*;
use std::sync::Arc;

pub type Ink = (u8, u8, u8);
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tool {
    #[default]
    Select,
    Pan,
    Pen,
    Rect,
    Line,
}

#[derive(Clone, PartialEq)]
pub enum Model {
    Canvas(CanvasData),
    Draw(DrawData),
}

pub enum Edit {
    AddText(String, XY),
    File(String, XY),
    Connect(String, String),
    Text(String),
    Move(XY),
    Size(XY),
    Delete,
    Paint(Tool, Vec<XY>),
}

pub struct Version {
    pub model: Model,
    pub rows: Vec<Row>,
    pub encoded: String,
    pub selected: Option<String>,
}

pub struct Document {
    pub saved: Arc<Version>,
    pub current: Arc<Version>,
    pub undo: Vec<Arc<Version>>,
    pub redo: Vec<Arc<Version>>,
}
impl Document {
    pub fn new(version: Arc<Version>) -> Self {
        Self {
            saved: version.clone(),
            current: version,
            undo: vec![],
            redo: vec![],
        }
    }
    pub fn dirty(&self) -> bool {
        !Arc::ptr_eq(&self.current, &self.saved)
    }
    pub fn push(&mut self, version: Arc<Version>) {
        self.redo.clear();
        self.undo
            .push(std::mem::replace(&mut self.current, version));
        while self.undo.len() > 40
            || self.undo.iter().map(|v| v.encoded.len()).sum::<usize>() > 32 * 1024 * 1024
        {
            self.undo.remove(0);
        }
    }
    pub fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(next) = from.pop() {
            to.push(std::mem::replace(&mut self.current, next));
        }
    }
}

fn relative(host: &str, id: &str) -> String {
    let mut folder = host.split('/').collect::<Vec<_>>();
    folder.pop();
    let parts = id.split('/').collect::<Vec<_>>();
    let common = folder
        .iter()
        .zip(&parts)
        .take_while(|(a, b)| a == b)
        .count();
    format!(
        "{}{}",
        "../".repeat(folder.len() - common),
        parts[common..].join("/")
    )
}

fn reference(storage: &Storage, path: &str, file: &str) -> Result<Option<String>> {
    Ok(storage
        .canvas_reference(path, file)?
        .filter(|id| notes::is_note(id) && storage.catalog_file_visible(id, false, &[])))
}

impl Version {
    pub fn open(v: &Vault, kind: Kind, source: &DocumentSnapshot) -> Result<Arc<Self>> {
        let model = match (kind, source.exists()) {
            (Kind::Canvas, true) => Model::Canvas(pinstar_engine::decode(source.source())?),
            (Kind::Canvas, false) => Model::Canvas(CanvasData {
                nodes: vec![],
                edges: vec![],
                orientation: Default::default(),
            }),
            (Kind::Draw, true) => {
                Model::Draw(draw_rs_engine::decode_v2(source.source()).map_err(anyhow::Error::msg)?)
            }
            (Kind::Draw, false) => Model::Draw(DrawData::default()),
            _ => bail!("Not a visual document"),
        };
        Self::build(v, source, model, None)
    }
    fn build(
        v: &Vault,
        source: &DocumentSnapshot,
        model: Model,
        selected: Option<String>,
    ) -> Result<Arc<Self>> {
        let mut rows = vec![];
        let encoded = match &model {
            Model::Canvas(board) => {
                for node in &board.nodes {
                    let mut row = Row::new(node.id(), node.text());
                    match node {
                        CanvasNode::File(n) => {
                            row.target = reference(&v.storage, source.id(), &n.file)?;
                            if row.target.is_none() {
                                row.label = format!("Missing or unavailable: {}", n.file);
                            }
                        }
                        CanvasNode::Group(_) => row.label = format!("Group: {}", row.label),
                        CanvasNode::Link(_) => row.label = format!("Link: {}", row.label),
                        _ => {}
                    }
                    rows.push(row);
                }
                let nodes: std::collections::HashSet<_> =
                    board.nodes.iter().map(CanvasNode::id).collect();
                for e in &board.edges {
                    ensure!(!nodes.contains(e.id.as_str()), "Duplicate object ID");
                    rows.push(Row::new(
                        &e.id,
                        format!("Edge: {}", e.label.as_deref().unwrap_or("unlabelled")),
                    ));
                }
                pinstar_engine::encode(board, source.source())?
            }
            Model::Draw(data) => {
                for item in &data.elements {
                    let label = match &item.element {
                        DrawElement::Stroke(_) => "Stroke",
                        DrawElement::Text(t) => &t.content,
                        DrawElement::Shape(s) => match s {
                            Shape::Line { .. } => "Line",
                            Shape::Rect { .. } => "Rectangle",
                            Shape::Ellipse { .. } => "Ellipse",
                            Shape::Diamond { .. } => "Diamond",
                            Shape::Arrow { .. } => "Arrow",
                        },
                    };
                    if let Some(b) = geometry::transformed_bounds(item) {
                        ensure!(
                            b.corners()
                                .iter()
                                .all(|(x, y)| x.is_finite() && y.is_finite()),
                            "Invalid drawing bounds"
                        );
                    }
                    rows.push(Row::new(item.id.as_str(), label));
                }
                serde_json::to_string_pretty(data)?
            }
        };
        ensure!(
            encoded.len() <= 16 * 1024 * 1024,
            "Document exceeds 16 MiB when saved"
        );
        Ok(Arc::new(Self {
            model,
            rows,
            encoded,
            selected,
        }))
    }
    pub fn publish(&self, v: &Vault, kind: Kind, source: &DocumentSnapshot) -> Result<Publication> {
        ensure!(
            kind.enabled(v)
                && source.id().ends_with(kind.suffix())
                && v.config.features.file_view_enabled(source.id()),
            "Unavailable destination"
        );
        let writer = v.storage.saved_data_writer()?;
        if let Model::Canvas(board) = &self.model {
            for node in &board.nodes {
                if let CanvasNode::File(n) = node {
                    v.storage.canvas_reference(source.id(), &n.file)?;
                }
            }
        }
        writer.publish_visual(source, &self.encoded)
    }
    pub fn edit(
        &self,
        v: &Vault,
        source: &DocumentSnapshot,
        selected: &str,
        change: Edit,
        color: Ink,
    ) -> Result<Arc<Self>> {
        let mut model = self.model.clone();
        let mut pick = Some(selected.to_owned());
        match &mut model {
            Model::Canvas(b) => {
                let new_id = || uuid::Uuid::new_v4().simple().to_string();
                match change {
                    Edit::AddText(text, (x, y)) => {
                        let id = new_id();
                        pick = Some(id.clone());
                        b.add_node(CanvasNode::Text(TextNode {
                            id,
                            x,
                            y,
                            width: 170.,
                            height: 74.,
                            text,
                            title: None,
                            color: None,
                            shape: Default::default(),
                        }))?;
                    }
                    Edit::File(path, (x, y)) => {
                        let file = relative(source.id(), &path);
                        ensure!(
                            reference(&v.storage, source.id(), &file)?.as_ref() == Some(&path),
                            "Note unavailable"
                        );
                        if let Some(CanvasNode::File(mut n)) = b.node(selected).cloned() {
                            n.file = file;
                            n.subpath = None;
                            b.update_node(selected, CanvasNode::File(n))?;
                        } else {
                            let id = new_id();
                            pick = Some(id.clone());
                            b.add_node(CanvasNode::File(FileNode {
                                id,
                                x,
                                y,
                                width: 190.,
                                height: 76.,
                                file,
                                subpath: None,
                                title: None,
                                color: None,
                            }))?;
                        }
                    }
                    Edit::Connect(to, label) => {
                        ensure!(selected != to, "Choose another node");
                        let id = new_id();
                        pick = Some(id.clone());
                        b.add_edge(CanvasEdge {
                            id,
                            from_node: selected.into(),
                            to_node: to,
                            from_side: None,
                            to_side: None,
                            label: (!label.is_empty()).then_some(label),
                            color: None,
                            style: Default::default(),
                        })?;
                    }
                    Edit::Delete => {
                        if b.edge(selected).is_some() {
                            b.delete_edge(selected)?;
                        } else {
                            b.delete_node(selected, true)?;
                        }
                        pick = None;
                    }
                    Edit::Text(label) if b.edge(selected).is_some() => {
                        let mut edge = b.edge(selected).unwrap().clone();
                        edge.label = (!label.is_empty()).then_some(label);
                        b.update_edge(selected, edge)?;
                    }
                    change => {
                        let mut n = b.node(selected).context("Select a node")?.clone();
                        match change {
                            Edit::Move((dx, dy)) => {
                                let (x, y) = n.pos();
                                n.set_pos(x + dx, y + dy);
                            }
                            Edit::Size((w, h)) => match &mut n {
                                CanvasNode::Text(n) => (n.width, n.height) = (w, h),
                                CanvasNode::File(n) => (n.width, n.height) = (w, h),
                                CanvasNode::Group(n) => (n.width, n.height) = (w, h),
                                CanvasNode::Link(n) => (n.width, n.height) = (w, h),
                            },
                            Edit::Text(text) if matches!(n, CanvasNode::Text(_)) => {
                                n.set_text(text)
                            }
                            _ => bail!("Not editable"),
                        }
                        b.update_node(selected, n)?;
                    }
                }
            }
            Model::Draw(data) => {
                let id = DrawItemId(selected.into());
                let element = match change {
                    Edit::Delete => {
                        data.delete_item(&id).map_err(anyhow::Error::msg)?;
                        pick = None;
                        None
                    }
                    Edit::Move((x, y)) => {
                        let mut t = data.item(&id).context("Select an item")?.transform;
                        t.translate_x += x;
                        t.translate_y += y;
                        data.transform_item(&id, t).map_err(anyhow::Error::msg)?;
                        None
                    }
                    Edit::AddText(content, (x, y)) => Some(DrawElement::Text(Text {
                        x,
                        y,
                        content,
                        color,
                    })),
                    Edit::Paint(tool, points) => {
                        ensure!(
                            (2..=16384).contains(&points.len()),
                            "Enter 2 to 16,384 points"
                        );
                        let (x, y) = points[0];
                        let (x2, y2) = *points.last().unwrap();
                        Some(match tool {
                            Tool::Pen => DrawElement::Stroke(Stroke { points, color }),
                            Tool::Rect => {
                                ensure!(x != x2 && y != y2, "Rectangle needs two distinct corners");
                                DrawElement::Shape(Shape::Rect {
                                    x,
                                    y,
                                    width: x2 - x,
                                    height: y2 - y,
                                    color,
                                })
                            }
                            Tool::Line => DrawElement::Shape(Shape::Line {
                                x1: x,
                                y1: y,
                                x2,
                                y2,
                                color,
                            }),
                            _ => bail!("Select a drawing tool"),
                        })
                    }
                    _ => bail!("Not a drawing edit"),
                };
                if let Some(el) = element {
                    let item = DrawItem::new(el);
                    pick = Some(item.id.to_string());
                    data.add_item(item).map_err(anyhow::Error::msg)?;
                }
            }
        }
        Self::build(v, source, model, pick)
    }
}
