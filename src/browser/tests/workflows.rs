use super::*;
use crate::browser::{view::Command, workflow::Confirm};
use clin_core::calendar::store::{Store, note_link_ids};

fn command(b: &Entity<Browser>, cx: &mut VisualTestContext, action: Command) {
    cx.update(|w, cx| b.update(cx, |b, cx| b.command(&action, w, cx)));
    cx.run_until_parked();
}
fn run(cx: &mut VisualTestContext, name: &str) {
    cx.simulate_keystrokes("ctrl-shift-p");
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

#[gpui::test]
fn commands_are_modal_and_inspection_is_write_free(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let config = dir.path().join("config.toml");
    let before = fs::read(&config).unwrap();
    cx.simulate_keystrokes("ctrl-f ctrl-shift-p");
    cx.simulate_input("unmatched");
    cx.run_until_parked();
    b.read_with(cx, |b, _| {
        assert!(b.session.palette.as_ref().unwrap().rows.is_empty());
        assert!(b.session.query.is_empty());
    });
    cx.simulate_keystrokes("tab enter escape");
    assert!(cx.update(|w, cx| b.read(cx).input.focus_handle(cx).is_focused(w)));
    run(cx, "sttngs");
    assert!(b.read_with(cx, |b, _| b.session.flow.settings.is_some()));
    cx.simulate_keystrokes("escape");
    run(cx, "template");
    assert!(b.read_with(cx, |b, _| {
        b.session.flow.templates.as_ref().unwrap().items.is_empty()
    }));
    cx.simulate_keystrokes("escape");
    run(cx, "calendar");
    assert!(b.read_with(cx, |b, _| {
        b.session.flow.calendar.as_ref().unwrap().events.is_empty()
    }));
    cx.simulate_keystrokes("right down pageup escape");
    assert_eq!(before, fs::read(config).unwrap());
    assert!(!dir.path().join("a/.clin").exists());
}

#[gpui::test]
fn profile_merges_disjoint_updates_and_guards_form(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("config.toml");
    let original = fs::read_to_string(&path).unwrap();
    command(&b, cx, Command::Settings);
    cx.update(|_, cx| {
        b.update(cx, |b, cx| {
            let config = b.session.flow.settings.as_mut().unwrap();
            config.editor.soft_wrap = !config.editor.soft_wrap;
            assert!(b.guard_close(cx));
            assert!(b.session.flow.confirm == Some(Confirm::Quit));
            b.keep_form(cx);
        })
    });
    assert_eq!(original, fs::read_to_string(&path).unwrap());
    fs::write(
        &path,
        format!("# retain\n{original}\n[list]\nweek_start='monday'\n"),
    )
    .unwrap();
    cx.update(|_, cx| {
        b.update(cx, |b, cx| {
            b.profile(true, cx);
            assert!(b.guard_close(cx));
        })
    });
    cx.run_until_parked();
    let source = fs::read_to_string(&path).unwrap();
    assert!(
        source.contains("# retain") && source.contains("soft_wrap"),
        "{source}"
    );
    b.read_with(cx, |b, _| {
        let s = &b.session;
        assert!(!s.settings_changed());
        assert_eq!(
            s.vault.as_ref().unwrap().config.list.week_start,
            clin_core::config::WeekStart::Monday
        );
        assert_eq!(s.selected.as_deref(), Some("personal/weekly.md"));
    });
    cx.update(|_, cx| {
        b.update(cx, |b, cx| {
            let config = b.session.flow.settings.as_mut().unwrap();
            config.list.default_sort_field = Some(clin_core::config::SortField::Modified);
            fs::write(
                &path,
                source.replace("[list]", "[list]\ndefault_sort_field='title'"),
            )
            .unwrap();
            b.profile(true, cx);
        })
    });
    cx.run_until_parked();
    b.read_with(cx, |b, _| {
        assert!(b.session.settings_changed());
        assert!(
            b.session
                .flow
                .message
                .as_ref()
                .unwrap()
                .contains("default_sort_field")
        );
    });
}

#[gpui::test]
fn frozen_template_preview_checks_variables_and_collision(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let vault = dir.path().join("a");
    let root = vault.join(".clin/templates");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Meeting Copy.toml"),"name='Meeting'\n[title]\ntemplate='Weekly'\n[frontmatter]\ncount=2\n[content]\ntemplate='{team} {date} {unknown}'").unwrap();
    fs::write(root.join("other.toml"), "name='Meeting'").unwrap();
    fs::write(root.join("bad.toml"), "[").unwrap();
    let vars = vault.join(".clin-template.toml");
    fs::write(&vars, "[variables]\nteam='North'").unwrap();
    command(&b, cx, Command::Templates);
    cx.update(|_, cx| {
        b.update(cx, |b, cx| {
            let f = b.session.flow.templates.as_mut().unwrap();
            assert!(f.partial && f.items.len() == 2);
            f.selected = f.items.iter().position(|i| i.filename == "Meeting Copy");
            f.folder = "team".into();
            b.template_preview(cx);
        })
    });
    cx.run_until_parked();
    let path = vault.join("team/Weekly.md");
    fs::write(&vars, "[variables]\nteam='South'").unwrap();
    cx.update(|_, cx| b.update(cx, |b, cx| b.create_template(cx)));
    cx.run_until_parked();
    assert!(!path.exists());
    cx.update(|_, cx| b.update(cx, |b, cx| b.template_preview(cx)));
    cx.run_until_parked();
    let p = b.read_with(cx, |b, cx| {
        b.session
            .flow
            .templates
            .as_ref()
            .unwrap()
            .current(cx)
            .unwrap()
            .clone()
    });
    assert!(p.source.contains("South") && p.source.contains("count: 2") && p.warning.is_some());
    fs::write(&path, "external").unwrap();
    cx.update(|_, cx| b.update(cx, |b, cx| b.create_template(cx)));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), "external");
    fs::remove_file(&path).unwrap();
    cx.update(|_, cx| {
        b.update(cx, |b, cx| {
            b.create_template(cx);
            b.create_template(cx);
            assert!(b.guard_close(cx))
        })
    });
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), p.source);
    assert_eq!(
        b.read_with(cx, |b, _| b.session.selected.clone()).unwrap(),
        "team/Weekly.md"
    );
}

