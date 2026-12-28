use super::*;
use crate::browser::visual::{
    Destination, Kind, Location, Prompt,
    document::{Model, Tool},
};
use pinstar_engine::data::CanvasNode;
mod stage;

fn bar() -> Div {
    div().flex().flex_wrap().items_center().gap_1()
}
fn stack() -> Div {
    div().flex().flex_col().min_w_0().gap_2()
}

impl Browser {
    pub(super) fn visual_view(&self, t: Theme, cx: &Context<Self>) -> Div {
        let v = self.visual();
        let loc = &v.loc;
        let kind = loc.kind;
        let busy = self.session.flow.job.task.is_some();
        let wide = t.size.width >= px(if kind == Kind::Bases { 600. } else { 740. });
        let height = (t.size.height - px(if wide { 184. } else { 230. })).max(px(180.));
        let mut content = stack();
        if let Some(form) = &v.form {
            content = content.child(form.caption.clone());
            if busy {
                return content;
            }
            if !matches!(form.prompt, Prompt::Delete) {
                content = content.child(self.input_box(&form.input, t, cx));
            }
            let apply = match form.prompt {
                Prompt::Create => "Create",
                Prompt::Delete => "Delete",
                Prompt::Property(_) => "Apply to note",
                _ => "Apply",
            };
            content =
                content.child(
                    bar()
                        .when(!v.blocked, |d| {
                            d.child(self.control(apply, t, cx, |b, cx| b.apply_visual(false, cx)))
                        })
                        .when(
                            matches!(form.prompt, Prompt::Property(_)) && !v.blocked,
                            |d| {
                                d.child(self.control("Clear property", t, cx, |b, cx| {
                                    b.apply_visual(true, cx)
                                }))
                            },
                        )
                        .child(self.control("Cancel", t, cx, Self::cancel_visual_form)),
                );
            if matches!(form.prompt, Prompt::File(_)) {
                let q = form.input.read(cx).content.to_lowercase();
                content = content
                    .child("Type a path or pick a matching note")
                    .children(
                        self.session
                            .catalog
                            .notes
                            .iter()
                            .filter(|n| n.id.to_lowercase().contains(&q))
                            .take(12)
                            .enumerate()
                            .map(|(i, n)| {
                                let path = n.id.clone();
                                self.keyed_control(
                                    format!("file-{i}").into(),
                                    path.clone().into(),
                                    t,
                                    cx,
                                    move |b, cx| {
                                        b.visual().input().update(cx, |field, cx| {
                                            *field = TextInput::filled("Note path", &path, cx);
                                            cx.notify();
                                        });
                                        b.apply_visual(false, cx);
                                    },
                                )
                            }),
                    );
            }
            return content;
        }
        if busy {
            return content;
        }
        let mut actions = bar()
            .bg(t.rail)
            .px_3()
            .py_1()
            .border_b_1()
            .border_color(t.edge)
            .child(self.control("Refresh", t, cx, |b, cx| {
                b.visual_depart(Destination::Load(b.visual().loc.clone()), cx)
            }));
        if loc.picker() {
            if !loc.folder.is_empty() {
                actions = actions.child(self.control("Whole vault", t, cx, move |b, cx| {
                    b.load_visual(Location::new(kind, String::new()), false, cx)
                }));
            }
            if kind.writable() {
                actions = actions.child(self.control(
                    if kind == Kind::Draw {
                        "New Drawing"
                    } else {
                        "New Canvas"
                    },
                    t,
                    cx,
                    Self::new_visual,
                ));
            }
        } else if kind != Kind::Graph {
            actions = actions.child(self.control("Files", t, cx, move |b, cx| {
                b.visual_depart(
                    Destination::Load(Location::new(kind, b.session.tree.scope.clone())),
                    cx,
                )
            }));
        }
        if let Some(doc) = &v.doc {
            actions = actions
                .when(v.dirty() && !v.blocked && !v.stale, |d| {
                    d.child(
                        self.control("Save", t, cx, Self::save_visual)
                            .bg(t.key)
                            .text_color(t.key_ink),
                    )
                })
                .when(!doc.undo.is_empty(), |d| {
                    d.child(self.control("Undo", t, cx, |b, cx| b.visual_history(false, cx)))
                })
                .when(!doc.redo.is_empty(), |d| {
                    d.child(self.control("Redo", t, cx, |b, cx| b.visual_history(true, cx)))
                })
                .when(v.conflict || v.blocked || (v.stale && v.dirty()), |d| {
                    d.child(self.control("Copy local JSON", t, cx, |b, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            b.visual().doc.as_ref().unwrap().current.encoded.clone(),
                        ))
                    }))
                });
        }
        let status = t
            .footer()
            .id("visual-status")
            .role(Role::Status)
            .child(
                div()
                    .text_color(if v.conflict {
                        t.warning
                    } else if v.dirty() {
                        t.accent
                    } else {
                        t.muted
                    })
                    .child(v.status()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(v.results.status.clone()),
            )
            .when(v.doc.is_some(), |d| {
                d.child(
                    div()
                        .flex_shrink_1()
                        .child("No crash recovery. Saving clears undo history."),
                )
            });
        content = content.child(actions);
        if let Some(base) = &v.results.base {
            content = content.child(bar().children(base.views.iter().enumerate().map(
                |(index, name)| {
                    let name = name.clone();
                    self.keyed_control(
                        format!("base-view-{index}").into(),
                        name.clone().into(),
                        t,
                        cx,
                        move |b, cx| {
                            let mut loc = b.visual().loc.clone();
                            loc.view = Some(name.clone());
                            b.load_visual(loc, false, cx);
                        },
                    )
                    .aria_selected(index == base.index)
                    .when(index == base.index, |d| d.bg(t.selected))
                },
            )));
        }
        let mut list = stack().flex_1().child(
            div()
                .flex()
                .m_2()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.input_box(&v.search, t, cx)),
                )
                .child(self.control("Find", t, cx, Self::find_visual)),
        );
        if let Some(base) = &v.results.base
            && base.table
        {
            list = list.child(
                div().flex().gap_2().px_2().py_1().bg(t.cap).children(
                    base.labels
                        .iter()
                        .map(|name| t.label(name).flex_1().min_w_0()),
                ),
            );
        }
        if v.shown.is_empty() {
            list = list.child(if loc.query.is_empty() {
                "No items to display"
            } else {
                "No matches"
            });
        } else {
            list = list.child(self.visual_list(t, cx).h(
                if v.doc.is_some() || kind == Kind::Graph {
                    px(159.)
                } else {
                    height.min(px(51. * v.shown.len() as f32)).min(if wide {
                        height
                    } else {
                        px(204.)
                    })
                },
            ));
        }
        let inspector = self.visual_inspector(t, cx);
        if v.doc.is_none() && kind != Kind::Graph {
            return content
                .child(if wide && v.selected().is_some() && !loc.picker() {
                    div().flex().gap_3().child(list).child(
                        inspector
                            .w(px(265.))
                            .p_3()
                            .bg(t.rail)
                            .border_l_1()
                            .border_color(t.edge),
                    )
                } else if loc.picker() {
                    list
                } else {
                    stack().child(list).child(inspector.p_3().bg(t.rail))
                })
                .child(status);
        }
        let mut tools = bar()
            .px_2()
            .child(self.control("Fit", t, cx, |b, _| {
                b.visual_mut().loc.camera = Default::default()
            }))
            .child(self.control("Zoom in", t, cx, |b, _| b.zoom_visual(1.25, None)))
            .child(self.control("Zoom out", t, cx, |b, _| b.zoom_visual(0.8, None)));
        for (label, tool) in [
            ("Select", Tool::Select),
            ("Pan", Tool::Pan),
            ("Pen", Tool::Pen),
            ("Rectangle", Tool::Rect),
            ("Line", Tool::Line),
        ] {
            if kind != Kind::Draw && !matches!(tool, Tool::Select | Tool::Pan) {
                continue;
            }
            tools = tools.child(
                self.control(label, t, cx, move |b, _| {
                    b.visual_mut().stop_gesture();
                    b.visual_mut().tool = tool;
                })
                .aria_selected(v.tool == tool)
                .when(v.tool == tool, |d| d.bg(t.selected)),
            );
        }
        if v.doc.is_some() && !v.stale && !v.blocked {
            tools = tools.child(self.control("Add text", t, cx, |b, cx| {
                b.visual_prompt(Prompt::AddText, "Text", "", cx)
            }));
            if kind == Kind::Canvas {
                tools = tools.child(self.control("Add note", t, cx, |b, cx| {
                    b.visual_prompt(Prompt::File(false), "Note path", "", cx)
                }));
            } else {
                let (r, g, blue) = v.ink;
                let hex = format!("#{r:02X}{g:02X}{blue:02X}");
                tools = tools.child(self.control(format!("Color {hex}"), t, cx, move |b, cx| {
                    b.visual_prompt(Prompt::Color, "New marks · #RRGGBB", &hex, cx)
                }));
                if matches!(v.tool, Tool::Pen | Tool::Rect | Tool::Line) {
                    tools = tools.child(self.control("Enter points", t, cx, |b, cx| {
                        b.visual_prompt(
                            Prompt::Points(b.visual().tool),
                            "World coordinates: x,y x,y …",
                            "",
                            cx,
                        )
                    }));
                }
            }
        }
        if !wide {
            tools = tools.child(self.control(
                if v.inspector {
                    "Show workspace"
                } else {
                    "Items and details"
                },
                t,
                cx,
                |b, _| b.visual_mut().inspector = !b.visual().inspector,
            ));
        }
        if v.tool == Tool::Pan {
            tools = tools.child("Arrow keys pan");
        }
        if v.connecting.is_some() {
            tools = tools.child("Select a destination node. Esc cancels.");
        }
        let side = stack()
            .bg(t.rail)
            .border_l_1()
            .border_color(t.edge)
            .child(list)
            .child(inspector.p_3());
        let stage = self.visual_stage(t, cx).h(height).flex_1().min_w_0();
        content
            .child(tools)
            .child(if wide {
                div().flex().gap_2().child(stage).child(side.w(px(265.)))
            } else if v.inspector {
                side
            } else {
                div().flex().child(stage)
            })
            .child(status)
    }

    fn visual_list(&self, t: Theme, cx: &Context<Self>) -> UniformList {
        let view = cx.entity();
        let state = self.visual();
        let frame = Arc::downgrade(&self.session.flow.frame);
        uniform_list("visual-items", state.shown.len(), move |range, _, cx| {
            let b = view.read(cx);
            let Some(v) = &b.session.flow.visual else {
                return vec![];
            };
            range
                .filter_map(|pos| {
                    let i = *v.shown.get(pos)?;
                    let row = v.rows().get(i)?;
                    let active = Some(&row.id) == v.loc.selection.as_ref();
                    let owner = view.clone();
                    let guard = frame.clone();
                    let mut line = div().w_full().flex().items_center().gap_2();
                    if v.results.base.as_ref().is_some_and(|b| b.table) {
                        line =
                            line.children(row.cells.iter().map(|value| {
                                div().flex_1().min_w_0().truncate().child(value.clone())
                            }));
                    } else {
                        line = line
                            .child(div().flex_1().min_w_0().truncate().child(row.label.clone()));
                    }
                    let detail = if !row.group.is_empty() {
                        row.group.clone()
                    } else if !row.cells.is_empty()
                        && !v.results.base.as_ref().is_some_and(|b| b.table)
                    {
                        row.cells.join("   ")
                    } else {
                        row.id.clone()
                    };
                    Some(
                        div()
                            .id(("visual-row", pos))
                            .w_full()
                            .role(Role::Button)
                            .aria_selected(active)
                            .aria_label(format!("{} {} {}", row.label, row.id, detail))
                            .cursor_pointer()
                            .px_2()
                            .h(px(51.))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .border_b_1()
                            .border_color(t.edge)
                            .when(active, |d| {
                                d.bg(t.selected)
                                    .text_color(t.accent)
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .hover(move |d| d.bg(t.cap))
                            .child(line)
                            .when(detail != row.label, |d| {
                                d.child(
                                    div().truncate().text_xs().text_color(t.muted).child(detail),
                                )
                            })
                            .on_click(move |_, _, cx| {
                                if guard.upgrade().is_some() {
                                    owner.update(cx, |b, cx| {
                                        if b.session.palette.is_none()
                                            && !b.session.flow.composing(cx)
                                        {
                                            b.select_visual(i, cx);
                                        }
                                    });
                                }
                            }),
                    )
                })
                .collect()
        })
        .track_scroll(&state.scroll)
        .w_full()
    }

    fn visual_inspector(&self, t: Theme, cx: &Context<Self>) -> Div {
        let v = self.visual();
        let Some(row) = v.selected() else {
            return stack();
        };
        let mut panel = stack().child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(row.id.clone()),
        );
        if let Some(id) = &row.target
            && !v.stale
        {
            let id = id.clone();
            panel = panel.child(self.control("Open note", t, cx, move |b, cx| {
                b.visual_depart(Destination::Note(id.clone()), cx)
            }));
        }
        if let Some(base) = &v.results.base {
            for (i, column) in base.columns.iter().enumerate() {
                panel = panel.child(format!("{}: {}", base.labels[i], row.cells[i]));
                if row.id.ends_with(".md")
                    && clin_core::bases::edits::property_key(column).is_ok()
                    && !v.stale
                {
                    let col = column.clone();
                    panel = panel.child(self.keyed_control(
                        format!("property-{i}").into(),
                        format!("Edit {column}").into(),
                        t,
                        cx,
                        move |b, cx| b.prepare_cell(col.clone(), cx),
                    ));
                }
            }
        }
        if let Some(map) = &v.results.map {
            let rows = v.rows();
            for &(a, b) in &map.edges {
                let (next, label) = if rows[a].id == row.id {
                    (b, "To")
                } else if rows[b].id == row.id {
                    (a, "From")
                } else {
                    continue;
                };
                panel = panel.child(self.keyed_control(
                    format!("edge-{a}-{b}").into(),
                    format!("{label}: {}", rows[next].id).into(),
                    t,
                    cx,
                    move |b, cx| {
                        b.select_visual(next, cx);
                        b.center_node(next);
                    },
                ));
            }
        }
        if let Some(doc) = &v.doc
            && !v.stale
            && !v.blocked
        {
            let mut buttons = bar();
            let mut edges = 0;
            let mut movable = true;
            if let Model::Canvas(board) = &doc.current.model {
                if let Some(node) = board.node(&row.id) {
                    edges = board
                        .edges
                        .iter()
                        .filter(|e| e.from_node == row.id || e.to_node == row.id)
                        .count();
                    let (width, height) = node.size();
                    let (x, y) = node.pos();
                    panel = panel.child(format!("{x:.1}, {y:.1} · {width:.1} × {height:.1}"));
                    if matches!(node, CanvasNode::Text(_)) && !node.text().contains(['\n', '\r']) {
                        let text = node.text().to_owned();
                        buttons = buttons.child(self.control("Edit text", t, cx, move |b, cx| {
                            b.visual_prompt(Prompt::Text, "Node text", &text, cx)
                        }));
                    } else if matches!(node, CanvasNode::File(_)) {
                        buttons = buttons.child(self.control("Change note", t, cx, |b, cx| {
                            b.visual_prompt(Prompt::File(true), "Note path", "", cx)
                        }));
                    }
                    buttons = buttons
                        .child(self.control("Resize", t, cx, move |b, cx| {
                            b.visual_prompt(
                                Prompt::Size,
                                "Width, height",
                                &format!("{width}, {height}"),
                                cx,
                            )
                        }))
                        .child(self.control("Connect", t, cx, |b, _| {
                            let v = b.visual_mut();
                            v.connecting = v.loc.selection.clone();
                            v.tool = Tool::Select;
                        }));
                } else if let Some(edge) = board.edge(&row.id) {
                    movable = false;
                    let label = edge.label.clone().unwrap_or_default();
                    panel = panel.child(format!("{} → {}", edge.from_node, edge.to_node));
                    buttons = buttons.child(self.control("Label", t, cx, move |b, cx| {
                        b.visual_prompt(Prompt::Text, "Connection label", &label, cx)
                    }));
                }
            }
            if movable {
                buttons = buttons.child(self.control("Move", t, cx, |b, cx| {
                    b.visual_prompt(Prompt::Move, "Move by x, y", "", cx)
                }));
            }
            panel = panel.child(buttons.child(self.control("Remove", t, cx, move |b, cx| {
                b.visual_prompt(
                    Prompt::Delete,
                    if edges == 0 {
                        "Delete selected item?".into()
                    } else {
                        format!("Delete node and {edges} attached edges?")
                    },
                    "",
                    cx,
                )
            })));
        }
        panel
    }
}
