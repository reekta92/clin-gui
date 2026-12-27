use super::*;
use crate::browser::workflow::Confirm;
use clin_core::config::{SortField, SortOrder, WeekStart};

impl Browser {
    pub(super) fn palette_view(
        &self,
        t: Theme,
        w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let p = self.session.palette.as_ref().unwrap();
        let view = cx.entity();
        let input = p.input.entity_id();
        let height = (w.viewport_size().height - px(150.)).clamp(px(68.), px(374.));
        let list = uniform_list("commands", p.rows.len(), move |range, _, cx| {
            let b = view.read(cx);
            let Some(p) = &b.session.palette else {
                return vec![];
            };
            range
                .filter_map(|i| {
                    let row = *p.rows.get(i)?;
                    let selected = p.cursor == i;
                    let v = view.clone();
                    Some(
                        div()
                            .id(row.id)
                            .role(Role::Button)
                            .aria_label(row.label)
                            .aria_selected(selected)
                            .w_full()
                            .h(px(34.))
                            .flex()
                            .items_center()
                            .px_3()
                            .gap_2()
                            .cursor_pointer()
                            .when(selected, |d| d.bg(t.selected).font_weight(FontWeight::BOLD))
                            .hover(move |d| d.bg(t.rail))
                            .child(div().flex_1().truncate().child(row.label))
                            .child(div().text_color(t.muted).child(row.key))
                            .on_click(move |_, w, cx| {
                                v.update(cx, |b, cx| {
                                    if b.session
                                        .palette
                                        .as_ref()
                                        .is_some_and(|p| p.input.entity_id() == input)
                                    {
                                        b.activate(row.id, w, cx)
                                    }
                                })
                            }),
                    )
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(&p.scroll)
        .h(height.min(px(34. * p.rows.len() as f32)));
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt_6()
            .px_3()
            .bg(black().opacity(0.35))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|b, _, w, cx| {
                    cx.stop_propagation();
                    b.dismiss_palette(w, cx)
                }),
            )
            .child(
                div()
                    .key_context("Palette")
                    .w_full()
                    .max_w(px(560.))
                    .h_auto()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .bg(t.paper)
                    .p_3()
                    .rounded_lg()
                    .shadow_lg()
                    .border_1()
                    .border_color(t.edge)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(div().font_weight(FontWeight::BOLD).child("Commands"))
                            .child(
                                div().truncate().text_color(t.muted).child(
                                    self.session
                                        .flow
                                        .calendar
                                        .as_ref()
                                        .map(|c| c.location.date.to_string())
                                        .or_else(|| self.session.selected.clone())
                                        .unwrap_or_default(),
                                ),
                            ),
                    )
                    .child(self.input_box(&p.input, t, cx))
                    .when(p.rows.is_empty(), |d| {
                        d.child(div().p_3().child("No matching commands"))
                    })
                    .when(!p.rows.is_empty(), |d| d.child(list))
                    .child(
                        div()
                            .text_color(t.muted)
                            .child("↑ ↓ Select     Enter Run     Esc Close"),
                    ),
            )
    }
    // Tab can reach a control outside the clipped form. Scroll once, not on wheel redraws.
    pub(super) fn follow(&self, focus: FocusHandle) -> Div {
        let flow = &self.session.flow;
        let scroll = flow.scroll.clone();
        let follow = flow.follow.clone();
        div().on_children_prepainted(move |children, w, _| {
            if !focus.is_focused(w) || !follow.replace(false) {
                return;
            }
            let Some(bounds) = children.first() else {
                return;
            };
            let viewport = scroll.bounds();
            let top = bounds.top() - px(24.);
            let bottom = bounds.bottom() + px(16.);
            let shift = if top < viewport.top() {
                viewport.top() - top
            } else if bottom > viewport.bottom() {
                viewport.bottom() - bottom
            } else {
                return;
            };
            scroll.set_offset(scroll.offset() + point(px(0.), shift));
            w.on_next_frame(|w, _| w.refresh());
        })
    }

    pub(super) fn input_box(&self, input: &Entity<TextInput>, t: Theme, cx: &App) -> Div {
        self.follow(input.focus_handle(cx))
            .bg(t.rail)
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(t.edge)
            .in_focus(move |d| d.border_color(t.accent))
            .child(input.clone())
    }
    pub(super) fn control(
        &self,
        label: impl Into<SharedString>,
        t: Theme,
        cx: &Context<Self>,
        click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let label = label.into();
        self.keyed_control(label.clone(), label, t, cx, click)
    }
    pub(super) fn control_focus(&self, key: SharedString, cx: &App) -> FocusHandle {
        self.session
            .flow
            .controls
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }
    pub(super) fn keyed_control(
        &self,
        key: SharedString,
        label: SharedString,
        t: Theme,
        cx: &Context<Self>,
        click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let focus = self.control_focus(key.clone(), cx);
        let frame = Arc::downgrade(&self.session.flow.frame);
        self.follow(focus.clone())
            .id(key)
            .role(Role::Button)
            .aria_label(label.clone())
            .track_focus(&focus)
            .cursor_pointer()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(t.edge)
            .text_color(t.accent)
            .font_weight(FontWeight::SEMIBOLD)
            .hover(move |d| d.bg(t.selected))
            .focus(move |d| d.border_color(t.accent))
            .on_click(cx.listener(move |b, _, w, cx| {
                if frame.upgrade().is_none()
                    || b.session.palette.is_some()
                    || b.session.flow.writing
                    || b.session.flow.composing(cx)
                {
                    return;
                }
                let focus = w.focused(cx);
                click(b, cx);
                if b.session.flow.confirm.is_some() {
                    b.session.flow.restore = focus
                }
                b.session.flow.frame = Arc::new(());
                cx.notify()
            }))
            .child(label)
    }

    pub(super) fn workflow_view(
        &self,
        t: Theme,
        w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let f = &self.session.flow;
        let title = if let Some(v) = &f.visual {
            v.loc.kind.title()
        } else if f.settings.is_some() {
            "Settings"
        } else if f.templates.is_some() {
            "New note from template"
        } else {
            "Calendar"
        };
        let mut content = div()
            .max_w(px(860.))
            .w_full()
            .mx_auto()
            .flex()
            .flex_col()
            .gap_3()
            .py_3();
        if f.writing {
            content = content.child(
                div()
                    .id("publishing")
                    .role(Role::Status)
                    .child("Working… Wait for completion before closing."),
            );
        } else if let Some(confirm) = f.confirm {
            let (prompt, action) = match confirm {
                Confirm::Visual => (
                    "Unsaved work will be lost if discarded.",
                    "Discard and continue",
                ),
                Confirm::Quit => ("Discard unsaved form changes and quit?", "Discard and quit"),
                Confirm::Leave => ("Discard unsaved form changes?", "Discard changes"),
                Confirm::Reload => (
                    "Discard changes and reload the shared profile?",
                    "Discard and reload",
                ),
                Confirm::DeleteSeries => (
                    "Delete the entire series? References in notes will remain.",
                    "Delete series",
                ),
                Confirm::SaveSeries => (
                    "Save changes to the whole series, including recurring dates?",
                    "Save entire series",
                ),
            };
            content = content.child(prompt).child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(self.control(
                        if confirm == Confirm::Visual {
                            "Stay"
                        } else if confirm == Confirm::DeleteSeries {
                            "Cancel"
                        } else {
                            "Keep editing"
                        },
                        t,
                        cx,
                        Self::keep_form,
                    ))
                    .when(
                        confirm == Confirm::Visual
                            && !self.visual().blocked
                            && !self.visual().stale,
                        |d| d.child(self.control("Save and continue", t, cx, Self::save_visual)),
                    )
                    .child(self.control(action, t, cx, Self::accept)),
            );
        } else {
            content = content
                .child(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap_2()
                        .child(self.flow_button(
                            if f.settings.is_some() && !self.session.settings_changed() {
                                "Done"
                            } else if f.settings.is_some() || f.templates.is_some() {
                                "Cancel"
                            } else {
                                "Back"
                            },
                            Command::Back,
                            t,
                            cx,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        )
                        .when(
                            f.visual.as_ref().is_some_and(|v| v.form.is_none())
                                || f.calendar.as_ref().is_some_and(|c| c.form.is_none()),
                            |d| d.child(self.flow_button("Commands", Command::Commands, t, cx)),
                        ),
                )
                .when_some(f.message.clone(), |d, m| {
                    d.child(
                        div()
                            .id("message")
                            .role(Role::Status)
                            .text_color(t.warning)
                            .child(m),
                    )
                })
                .when(f.job.task.is_some(), |d| {
                    d.child(
                        div()
                            .id("loading")
                            .role(Role::Status)
                            .text_color(t.muted)
                            .child("Loading…"),
                    )
                });
            content = if f.visual.is_some() {
                content.child(self.visual_view(t, cx).into_any_element())
            } else if f.settings.is_some() {
                content.child(self.settings_view(t, cx).into_any_element())
            } else if f.templates.is_some() {
                content.child(self.templates_view(t, cx).into_any_element())
            } else {
                content.child(self.calendar_view(t, w, cx).into_any_element())
            }
        }
        div()
            .key_context(if f.visual.is_some() {
                "Pane Visual"
            } else {
                "Pane"
            })
            .track_focus(&self.focus.workflow)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|b, _, w, cx| b.focus.workflow.focus(w, cx)),
            )
            .id("workflow")
            .track_scroll(&f.scroll)
            .overflow_y_scroll()
            .flex_1()
            .size_full()
            .min_h_0()
            .px_3()
            .border_1()
            .border_color(t.paper)
            .focus(move |d| d.border_color(t.accent))
            .child(content)
    }
    fn settings_view(&self, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        let s = &self.session;
        let config = s.flow.settings.as_ref().unwrap();
        let list = &config.list;
        let path = &s.vault.as_ref().unwrap().config_path;
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let values = [
            (
                "Sort notes by",
                match list.default_sort_field {
                    None => "Default (Title)",
                    Some(SortField::Title) => "Title",
                    Some(SortField::Modified) => "Modified",
                },
            ),
            (
                "Order",
                match list.default_sort_order {
                    None => "Default (Ascending)",
                    Some(SortOrder::Ascending) => "Ascending",
                    Some(SortOrder::Descending) => "Descending",
                },
            ),
            (
                "Pinned notes first",
                if list.pinned_on_top { "On" } else { "Off" },
            ),
            (
                "Wrap text in next editor",
                if config.editor.soft_wrap { "On" } else { "Off" },
            ),
            (
                "Week starts on",
                if list.week_start == WeekStart::Sunday {
                    "Sunday"
                } else {
                    "Monday"
                },
            ),
        ];
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_color(t.muted).child(format!(
                "{} profile · {file} · Shared with terminal Clin",
                if self.options.config.is_some() {
                    "Explicit"
                } else {
                    "Default"
                }
            )))
            .when(self.options.config.is_none(), |d| {
                d.child("Apply creates the default profile if missing.")
            })
            .children(values.into_iter().enumerate().map(|(i, (key, value))| {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pb_2()
                    .border_b_1()
                    .border_color(t.edge)
                    .child(div().flex_1().child(key))
                    .child(
                        self.keyed_control(key.into(), value.into(), t, cx, move |b, _| {
                            let config = b.session.flow.settings.as_mut().unwrap();
                            let list = &mut config.list;
                            match i {
                                0 => {
                                    list.default_sort_field = match list.default_sort_field {
                                        None => Some(SortField::Modified),
                                        Some(SortField::Modified) => Some(SortField::Title),
                                        _ => None,
                                    }
                                }
                                1 => {
                                    list.default_sort_order = match list.default_sort_order {
                                        None => Some(SortOrder::Descending),
                                        Some(SortOrder::Descending) => Some(SortOrder::Ascending),
                                        _ => None,
                                    }
                                }
                                2 => list.pinned_on_top = !list.pinned_on_top,
                                3 => config.editor.soft_wrap = !config.editor.soft_wrap,
                                _ => {
                                    list.week_start = if list.week_start == WeekStart::Monday {
                                        WeekStart::Sunday
                                    } else {
                                        WeekStart::Monday
                                    }
                                }
                            }
                        })
                        .aria_label(format!("{key}: {value}")),
                    )
            }))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .when(s.settings_changed() && !s.flow.reload_required, |d| {
                        d.child(
                            self.control("Apply", t, cx, |b, cx| b.profile(true, cx))
                                .bg(t.selected),
                        )
                    })
                    .child(self.control("Reload profile", t, cx, |b, cx| {
                        if b.session.settings_changed() {
                            b.confirm(Confirm::Reload, cx)
                        } else {
                            b.profile(false, cx)
                        }
                    })),
            )
    }

    fn templates_view(&self, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        let f = self.session.flow.templates.as_ref().unwrap();
        let folder = if f.folder.is_empty() {
            "Vault root"
        } else {
            &f.folder
        };
        let mut root = div().flex().flex_col().gap_3().child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(self.control(format!("Folder: {folder}"), t, cx, |b, _| {
                    let f = b.session.flow.templates.as_mut().unwrap();
                    f.folders = !f.folders;
                    f.page = 0;
                }))
                .child(self.control("Reload templates", t, cx, Self::scan_templates)),
        );
        if f.folders {
            let folders = &self.session.catalog.folders;
            root = root
                .child("Choose an existing folder")
                .children(
                    std::iter::once(String::new())
                        .chain(folders.iter().filter(|s| !s.is_empty()).cloned())
                        .skip(f.page * 12)
                        .take(12)
                        .map(|path| {
                            self.control(
                                if path.is_empty() {
                                    "Vault root".into()
                                } else {
                                    format!("Folder · {path}")
                                },
                                t,
                                cx,
                                move |b, _| {
                                    let flow = &mut b.session.flow;
                                    flow.job.cancel();
                                    let f = flow.templates.as_mut().unwrap();
                                    f.folder = path.clone();
                                    f.preview = None;
                                    f.folders = false;
                                    f.page = 0;
                                },
                            )
                        }),
                )
                .when(f.page > 0, |d| {
                    d.child(self.control("Previous folders", t, cx, |b, _| {
                        b.session.flow.templates.as_mut().unwrap().page -= 1
                    }))
                })
                .when((f.page + 1) * 12 <= folders.len(), |d| {
                    d.child(self.control("More folders", t, cx, |b, _| {
                        b.session.flow.templates.as_mut().unwrap().page += 1
                    }))
                });
            return root;
        }
        root = root
            .when(f.partial, |d| {
                d.child(
                    div()
                        .text_color(t.warning)
                        .child("Some templates could not be read."),
                )
            })
            .when(
                f.items.is_empty() && self.session.flow.job.task.is_none(),
                |d| d.child("No templates in this vault"),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .flex_wrap()
                    .children(f.items.iter().enumerate().map(|(i, item)| {
                        let selected = f.selected == Some(i);
                        self.control(
                            format!("{} · {}.toml", item.name, item.filename),
                            t,
                            cx,
                            move |b, cx| {
                                b.session.flow.templates.as_mut().unwrap().selected = Some(i);
                                b.template_preview(cx)
                            },
                        )
                        .aria_selected(selected)
                        .when(selected, |d| d.bg(t.selected))
                    })),
            );
        if f.selected.is_some() {
            root = root
                .child("Title override · Leave blank to use the template")
                .child(self.input_box(&f.title, t, cx))
                .child(self.control("Preview", t, cx, Self::template_preview));
            if let Some(p) = f.current(cx) {
                root = root
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{} · {}", p.title, p.id)),
                    )
                    .when_some(p.warning.clone(), |d, m| {
                        d.child(div().text_color(t.warning).child(m))
                    })
                    .when(p.source.len() > 8192, |d| {
                        d.child("Showing the first 8 KiB. Create writes the full source.")
                    })
                    .child(
                        div()
                            .bg(t.rail)
                            .p_3()
                            .font_family(t.fonts.mono)
                            .child(p.source[..p.source.floor_char_boundary(8192)].to_string()),
                    )
                    .when(!f.uncertain, |d| {
                        d.child(
                            self.control("Create note", t, cx, Self::create_template)
                                .bg(t.selected),
                        )
                    });
            }
        }
        root
    }
}