#[gpui::test]
fn palette_rechecks_origin_and_reloaded_feature_flags(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    cx.simulate_keystrokes("ctrl-shift-p");
    cx.simulate_input("edit");
    cx.update(|_, cx| b.update(cx, |b, cx| b.select(Some(1), cx)));
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    assert!(b.read_with(cx, |b, _| b.session.disclosure.is_none()
        && b.session.edit.is_none()));
    let file = dir.path().join("config.toml");
    fs::write(
        file,
        "[features]\ngoals='disabled'\ncalendar='disabled'\ntemplates='deleted'\n\
         bases_view='disabled'\ngraph_view='deleted'\ncanvas_view='disabled'\ndraw_view='deleted'\n",
    )
    .unwrap();
    command(&b, cx, Command::Settings);
    cx.update(|_, cx| b.update(cx, |b, cx| b.profile(false, cx)));
    cx.run_until_parked();
    command(&b, cx, Command::Back);
    command(&b, cx, Command::Templates);
    command(&b, cx, Command::Calendar);
    use crate::browser::visual::Kind::*;
    for kind in [Bases, Graph, Canvas, Draw] {
        command(&b, cx, Command::Visual(kind));
        command(&b, cx, Command::Create(kind));
    }
    cx.simulate_keystrokes("ctrl-shift-p");
    b.read_with(cx, |b, _| {
        assert!(!b.session.flow.active());
        assert!(!b.session.palette.as_ref().unwrap().rows.iter().any(|e| {
            e.id.starts_with("calendar")
                || e.id == "templates"
                || matches!(
                    e.command,
                    Command::Visual(_) | Command::Create(_) | Command::ReturnVisual
                )
        }));
    });
}

