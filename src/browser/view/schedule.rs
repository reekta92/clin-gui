use super::*;
use crate::browser::{
    calendar::{Calendar, LABELS},
    workflow::Confirm,
};
use clin_core::calendar::ical::Occurrence;
use jiff::{ToSpan, Zoned};

fn times(e: &Occurrence) -> String {
    if e.all_day {
        format!("{} to {} (exclusive)", e.start.date(), e.end.date())
    } else if let (Some(a), Some(b)) = (e.start_utc, e.end_utc) {
        let tz = jiff::tz::TimeZone::system();
        format!(
            "{} to {}",
            a.to_zoned(tz.clone()).strftime("%F %R %:z"),
            b.to_zoned(tz).strftime("%F %R %:z")
        )
    } else {
        format!("{} to {}", e.start, e.end)
    }
}

impl Browser {
    fn month_grid(&self, c: &Calendar, t: Theme, cx: &Context<Self>) -> Div {
        let week = self.session.vault.as_ref().unwrap().config.list.week_start;
        let wide = t.size.width >= px(790.);
        let row_height = if wide {
            ((t.size.height - px(195.)) / 6.).max(px(64.))
        } else {
            px(33.)
        };
        let mut grid = div().flex().flex_col().flex_1().min_w_0();
        let Some((from, _)) = c.location.range(week) else {
            return grid;
        };
        let today = Zoned::now().date();
        let date = c.location.date;
        grid = grid.child(
            div()
                .flex()
                .bg(t.cap)
                .h(px(29.))
                .items_center()
                .children((0..7).map(|i| {
                    t.label(&(from + i.days()).strftime("%a").to_string())
                        .text_center()
                        .flex_1()
                })),
        );
        for row in 0..6 {
            grid = grid.child(div().flex().children((0..7).map(|col| {
                let day = from + (row * 7 + col).days();
                let count = c.counts[(row * 7 + col) as usize];
                let selected = day == date;
                div()
                    .id(day.to_string())
                    .role(Role::Button)
                    .cursor_pointer()
                    .border_b_1()
                    .border_r_1()
                    .border_color(t.edge)
                    .h(row_height)
                    .p_1()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .when(!wide, |d| d.items_center())
                    .hover(move |d| d.bg(t.cap))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .size(px(23.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_sm()
                                    .when(selected, |d| d.bg(t.key).text_color(t.key_ink))
                                    .child(day.day().to_string()),
                            )
                            .when(count > 0 && (!wide || count > 2), |d| {
                                d.child(
                                    div()
                                        .text_xs()
                                        .text_color(t.accent)
                                        .child(format!("· {count}")),
                                )
                            }),
                    )
                    .when(wide && count > 0, |d| {
                        d.children(c.events.iter().filter(|e| e.on_date(day)).take(2).map(|e| {
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(t.accent)
                                .child(e.title.clone())
                        }))
                    })
                    .on_click(cx.listener(move |b, _, _, cx| {
                        if b.session.palette.is_none()
                            && !b.session.flow.writing
                            && b.session.flow.confirm.is_none()
                            && b.session
                                .flow
                                .calendar
                                .as_ref()
                                .is_some_and(|c| c.form.is_none())
                        {
                            b.date(day, false, cx)
                        }
                    }))
                    .aria_selected(selected)
                    .aria_label(format!("{day}, {count} events"))
                    .flex_1()
                    .min_w_0()
                    .when(selected, |d| d.border_1())
                    .text_color(if day.month() == date.month() {
                        t.ink
                    } else {
                        t.muted
                    })
                    .when(day == today, |d| d.underline())
                    .when(selected, |d| {
                        d.bg(t.selected)
                            .border_color(t.accent)
                            .font_weight(FontWeight::BOLD)
                    })
            })));
        }
        grid
    }

