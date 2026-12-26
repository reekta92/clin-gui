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

    pub(super) fn editor_view(&self, t: Theme, w: &Window, cx: &Context<Self>) -> impl IntoElement {
        let s = &self.session;
        let e = s.edit.as_ref().unwrap();
        let problem = e.problem;
        let rejected = e.body.read(cx).buffer.rejected || e.title.read(cx).buffer.rejected;
        let edge = |field: &Entity<crate::editor::Field>| {
            if field.focus_handle(cx).is_focused(w) {
                t.accent
            } else {
                t.edge
            }
        };
        div()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .items_center()
                    .px_2()
                    .py_1()
                    .border_b_1()
                    .border_color(t.edge)
                    .when(compact(w) && !s.workspace.customized, |d| {
                        d.child(self.button("Back", Command::Back, t, cx))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_ellipsis_middle()
                            .child(s.selected.clone().unwrap_or_default()),
                    )
                    .child(
                        div()
                            .id("status")
                            .role(Role::Status)
                            .text_color(t.muted)
                            .child(e.status()),
                    )
                    .child(self.button("Find", Command::Filter, t, cx))
                    .when(e.readonly, |d| {
                        d.child(self.button("Edit", Command::Edit, t, cx))
                    })
                    .when(
                        !e.readonly
                            && !matches!(problem, Some(Problem::Conflict | Problem::Uncertain)),
                        |d| {
                            d.child(self.button(
                                if problem.is_some() { "Retry" } else { "Save" },
                                Command::Save,
                                t,
                                cx,
                            ))
                        },
                    )
                    .child(self.button("Done", Command::Done, t, cx)),
            )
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
                    .mx_3()
                    .my_2()
                    .h(px(32.))
                    .flex_none()
                    .border_b_1()
                    .border_color(edge(&e.title))
                    .text_lg()
                    .line_height(px(28.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(e.title.clone()),
            )
            .child(
                div()
                    .mx_2()
                    .mb_2()
                    .flex_1()
                    .min_h_0()
                    .border_1()
                    .rounded_md()
                    .border_color(edge(&e.body))
                    .p_2()
                    .font_family(t.fonts.mono)
                    .text_base()
                    .line_height(px(24.))
                    .child(e.body.clone()),
            )
    }

    pub(super) fn search_results(&self, t: Theme, cx: &Context<Self>) -> impl IntoElement {
        let search = self.session.search.as_ref().unwrap();
        let owner = cx.entity();
        let mut status = format!("Saved text · {}", search.status);
        if search.errors > 0 {
            status.push_str(&format!(" · {} failed", search.errors));
        }
        if search.truncated {
            status.push_str(" · limited");
        }
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .px_2()
                    .bg(t.rail)
                    .child(div().flex_1().min_w_0().child(search.input.clone()))
                    .child(self.button("Close", Command::CloseSearch, t, cx)),
            )
            .child(div().px_3().py_1().text_color(t.muted).child(status))
            .child(
                t.pane(&self.focus.notes)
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
                                    Some(
                                        div()
                                            .id(i)
                                            .h(px(80.))
                                            .w_full()
                                            .py_1()
                                            .px_3()
                                            .cursor_pointer()
                                            .role(Role::ListBoxOption)
                                            .aria_selected(i == search.cursor)
                                            .when(i == search.cursor, |d| d.bg(t.selected))
                                            .hover(move |d| d.bg(t.rail))
                                            .child(
                                                div()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .truncate()
                                                    .child(hit.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_color(t.accent)
                                                    .truncate()
                                                    .text_ellipsis_middle()
                                                    .child(format!("{}:{}", hit.id, hit.line)),
                                            )
                                            .child(div().truncate().child(hit.snippet.clone()))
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
        let text = if let Some(r) = &s.review {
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
            pane = pane
                .child(format!(
                    "Recovery {} of {}   {}",
                    r.index + 1,
                    record.count,
                    record.id()
                ))
                .child(if r.confirm {
                    "Permanently discard only this recovery record?"
                } else {
                    message
                })
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .when(record.count > 1, |d| {
                            d.child(self.button("Next record", MoreRecords, t, cx))
                        })
                        .when(record.disk().is_some(), |d| {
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
                            |d| {
                                d.child(self.button(
                                    if r.confirm {
                                        "Confirm discard"
                                    } else {
                                        "Discard"
                                    },
                                    Discard,
                                    t,
                                    cx,
                                ))
                            },
                        )
                        .child(self.button("Cancel", Cancel, t, cx)),
                )
                .when_some(record.title(), |d, title| {
                    d.child(format!("Working title: {title}"))
                });
            if r.disk {
                record.disk().unwrap_or("")
            } else {
                record.local()
            }
        } else {
            pane = pane.child(
                div()
                    .flex()
                    .items_center()
                    .child("Current saved source")
                    .child(self.button("Return to editor", Cancel, t, cx)),
            );
            s.disk.as_deref().unwrap_or("")
        };
        let limit = text.floor_char_boundary(32768);
        pane.when(text.len() > limit, |d| {
            d.child("Showing first 32 KiB. Copy draft includes full text.")
        })
        .child(
            div()
                .id("comparison")
                .flex_1()
                .overflow_y_scroll()
                .font_family(t.fonts.mono)
                .child(text[..limit].to_owned()),
        )
    }
}