#[gpui::test]
fn broken_calendar_stays_unavailable_until_explicit_reload(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/.clin/calendar.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{").unwrap();
    command(&b, cx, Command::Calendar);
    command(&b, cx, Command::NewEvent);
    b.read_with(cx, |b, _| {
        let c = b.session.flow.calendar.as_ref().unwrap();
        assert!(!c.loaded() && c.form.is_none());
    });
    assert_eq!(fs::read_to_string(&path).unwrap(), "{");
    fs::remove_file(&path).unwrap();
    command(&b, cx, Command::Refresh);
    assert!(b.read_with(cx, |b, _| {
        b.session.flow.calendar.as_ref().unwrap().loaded()
    }));
    assert!(!path.exists());
}

#[gpui::test]
fn palette_composition_cancel_and_paste_save_the_editor_owner(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    cx.simulate_keystrokes("ctrl-e ctrl-e");
    cx.run_until_parked();
    cx.simulate_input("updated ");
    cx.simulate_keystrokes("ctrl-shift-p");
    let input = b.read_with(cx, |b, _| b.session.palette.as_ref().unwrap().input.clone());
    cx.update(|w, cx| {
        input.update(cx, |f, cx| {
            f.replace_and_mark_text_in_range(None, "文", Some(1..1), w, cx)
        });
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("save".into()));
    });
    cx.simulate_keystrokes("enter escape");
    assert!(b.read_with(cx, |b, _| b.session.palette.is_some()));
    cx.simulate_keystrokes("ctrl-v enter");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.palette.is_none()));
    assert!(
        fs::read_to_string(dir.path().join("a/personal/weekly.md"))
            .unwrap()
            .ends_with("updated Personal")
    );
}

#[cfg(unix)]
#[gpui::test]
fn calendar_rejects_retargeted_catalog_entries_even_with_identical_bytes(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let note = dir.path().join("a/personal/weekly.md");
    let peer = dir.path().join("a/team/weekly.md");
    fs::copy(&note, &peer).unwrap();
    fs::remove_file(&note).unwrap();
    std::os::unix::fs::symlink(peer, note).unwrap();
    command(&b, cx, Command::Calendar);
    b.read_with(cx, |b, _| {
        let c = b.session.flow.calendar.as_ref().unwrap();
        assert!(c.links_failed && c.note.is_none());
    });
    assert!(!dir.path().join("a/.clin").exists());
}

#[gpui::test]
fn compact_settings_tab_reveals_last_action(cx: &mut TestAppContext) {
    let (_dir, b, cx) = setup(cx);
    cx.simulate_window_resize(cx.window_handle(), size(px(480.), px(360.)));
    command(&b, cx, Command::Settings);
    cx.simulate_keystrokes("tab tab tab tab tab tab tab");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.flow.scroll.offset().y < px(0.)));
}

#[gpui::test]
fn calendar_rejects_stale_store_retains_input_and_blocks_replay(cx: &mut TestAppContext) {
    let (_dir, b, cx) = setup(cx);
    command(&b, cx, Command::Calendar);
    command(&b, cx, Command::NewEvent);
    cx.simulate_input("Desktop");
    cx.simulate_keystrokes("ctrl-q");
    assert!(b.read_with(cx, |b, _| b.session.flow.confirm == Some(Confirm::Quit)));
    cx.simulate_keystrokes("escape");
    let v = b.read_with(cx, |b, _| b.session.vault.clone().unwrap());
    let mut store = Store::load(&v.storage).unwrap();
    let mut draft = clin_core::calendar::ical::Draft::new(jiff::civil::date(2028, 2, 29));
    draft.title = "Second client".into();
    store
        .mutate(&v.storage, None, &false.into(), |d| {
            d.create_event(&draft, None, &[])
        })
        .unwrap()
        .publication
        .unwrap();
    cx.update(|_, cx| b.update(cx, |b, cx| b.save_event(false, cx)));
    cx.run_until_parked();
    b.read_with(cx, |b, cx| {
        let form = b
            .session
            .flow
            .calendar
            .as_ref()
            .unwrap()
            .form
            .as_ref()
            .unwrap();
        assert!(form.blocked && form.dirty(cx));
        assert_eq!(form.fields[0].read(cx).content.as_ref(), "Desktop");
    });
    cx.update(|_, cx| b.update(cx, |b, cx| b.save_event(false, cx)));
    cx.run_until_parked();
    assert_eq!(
        Store::load(&v.storage).unwrap().source_revision(),
        store.source_revision()
    );
}

