use super::*;
use crate::browser::edit::{Departure, Problem};
use clin_core::storage::document_recovery::{Decision, ReviewStatus};

impl Browser {
    pub(super) fn edit_command(
        &mut self,
        action: Command,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use Command::*;
        let s = &mut self.session;
        if s.resolving {
            return !matches!(action, Next | Prev);
        }
        if let Some(review) = &mut s.review {
            let index = review.index;
            let count = review.record.count;
            match action {
                Escape | Cancel => {
                    s.review = None;
                    s.workspace.sync_recovery(s.disk.is_some());
                    self.focus.open.focus(w, cx);
                }
                MoreRecords => self.review((index + 1) % count, cx),
                Apply => self.resolve(Decision::Apply, cx),
                Clean => self.resolve(Decision::Cleanup, cx),
                Discard => self.resolve(Decision::Discard, cx),
                CopyLocal => {
                    let text = review.record.title().map_or_else(
                        || review.record.local().to_owned(),
                        |title| format!("{title}\n{}", review.record.local()),
                    );
                    cx.write_to_clipboard(ClipboardItem::new_string(text))
                }
                Disk => review.disk = !review.disk,
                Next | Prev | Enter | Quit => return false,
                _ => {}
            }
            cx.notify();
            return true;
        }
        if s.disk.is_some() {
            if matches!(action, Escape | Cancel | Disk) {
                s.disk = None;
                s.workspace.sync_recovery(s.review.is_some());
                cx.notify();
            }
            return !matches!(action, Next | Prev | Enter);
        }
        for field in [
            s.find.as_ref().map(|f| &f.input),
            s.search.as_ref().map(|f| &f.input),
        ]
        .into_iter()
        .flatten()
        {
            if field.focus_handle(cx).is_focused(w) && field.read(cx).marked_range.is_some() {
                if action == Escape {
                    field.update(cx, |field, cx| field.escape(w, cx));
                }
                return true;
            }
        }
        if let Some(e) = &s.edit
            && e.composing(cx)
            && action == Escape
        {
            for field in [&e.title, &e.body] {
                if field.read(cx).buffer.composing() {
                    field.update(cx, |field, cx| field.cancel(w, cx));
                }
            }
            return true;
        }
        match action {
            Dismiss => s.notice = None,
            Cancel | Escape if s.disclosure.is_some() => s.disclosure = None,
            Edit => {
                if let Some((id, rev)) = s.disclosure.take() {
                    if s.selected.as_ref() != Some(&id)
                        || s.edit
                            .as_ref()
                            .map(|e| &e.revision)
                            .or_else(|| s.preview.as_ref().map(|p| &p.revision))
                            != Some(&rev)
                    {
                        return true;
                    }
                    s.consent = true;
                }
                self.open_editor(None, cx);
            }
            Review => self.review(0, cx),
            Search => self.search(w, cx),
            Enter
                if s.search
                    .as_ref()
                    .is_some_and(|f| f.input.focus_handle(cx).is_focused(w)) =>
            {
                self.focus.notes.focus(w, cx)
            }
            CloseSearch | Escape
                if s.search.is_some()
                    && (action == CloseSearch
                        || self.focus.notes.is_focused(w)
                        || s.search
                            .as_ref()
                            .unwrap()
                            .input
                            .focus_handle(cx)
                            .is_focused(w)) =>
            {
                s.cancel_jump();
                s.search = None;
                if s.workspace.maximized == Some(Widget::Notes) {
                    s.workspace.maximized = None;
                }
                if let Some(e) = &s.edit {
                    s.reading = true;
                    e.body.focus_handle(cx).focus(w, cx);
                } else {
                    self.focus.notes.focus(w, cx);
                    self.filter(cx);
                }
            }
            Save => self.request_save(false, cx),
            Bypass
                if s.edit
                    .as_ref()
                    .is_some_and(|e| e.problem == Some(Problem::Draft)) =>
            {
                self.request_save(true, cx)
            }
            Done if s.edit.is_some() => self.depart(Departure::Done, cx),
            Back if s.edit.is_some() => self.depart(Departure::Back, cx),
            Headings if s.edit.is_some() => {}
            Filter if s.edit.is_some() => self.find(w, cx),
            Enter
                if s.find
                    .as_ref()
                    .is_some_and(|f| f.input.focus_handle(cx).is_focused(w)) =>
            {
                self.step_find(false, cx)
            }
            NextMatch | PreviousMatch => self.step_find(action == PreviousMatch, cx),
            Discard => self.discard(cx),
            Disk if s.edit.is_some() => self.check_disk(true, cx),
            CopyLocal if s.edit.is_some() => {
                let e = s.edit.as_ref().unwrap();
                if !e.composing(cx) {
                    cx.write_to_clipboard(ClipboardItem::new_string(format!(
                        "{}\n{}",
                        e.title.read(cx).buffer.text,
                        e.body.read(cx).buffer.text
                    )));
                    s.notice = Some("Copied title and body.");
                }
            }
            Cancel | Escape | CloseFind if s.edit.is_some() => {
                let e = s.edit.as_mut().unwrap();
                if e.discard || e.departure.is_some() {
                    e.discard = false;
                    e.departure = None;
                } else if s.find.is_some() {
                    s.find = None;
                } else if self.input.focus_handle(cx).is_focused(w) {
                    return false;
                }
                s.reading = true;
                e.body.focus_handle(cx).focus(w, cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(super) fn editor_view(
        &self,
        t: Theme,
        _w: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let s = &self.session;
        let e = s.edit.as_ref().unwrap();
        let problem = e.problem;
        let rejected = e.body.read(cx).buffer.rejected || e.title.read(cx).buffer.rejected;
        let body = e.body.read(cx);
        let roomy = t.size.width >= px(760.);
        let condensed = t.size.height < px(400.) || problem.is_some();
        let gutter = if roomy { 48. } else { 38. };
        let saved = problem.is_none() && !e.dirty && !e.readonly && !e.busy();
        div()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .when_some(e.warning, |d, text| {
                d.child(div().px_3().text_color(t.warning).child(text))
            })
            .when(rejected, |d| {
                d.child(
                    div()
                        .px_3()
                        .text_color(t.warning)
                        .child("Change rejected. Limit: 1 MiB, 8 KiB per line, one title line."),
                )
            })
            .when(e.composing(cx) && e.departure.is_some(), |d| {
                d.child("Finish composition or press Esc to cancel it.")
            })
            .when_some(problem, |d, p| {
                d.child(
                    div()
                        .bg(t.rail)
                        .px_3()
                        .py_1()
                        .child(div().text_color(t.warning).child(if e.discard {
                            "Discard local changes? Already saved edits remain on disk."
                        } else {
                            p.message()
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .child(self.button("Review disk", Command::Disk, t, cx))
                                .child(self.button("Copy changes", Command::CopyLocal, t, cx))
                                .when(p == Problem::Draft, |d| {
                                    d.child(self.button(
                                        "Save without draft",
                                        Command::Bypass,
                                        t,
                                        cx,
                                    ))
                                })
                                .when(!e.busy(), |d| {
                                    d.child(self.button(
                                        if e.discard {
                                            "Confirm discard"
                                        } else {
                                            "Discard"
                                        },
                                        Command::Discard,
                                        t,
                                        cx,
                                    ))
                                })
                                .child(self.button("Keep editing", Command::Cancel, t, cx)),
                        ),
                )
            })
            .when_some(s.find.as_ref(), |d, f| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .px_2()
                        .bg(t.rail)
                        .child(div().flex_1().min_w_0().child(f.input.clone()))
                        .child(format!(
                            "{}/{} lines",
                            usize::from(!f.lines.is_empty()) + f.cursor,
                            f.lines.len()
                        ))
                        .child(self.button("Prev", Command::PreviousMatch, t, cx))
                        .child(self.button("Next", Command::NextMatch, t, cx))
                        .child(self.button("Close", Command::CloseFind, t, cx)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .mx_auto()
                    .w_full()
                    .max_w(px(680. + gutter * 2.))
                    .pt(px(if condensed {
                        8.
                    } else if roomy {
                        28.
                    } else {
                        19.
                    }))
                    .child(
                        div()
                            .mx(px(gutter))
                            .h(px(if condensed { 32. } else { 38. }))
                            .flex_none()
                            .text_size(px(if condensed {
                                23.
                            } else if roomy {
                                30.
                            } else {
                                26.
                            }))
                            .line_height(px(if condensed { 32. } else { 38. }))
                            .font_weight(FontWeight::BOLD)
                            .child(e.title.clone()),
                    )
                    .child(
                        div()
                            .mt(px(if condensed { 8. } else { 17. }))
                            .mr(px(gutter))
                            .flex_1()
                            .min_h_0()
                            .font_family(t.fonts.mono)
                            .text_size(px(if roomy { 15. } else { 14. }))
                            .line_height(px(24.))
                            .child(e.body.clone()),
                    ),
            )
            .child(
                t.footer()
                    .id("status")
                    .role(Role::Status)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_color(if problem.is_some() {
                                t.warning
                            } else if saved {
                                t.good
                            } else if e.readonly {
                                t.muted
                            } else {
                                t.accent
                            })
                            .child(
                                if saved {
                                    Icon::Saved
                                } else if e.readonly {
                                    Icon::Lock
                                } else {
                                    Icon::Edit
                                }
                                .draw(if saved {
                                    t.good
                                } else {
                                    t.muted
                                }),
                            )
                            .child(e.status()),
                    )
                    .child(div().flex_1())
                    .when(t.size.width > px(230.), |d| {
                        d.child(format!(
                            "Ln {}, Col {}",
                            body.current_line(),
                            body.current_column()
                        ))
                    })
                    .when(t.size.width >= px(395.), |d| {
                        d.child(div().ml_2().child(
                            if s.selected.as_deref().is_some_and(|x| x.ends_with(".md")) {
                                "Markdown"
                            } else {
                                "Plain text"
                            },
                        ))
                    }),
            )
    }

    fn search_status(&self) -> String {
        let s = &self.session;
        let search = s.search.as_ref().unwrap();
        let mut status = format!("Saved text · {}", search.status);
        if search.errors > 0 {
            status.push_str(&format!(" · {} failed", search.errors));
        }
        if search.truncated {
            status.push_str(" · limited");
        }
        status.push_str("    ");
        status.push_str(if s.tree.scope.is_empty() {
            "All notes"
        } else {
            &s.tree.scope
        });
        if !s.query.is_empty() {
            status.push_str(&format!(" · Filter: {}", s.query));
        }
        status
    }

    pub(super) fn search_bar(&self, t: Theme) -> Div {
        let s = &self.session;
        let search = s.search.as_ref().unwrap();
        let status = self.search_status();
        let narrow = t.size.width < px(560.);
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_3()
            .when(narrow, |d| d.flex_none().px_2().py_1().bg(t.rail))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w_0()
                    .when(!narrow, |d| d.max_w(px(250.)))
                    .bg(t.paper)
                    .h(px(31.))
                    .px_2()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(t.rule)
                    .in_focus(move |d| d.border_color(t.accent))
                    .child(Icon::Search.draw(t.accent))
                    .child(div().flex_1().min_w_0().child(search.input.clone())),
            )
            .when(!narrow, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(t.muted)
                        .child(Icon::Lock.draw(t.muted).size(px(14.)))
                        .child(div().truncate().child(status)),
                )
            })
    }

    pub(super) fn search_results(&self, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        let search = self.session.search.as_ref().unwrap();
        let owner = cx.entity();
        let narrow = t.size.width < px(560.);
        let cell = move |width: f32| {
            div()
                .flex_none()
                .w(relative(width))
                .px_3()
                .h_full()
                .flex()
                .items_center()
                .border_r_1()
                .border_color(t.edge)
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .when(narrow, |d| {
                d.child(self.search_bar(t)).child(
                    div()
                        .text_xs()
                        .text_color(t.muted)
                        .px_3()
                        .py_1()
                        .truncate()
                        .child(self.search_status()),
                )
            })
            .when(!narrow, |d| {
                d.child(
                    div()
                        .h(px(29.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .bg(t.cap)
                        .child(cell(0.24).child(t.label("Note")))
                        .child(cell(0.09).justify_center().child(t.label("Line")))
                        .child(t.label("Saved text").ml_3()),
                )
            })
            .child(
                t.pane(&self.focus.notes)
                    .border_color(t.canvas)
                    .flex_1()
                    .id("saved-hits")
                    .role(Role::ListBox)
                    .aria_label("Saved body matches")
                    .child(
                        uniform_list("saved-lines", search.hits.len(), move |range, _, cx| {
                            let Some(search) = owner.read(cx).session.search.as_ref() else {
                                return vec![];
                            };
                            range
                                .filter_map(|i| {
                                    let hit = search.hits.get(i)?;
                                    let handle = owner.clone();
                                    let token = search.generation.clone();
                                    let generation =
                                        token.load(std::sync::atomic::Ordering::SeqCst);
                                    let chosen = i == search.cursor;
                                    let tone = if chosen { t.accent } else { t.muted };
                                    let query = search.query.trim().to_ascii_lowercase();
                                    let spans = hit
                                        .snippet
                                        .to_ascii_lowercase()
                                        .match_indices(&query)
                                        .map(|(i, part)| {
                                            (
                                                i..i + part.len(),
                                                HighlightStyle {
                                                    color: Some(if chosen {
                                                        t.key_ink
                                                    } else {
                                                        t.accent
                                                    }),
                                                    background_color: Some(if chosen {
                                                        t.key
                                                    } else {
                                                        t.selected
                                                    }),
                                                    font_weight: Some(FontWeight::SEMIBOLD),
                                                    ..Default::default()
                                                },
                                            )
                                        })
                                        .collect::<Vec<_>>();
                                    let snippet =
                                        StyledText::new(hit.snippet.clone()).with_highlights(spans);
                                    let name = div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_ellipsis_middle()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(tone)
                                        .child(hit.id.clone());
                                    let line = div()
                                        .text_xs()
                                        .text_color(tone)
                                        .font_family(t.fonts.mono)
                                        .child(if narrow {
                                            format!("Line {}", hit.line)
                                        } else {
                                            hit.line.to_string()
                                        });
                                    Some(
                                        div()
                                            .id(i)
                                            .debug_selector(move || format!("saved-line-{i}"))
                                            .h(px(if narrow { 64. } else { 32. }))
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .border_b_1()
                                            .border_color(t.edge)
                                            .cursor_pointer()
                                            .role(Role::ListBoxOption)
                                            .aria_label(format!(
                                                "{}, {} line {}: {}",
                                                hit.title, hit.id, hit.line, hit.snippet
                                            ))
                                            .aria_selected(chosen)
                                            .when(chosen, |d| {
                                                d.bg(t.selected).aria_active_descendant()
                                            })
                                            .hover(move |d| d.bg(t.cap))
                                            .when(narrow, |d| d.flex_col().justify_center().gap_1())
                                            .children(if narrow {
                                                vec![
                                                    div()
                                                        .flex()
                                                        .w_full()
                                                        .items_center()
                                                        .px_3()
                                                        .gap_1()
                                                        .child(name)
                                                        .child(line),
                                                ]
                                            } else {
                                                vec![
                                                    cell(0.24).child(name),
                                                    cell(0.09).justify_center().child(line),
                                                ]
                                            })
                                            .child(
                                                div()
                                                    .w_full()
                                                    .min_w_0()
                                                    .px_3()
                                                    .text_size(px(14.))
                                                    .truncate()
                                                    .child(snippet),
                                            )
                                            .on_click(move |_, _, cx| {
                                                if token.load(std::sync::atomic::Ordering::SeqCst)
                                                    == generation
                                                {
                                                    handle
                                                        .update(cx, |b, cx| b.activate_hit(i, cx));
                                                }
                                            }),
                                    )
                                })
                                .collect()
                        })
                        .track_scroll(&search.scroll)
                        .flex_1()
                        .w_full(),
                    ),
            )
    }

    pub(super) fn recovery_view(&self, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        use Command::*;
        let s = &self.session;
        let mut pane = t
            .pane(&self.focus.recovery)
            .flex_1()
            .size_full()
            .p_3()
            .gap_2()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|b, _, w, cx| b.focus.recovery.focus(w, cx)),
            );
        let wide = t.size.width >= px(750.);
        let source = |label: &'static str, text: &str| {
            let end = text.floor_char_boundary(32768);
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .border_1()
                .border_color(t.edge)
                .child(
                    div()
                        .bg(t.rail)
                        .px_3()
                        .py_2()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(label),
                )
                .when(end < text.len(), |d| {
                    d.child(
                        div()
                            .px_3()
                            .text_color(t.warning)
                            .child("Showing first 32 KiB."),
                    )
                })
                .child(
                    div()
                        .id(label)
                        .flex_1()
                        .overflow_y_scroll()
                        .p_3()
                        .font_family(t.fonts.mono)
                        .line_height(px(22.))
                        .child(text[..end].to_owned()),
                )
        };
        let mut columns = div()
            .flex()
            .flex_1()
            .min_h_0()
            .when(!wide, |d| d.flex_col());
        if let Some(r) = &s.review {
            let record = &r.record;
            let status = record.status();
            let message = match status {
                ReviewStatus::Ready => "Apply replaces the saved note with this draft.",
                ReviewStatus::Conflict => {
                    "Disk differs, is missing or requires maintenance. Copy local work or retain this record."
                }
                ReviewStatus::Published => {
                    "Disk already matches. Clean up this record without rewriting the note."
                }
                ReviewStatus::Editor => {
                    "Unfinished editor input. Copy the body or use terminal repair. Record retained."
                }
                ReviewStatus::Unsupported => {
                    "Unsupported recovery data retained. Use Clin maintenance or terminal repair."
                }
            };
            if r.confirm {
                return pane.justify_center().items_center().bg(t.canvas).child(
                    div().w_full().max_w(px(555.)).p_4().rounded_lg().bg(t.panel).border_1().border_color(t.rule)
                        .child(div().text_lg().font_weight(FontWeight::BOLD).child("Discard this recovery record?"))
                        .child(div().py_3().child(format!("This permanently removes the draft for {}. The saved note is unchanged.",record.id())))
                        .child(div().flex().justify_between()
                            .child(self.button("Keep draft",Cancel,t,cx))
                            .child(self.button("Confirm discard",Discard,t,cx))));
            }
            pane = pane
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .items_center()
                        .child(Icon::Note.draw(t.muted))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(record.id().to_owned()),
                        )
                        .child(format!("Draft {} of {}", r.index + 1, record.count)),
                )
                .child(
                    div()
                        .p_3()
                        .text_color(if status == ReviewStatus::Ready {
                            t.accent
                        } else {
                            t.warning
                        })
                        .bg(if status == ReviewStatus::Ready {
                            t.selected
                        } else {
                            t.rail
                        })
                        .child(message),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .when(record.count > 1, |d| {
                            d.child(self.button("Next record", MoreRecords, t, cx))
                        })
                        .when(record.disk().is_some() && (!wide || r.disk), |d| {
                            d.child(self.button(
                                if r.disk { "Show draft" } else { "Show disk" },
                                Disk,
                                t,
                                cx,
                            ))
                        })
                        .when(status != ReviewStatus::Unsupported, |d| {
                            d.child(self.button("Copy draft", CopyLocal, t, cx))
                        })
                        .when(status == ReviewStatus::Ready && !r.disk, |d| {
                            d.child(self.button("Apply draft", Apply, t, cx))
                        })
                        .when(status == ReviewStatus::Published, |d| {
                            d.child(self.button("Clean up", Clean, t, cx))
                        })
                        .when(
                            matches!(status, ReviewStatus::Ready | ReviewStatus::Conflict)
                                && !r.disk,
                            |d| d.child(self.button("Discard…", Discard, t, cx)),
                        )
                        .child(self.button("Cancel", Cancel, t, cx)),
                )
                .when_some(record.title(), |d, title| {
                    d.child(format!("Working title: {title}"))
                });
            if !r.disk {
                columns = columns.child(source("Recovery draft", record.local()));
            }
            if (wide || r.disk)
                && let Some(disk) = record.disk()
            {
                columns = columns.child(source("Saved on disk", disk));
            }
        } else {
            pane = pane.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(s.selected.clone().unwrap_or_default()),
                    )
                    .child(self.button("Return to editor", Cancel, t, cx)),
            );
            if let Some(e) = &s.edit {
                pane =
                    pane.child(div().text_color(t.warning).child(
                        "Review both versions. Returning to the editor keeps your changes.",
                    ));
                columns = columns.child(source("Working copy", &e.body.read(cx).buffer.text));
            }
            columns = columns.child(source(
                "Saved on disk",
                s.disk.as_deref().unwrap_or_default(),
            ));
        }
        pane.child(columns)
    }
}