    fn detail(&self, c: &Calendar, e: &Occurrence, t: Theme, cx: &Context<Self>) -> Div {
        let mut d = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .child(e.title.clone()),
            )
            .child(times(e))
            .when(!e.location.is_empty(), |d| d.child(e.location.clone()))
            .when(!e.description.is_empty(), |d| {
                d.child(e.description.clone())
            })
            .when(e.recurring, |d| d.child("Recurring series"))
            .when(!c.editable(), |d| {
                d.child("Read-only · Remote or conflicted series")
            })
            .when(c.editable(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(self.flow_button("Edit series", Command::EditEvent, t, cx))
                        .child(
                            self.flow_button("Delete series…", Command::DeleteEvent, t, cx)
                                .text_color(t.warning),
                        ),
                )
            });
        if let Some(n) = &c.note {
            let linked = n.ids.contains(&e.resource);
            let id = e.resource.clone();
            d = d.child(self.control(
                format!("{} {}", if linked { "Unlink" } else { "Link" }, n.id),
                t,
                cx,
                move |b, cx| b.set_link(id.clone(), !linked, cx),
            ))
        }
        if let Some(links) = &c.links {
            if let Some(paths) = links.get(&e.resource) {
                d = d.child("Linked notes").children(paths.iter().map(|path| {
                    let id = path.clone();
                    self.control(format!("Open {path}"), t, cx, move |b, cx| {
                        b.open_link(id.clone(), cx)
                    })
                }));
            } else if !c.links_failed {
                d = d.child("No linked notes.")
            }
        }
        d
    }
    pub(super) fn calendar_view(&self, t: Theme, w: &Window, cx: &Context<Self>) -> Div {
        let c = self.session.flow.calendar.as_ref().unwrap();
        let mut d = div().flex().flex_col().gap_2();
        if let Some(form) = &c.form {
            let tz = jiff::tz::TimeZone::system();
            let title = if form.edit.is_some() {
                "Edit entire series".to_owned()
            } else if form.schedule {
                format!("Schedule {}", c.note.as_ref().unwrap().id)
            } else {
                "New local event".to_owned()
            };
            let instructions = format!(
                "{} · YYYY-MM-DD or YYYY-MM-DDTHH:MM with optional offset. Unsaved fields stay in this window.",
                tz.iana_name().unwrap_or("System time")
            );
            d = d
                .child(div().text_lg().font_weight(FontWeight::BOLD).child(title))
                .child(div().text_color(t.muted).child(instructions))
                .children(
                    form.fields
                        .iter()
                        .enumerate()
                        .map(|(i, f)| div().child(LABELS[i]).child(self.input_box(f, t, cx))),
                )
                .when_some(form.comparison.clone(), |d, text| d.child(text));
            return if form.blocked {
                d.child(self.control("Compare with disk", t, cx, Self::compare_event))
            } else {
                let edit = form.edit.is_some();
                d.child(
                    self.control(
                        if edit {
                            "Review series changes"
                        } else if form.schedule {
                            "Create event and link note"
                        } else {
                            "Create event"
                        },
                        t,
                        cx,
                        move |b, cx| {
                            if edit {
                                b.confirm(Confirm::SaveSeries, cx)
                            } else {
                                b.save_event(false, cx)
                            }
                        },
                    )
                    .bg(t.selected),
                )
            };
        }
        let date = c.location.date;
        let agenda = c.location.agenda;
        d = d
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .bg(t.rail)
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(t.edge)
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::BOLD)
                            .mr_2()
                            .child(if agenda {
                                format!("30 days from {date}")
                            } else {
                                date.strftime("%B %Y").to_string()
                            }),
                    )
                    .child(self.flow_button("Previous", Command::PageUp, t, cx))
                    .child(self.flow_button("Today", Command::Today, t, cx))
                    .child(self.flow_button("Next", Command::PageDown, t, cx))
                    .child(div().flex_1())
                    .child(
                        self.flow_button("Month", Command::Month, t, cx)
                            .when(!agenda, |d| d.bg(t.selected).aria_selected(true)),
                    )
                    .child(
                        self.flow_button("Agenda", Command::Agenda, t, cx)
                            .when(agenda, |d| d.bg(t.selected).aria_selected(true)),
                    )
                    .child(self.flow_button("Reload", Command::Refresh, t, cx))
                    .when(c.loaded(), |d| {
                        d.child(self.flow_button("New event", Command::NewEvent, t, cx))
                    }),
            )
            .when(c.partial, |d| {
                d.child(div().text_color(t.warning).child(
                    "Some occurrences unavailable. Limits: 4,096 per series and 10,000 per period.",
                ))
            })
            .when(c.links_failed, |d| {
                d.child(
                    div()
                        .text_color(t.warning)
                        .child("Some note links unavailable."),
                )
            })
            .when(c.links.is_none(), |d| d.child("Reading note links…"))
            .when(c.stale_note, |d| {
                d.child("Note changed. Reload and review links.")
            })
            .when(
                c.target.is_some() && c.note.is_none() && c.links.is_some() && !c.stale_note,
                |d| d.child("Selected note unavailable. Check its calendar-events property."),
            );
        if c.loading() {
            return d.child("Loading events…");
        }
        if !c.loaded() {
            return d.child("Calendar unavailable. Check storage and reload.");
        }
        if let Some(n) = &c.note {
            d = d.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(t.muted)
                            .child(n.id.clone()),
                    )
                    .child(self.flow_button("Schedule note", Command::Schedule, t, cx))
                    .child(self.flow_button(
                        if c.manage {
                            "Hide links"
                        } else {
                            "Manage note events"
                        },
                        Command::Manage,
                        t,
                        cx,
                    )),
            );
            if let Some(id) = &c.retry
                && !n.ids.contains(id)
                && c.store.as_ref().unwrap().data.resource(id).is_ok()
            {
                let id = id.clone();
                d = d.child(
                    self.control(format!("Retry link · {id}"), t, cx, move |b, cx| {
                        b.set_link(id.clone(), true, cx)
                    }),
                );
            }
            if c.manage {
                d = d
                    .when(n.ids.is_empty(), |d| {
                        d.child("No events linked to this note.")
                    })
                    .children(n.ids.iter().enumerate().map(|(i, id)| {
                        let missing = c.store.as_ref().unwrap().data.resource(id).is_err();
                        let name = c.events.iter().find(|e| e.resource == *id).map_or(
                            if missing {
                                "Missing event"
                            } else {
                                "Outside visible period"
                            },
                            |e| &e.title,
                        );
                        let id = id.clone();
                        self.control(format!("Unlink {name} · {id}"), t, cx, move |b, cx| {
                            b.set_link(id.clone(), false, cx)
                        })
                        .id(("unlink", i))
                    }))
            }
        }
        let wide = t.size.width >= px(790.);
        let details = div()
            .flex()
            .flex_col()
            .min_w_0()
            .bg(t.rail)
            .p_3()
            .gap_3()
            .when(wide, |d| {
                d.w(px(265.)).flex_none().border_l_1().border_color(t.edge)
            })
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(16.))
                    .child(date.strftime("%A, %B %e").to_string()),
            );
        if let Some(e) = c.detail() {
            let detail = details.child(self.detail(c, e, t, cx));
            return d.child(if wide && !agenda {
                div().flex().child(self.month_grid(c, t, cx)).child(detail)
            } else {
                detail.w_full()
            });
        }
        let wrap = |events: Div| {
            if agenda {
                events
            } else {
                div()
                    .flex()
                    .when(!wide, |d| d.flex_col())
                    .child(self.month_grid(c, t, cx))
                    .child(details.child(events))
            }
        };
        let count = if agenda {
            c.events.len()
        } else {
            c.events.iter().filter(|e| e.on_date(date)).count()
        };
        if count == 0 {
            return d.child(wrap(div().p_3().text_color(t.muted).child(if agenda {
                "No events in these 30 days."
            } else {
                "No events on this date."
            })));
        }
        let view = cx.entity();
        let height = (w.viewport_size().height - px(280.))
            .max(px(150.))
            .min(px(54. * count as f32));
        let rows = div().min_w_0().when(agenda && wide, |d| {
            d.child(
                div()
                    .flex()
                    .bg(t.cap)
                    .px_3()
                    .py_1()
                    .child(t.label("Event").flex_1())
                    .child(t.label("Start and end").w(px(380.))),
            )
        });
        d.child(wrap(
            rows.child(
                uniform_list("events", count, move |range, _, cx| {
                    let b = view.read(cx);
                    let Some(c) = b.session.flow.calendar.as_ref() else {
                        return vec![];
                    };
                    c.events
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| agenda || e.on_date(date))
                        .skip(range.start)
                        .take(range.len())
                        .map(|(i, e)| {
                            let local = c
                                .store
                                .as_ref()
                                .and_then(|s| s.data.resource(&e.resource).ok())
                                .is_some_and(super::super::calendar::local);
                            let title =
                                format!("{}{}", e.title, if local { "" } else { " · Read-only" });
                            let frame = Arc::downgrade(&b.session.flow.frame);
                            let v = view.clone();
                            div()
                                .id(("event", i))
                                .w_full()
                                .role(Role::Button)
                                .aria_label(format!("{title}, {}", times(e)))
                                .aria_selected(i == c.cursor)
                                .focusable()
                                .tab_stop(true)
                                .h(px(54.))
                                .flex()
                                .when(agenda && wide, |d| d.items_center())
                                .when(!agenda || !wide, |d| d.flex_col().justify_center())
                                .px_2()
                                .cursor_pointer()
                                .border_1()
                                .border_color(t.edge)
                                .focus(move |d| d.border_color(t.accent))
                                .hover(move |d| d.bg(t.cap))
                                .when(i == c.cursor, |d| {
                                    d.bg(t.selected).font_weight(FontWeight::BOLD)
                                })
                                .child(
                                    div()
                                        .when(agenda && wide, |d| d.flex_1())
                                        .truncate()
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .when(agenda && wide, |d| d.w(px(380.)))
                                        .truncate()
                                        .text_xs()
                                        .text_color(t.muted)
                                        .child(times(e)),
                                )
                                .on_click(move |_, _, cx| {
                                    v.update(cx, |b, cx| {
                                        if frame.upgrade().is_some()
                                            && b.session.palette.is_none()
                                            && let Some(c) = &mut b.session.flow.calendar
                                        {
                                            c.select(i);
                                            b.session.focus = Some(b.focus.workflow.clone());
                                            cx.notify()
                                        }
                                    })
                                })
                        })
                        .collect()
                })
                .track_scroll(&c.scroll)
                .h(height),
            ),
        ))
    }
}