#[gpui::test]
fn agenda_returns_to_exact_occurrence_and_preserves_many_to_many_links(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let date = jiff::civil::date(2028, 2, 29);
    command(&b, cx, Command::Calendar);
    cx.update(|_, cx| b.update(cx, |b, cx| b.date(date, true, cx)));
    cx.run_until_parked();
    let mut ids = Vec::new();
    for _ in 0..2 {
        command(&b, cx, Command::Schedule);
        cx.simulate_input("Planning");
        cx.update(|_, cx| b.update(cx, |b, cx| b.save_event(false, cx)));
        cx.run_until_parked();
        ids.push(b.read_with(cx, |b, _| {
            b.session
                .flow
                .calendar
                .as_ref()
                .unwrap()
                .detail()
                .unwrap()
                .resource
                .clone()
        }));
    }
    let first = dir.path().join("a/personal/weekly.md");
    assert_eq!(
        note_link_ids(&fs::read_to_string(&first).unwrap()).unwrap(),
        ids
    );
    assert_ne!(ids[0], ids[1]);
    command(&b, cx, Command::Notes);
    cx.update(|_, cx| b.update(cx, |b, cx| b.select(Some(1), cx)));
    cx.run_until_parked();
    command(&b, cx, Command::ReturnCalendar);
    cx.update(|_, cx| b.update(cx, |b, cx| b.set_link(ids[1].clone(), true, cx)));
    cx.run_until_parked();
    b.read_with(cx, |b, _| {
        let c = b.session.flow.calendar.as_ref().unwrap();
        assert_eq!(
            c.links.as_ref().unwrap()[&ids[1]],
            ["personal/weekly.md", "team/weekly.md"]
        );
        assert_eq!(c.detail().unwrap().resource, ids[1]);
    });
    cx.update(|_, cx| b.update(cx, |b, cx| b.open_link("personal/weekly.md".into(), cx)));
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "Personal");
    command(&b, cx, Command::ReturnCalendar);
    b.read_with(cx, |b, _| {
        let c = b.session.flow.calendar.as_ref().unwrap();
        assert!(c.location.agenda && c.location.date == date);
        assert_eq!(c.detail().unwrap().resource, ids[1]);
    });
    fs::write(&first, "external").unwrap();
    cx.update(|_, cx| b.update(cx, |b, cx| b.set_link(ids[1].clone(), false, cx)));
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| {
        b.session.flow.calendar.as_ref().unwrap().stale_note
    }));
    assert_eq!(fs::read_to_string(first).unwrap(), "external");
    command(&b, cx, Command::Notes);
    cx.simulate_keystrokes("ctrl-o");
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().join("b")]));
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "Different vault");
    assert!(b.read_with(cx, |b, _| b.session.calendar_return.is_none()));
}

#[gpui::test]
fn schedule_stale_note_retries_only_link_then_updates_and_deletes_series(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    command(&b, cx, Command::Manage);
    command(&b, cx, Command::Schedule);
    cx.simulate_input("Planning");
    fs::write(&path, "External").unwrap();
    cx.update(|_, cx| {
        b.update(cx, |b, cx| {
            b.save_event(false, cx);
            assert!(b.guard_close(cx));
        })
    });
    cx.run_until_parked();
    let vault = b.read_with(cx, |b, _| b.session.vault.clone().unwrap());
    let store = Store::load(&vault.storage).unwrap();
    assert_eq!(store.data.resources.len(), 1);
    let id = store.data.resources[0].id.clone();
    assert_eq!(fs::read_to_string(&path).unwrap(), "External");
    assert_eq!(
        b.read_with(cx, |b, _| b
            .session
            .flow
            .calendar
            .as_ref()
            .unwrap()
            .retry
            .clone()),
        Some(id.clone())
    );
    command(&b, cx, Command::Refresh);
    cx.update(|_, cx| b.update(cx, |b, cx| b.set_link(id.clone(), true, cx)));
    cx.run_until_parked();
    let source = fs::read_to_string(&path).unwrap();
    assert!(source.ends_with("External"));
    assert_eq!(note_link_ids(&source).unwrap(), std::slice::from_ref(&id));
    command(&b, cx, Command::EditEvent);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("New title");
    cx.update(|_, cx| {
        b.update(cx, |b, cx| {
            b.confirm(Confirm::SaveSeries, cx);
            b.accept(cx)
        })
    });
    cx.run_until_parked();
    let store = Store::load(&vault.storage).unwrap();
    assert_eq!(store.data.resources.len(), 1);
    assert!(
        store
            .data
            .resource(&id)
            .unwrap()
            .source
            .contains("New title")
    );
    command(&b, cx, Command::DeleteEvent);
    cx.update(|_, cx| b.update(cx, |b, cx| b.accept(cx)));
    cx.run_until_parked();
    assert!(
        Store::load(&vault.storage)
            .unwrap()
            .data
            .resources
            .is_empty()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    cx.update(|_, cx| b.update(cx, |b, cx| b.set_link(id, false, cx)));
    cx.run_until_parked();
    assert!(
        note_link_ids(&fs::read_to_string(&path).unwrap())
            .unwrap()
            .is_empty()
    );
}
