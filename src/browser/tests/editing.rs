use super::*;
use crate::browser::{edit::Problem, view::Command};
use std::time::Duration;

fn start(b: &Entity<Browser>, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("ctrl-e");
    assert!(b.read_with(cx, |b, _| b.session.disclosure.is_some()));
    cx.simulate_keystrokes("ctrl-e");
    cx.run_until_parked();
    cx.update(|w, cx| {
        let s = &b.read(cx).session;
        assert!(s.edit.is_some(), "{:?}", s.notice);
        assert!(s.edit.as_ref().unwrap().body.focus_handle(cx).is_focused(w));
    });
}
fn working(b: &Entity<Browser>, cx: &VisualTestContext) -> String {
    b.read_with(cx, |b, cx| {
        b.session
            .edit
            .as_ref()
            .unwrap()
            .body
            .read(cx)
            .buffer
            .text
            .clone()
    })
}

#[gpui::test]
fn edit_save_twice_then_return_to_reader(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    start(&b, cx);
    cx.simulate_keystrokes("ctrl-end enter");
    cx.simulate_input("one");
    cx.simulate_keystrokes("ctrl-s ctrl-s");
    cx.run_until_parked();
    assert_eq!(working(&b, cx), "Personal\none");
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .ends_with("Personal\none")
    );
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("second");
    cx.simulate_keystrokes("ctrl-enter");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.edit.is_none()));
    assert_eq!(body(&b, cx), "second");
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        "---\ntitle: Meeting notes\n---\nsecond"
    );
}

#[gpui::test]
fn checkpoint_then_idle_save_and_undo(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    start(&b, cx);
    cx.simulate_input("edited ");
    clock.advance_clock(Duration::from_millis(1999));
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| {
        b.session
            .vault
            .as_ref()
            .unwrap()
            .storage
            .pending_document_recovery()
            .unwrap()
    }));
    assert!(!fs::read_to_string(&path).unwrap().contains("edited"));
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert!(fs::read_to_string(&path).unwrap().contains("edited"));
    assert!(!b.read_with(cx, |b, _| {
        b.session
            .vault
            .as_ref()
            .unwrap()
            .storage
            .pending_document_recovery()
            .unwrap()
    }));
    cx.simulate_keystrokes("ctrl-z ctrl-s");
    cx.run_until_parked();
    assert_eq!(working(&b, cx), "Personal");
    assert!(!fs::read_to_string(path).unwrap().contains("edited"));
}

#[gpui::test]
fn late_input_survives_inflight_save_and_switch(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    start(&b, cx);
    cx.simulate_input("seven");
    cx.update(|w, cx| {
        b.update(cx, |b, cx| {
            b.request_save(false, cx);
            let e = b.session.edit.as_ref().unwrap();
            assert!(e.busy());
            e.body.update(cx, |field, cx| {
                field.replace_text_in_range(None, "eight", w, cx)
            });
        })
    });
    cx.run_until_parked();
    assert_eq!(working(&b, cx), "seveneightPersonal");
    let path = dir.path().join("a/personal/weekly.md");
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .ends_with("sevenPersonal")
    );
    cx.simulate_keystrokes("ctrl-o");
    cx.simulate_path_prompt_response(|_| Some(vec![dir.path().join("b")]));
    cx.run_until_parked();
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .ends_with("seveneightPersonal")
    );
    assert_eq!(body(&b, cx), "Different vault");
    assert!(!dir.path().join("b/.clin").exists());
}

#[gpui::test]
fn calendar_waits_for_last_input_and_cleanup(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    start(&b, cx);
    cx.simulate_input("seven");
    cx.update(|w, cx| {
        b.update(cx, |b, cx| {
            b.request_save(false, cx);
            b.command(&Command::Calendar, w, cx);
            let e = b.session.edit.as_ref().unwrap();
            assert!(e.busy() && e.departure.is_some());
            e.body
                .update(cx, |f, cx| f.replace_text_in_range(None, "eight", w, cx));
            b.command(&Command::Settings, w, cx);
        })
    });
    cx.run_until_parked();
    b.read_with(cx, |b, _| {
        let s = &b.session;
        assert!(s.edit.is_none() && s.flow.calendar.is_some());
        assert!(
            !s.vault
                .as_ref()
                .unwrap()
                .storage
                .pending_document_recovery()
                .unwrap()
        );
    });
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .ends_with("seveneightPersonal")
    );
}

#[gpui::test]
fn calendar_cannot_bypass_conflict(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    start(&b, cx);
    cx.simulate_input("mine");
    fs::write(dir.path().join("a/personal/weekly.md"), "external").unwrap();
    cx.update(|w, cx| b.update(cx, |b, cx| b.command(&Command::Calendar, w, cx)));
    cx.run_until_parked();
    b.read_with(cx, |b, _| {
        assert!(b.session.flow.calendar.is_none());
        assert_eq!(
            b.session.edit.as_ref().unwrap().problem,
            Some(Problem::Conflict)
        );
    });
    assert_eq!(working(&b, cx), "minePersonal");
}
#[gpui::test]
fn bases_waits_for_last_input_and_cleanup(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    start(&b, cx);
    cx.simulate_input("seven");
    cx.update(|w, cx| {
        b.update(cx, |b, cx| {
            b.request_save(false, cx);
            b.command(&Command::Visual(crate::browser::visual::Kind::Bases), w, cx);
            let e = b.session.edit.as_ref().unwrap();
            assert!(e.busy() && e.departure.is_some());
            e.body
                .update(cx, |f, cx| f.replace_text_in_range(None, "eight", w, cx));
            b.command(&Command::Settings, w, cx);
        })
    });
    cx.run_until_parked();
    b.read_with(cx, |b, _| {
        let s = &b.session;
        assert!(s.edit.is_none() && s.flow.visual.is_some());
        assert!(
            !s.vault
                .as_ref()
                .unwrap()
                .storage
                .pending_document_recovery()
                .unwrap()
        );
    });
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .ends_with("seveneightPersonal")
    );
}

#[gpui::test]
fn bases_cannot_bypass_conflict(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    start(&b, cx);
    cx.simulate_input("mine");
    fs::write(dir.path().join("a/personal/weekly.md"), "external").unwrap();
    cx.update(|w, cx| {
        b.update(cx, |b, cx| {
            b.command(&Command::Visual(crate::browser::visual::Kind::Bases), w, cx)
        })
    });
    cx.run_until_parked();
    b.read_with(cx, |b, _| {
        assert!(b.session.flow.visual.is_none());
        assert_eq!(
            b.session.edit.as_ref().unwrap().problem,
            Some(Problem::Conflict)
        );
    });
    assert_eq!(working(&b, cx), "minePersonal");
}

#[gpui::test]
fn conflict_blocks_close_and_scoped_discard_reloads(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    start(&b, cx);
    cx.simulate_input("mine ");
    let path = dir.path().join("a/personal/weekly.md");
    fs::write(&path, "external").unwrap();
    cx.simulate_keystrokes("ctrl-q");
    cx.run_until_parked();
    assert_eq!(working(&b, cx), "mine Personal");
    assert_eq!(
        b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().problem),
        Some(Problem::Conflict)
    );
    cx.simulate_keystrokes("escape ctrl-shift-d ctrl-shift-d");
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "external");
    assert_eq!(fs::read_to_string(path).unwrap(), "external");
    assert!(!b.read_with(cx, |b, _| {
        b.session
            .vault
            .as_ref()
            .unwrap()
            .storage
            .pending_document_recovery()
            .unwrap()
    }));
}

#[gpui::test]
fn provisional_input_never_reaches_draft_or_save(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    start(&b, cx);
    cx.simulate_keystrokes("ctrl-a");
    let field = b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().body.clone());
    cx.update(|w, cx| {
        field.update(cx, |f, cx| {
            f.replace_and_mark_text_in_range(None, "文", Some(1..1), w, cx)
        })
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert!(!dir.path().join("a/.clin/document-recovery-v2").exists());
    cx.simulate_keystrokes("escape");
    assert_eq!(working(&b, cx), "Personal");
    cx.update(|w, cx| {
        field.update(cx, |f, cx| {
            f.replace_and_mark_text_in_range(None, "文", None, w, cx);
            f.replace_text_in_range(None, "文🦀", w, cx);
        })
    });
    cx.simulate_keystrokes("ctrl-enter");
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "文🦀");
}

#[gpui::test]
fn title_rename_is_metadata_only_and_filter_does_not_replace_editor(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    let source =
        "\u{feff}---\r\n# retain\r\ntitle: Old\r\ncustom: [one, two]\r\n---\r\nOriginal\r\n\r\n";
    fs::write(&path, source).unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    start(&b, cx);
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    cx.simulate_keystrokes("shift-tab ctrl-a");
    cx.simulate_input("New title");
    cx.simulate_keystrokes("enter ctrl-end");
    cx.simulate_input("Last");
    let filter = b.read_with(cx, |b, _| b.input.clone());
    cx.update(|w, cx| filter.update(cx, |f, cx| f.replace_text_in_range(None, "team", w, cx)));
    cx.run_until_parked();
    assert_eq!(working(&b, cx), "Original\r\n\r\nLast");
    cx.simulate_keystrokes("ctrl-enter");
    cx.run_until_parked();
    let saved = fs::read_to_string(path).unwrap();
    assert!(saved.starts_with("\u{feff}---\r\n# retain\r\n"));
    assert!(saved.contains("custom: [one, two]\r\n"));
    assert!(saved.ends_with("Original\r\n\r\nLast"));
    assert_eq!(
        clin_core::frontmatter::parse(&saved).0.title.as_deref(),
        Some("New title")
    );
}

#[gpui::test]
fn undo_during_publication_checkpoints_against_the_new_baseline(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (dir, b, cx) = setup(cx);
    start(&b, cx);
    let path = dir.path().join("a/personal/weekly.md");
    let original = fs::read_to_string(&path).unwrap();
    cx.simulate_input("first ");
    cx.update(|w, cx| {
        b.update(cx, |b, cx| b.request_save(false, cx));
        w.dispatch_event(
            gpui::PlatformInput::KeyDown(gpui::KeyDownEvent {
                keystroke: gpui::Keystroke::parse("ctrl-z").unwrap(),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(working(&b, cx), "Personal");
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .ends_with("first Personal")
    );
    clock.advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[gpui::test]
fn draft_failure_requires_explicit_save_and_cleanup_retry(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    let drafts = dir.path().join("a/.clin/document-recovery-v2");
    start(&b, cx);
    cx.simulate_input("first ");
    clock.advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    let saved = drafts.with_file_name("previous");
    fs::rename(&drafts, &saved).unwrap();
    fs::write(&drafts, "blocked").unwrap();
    cx.simulate_input("second ");
    cx.simulate_keystrokes("ctrl-enter");
    cx.run_until_parked();
    assert_eq!(
        b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().problem),
        Some(Problem::Draft)
    );
    assert!(!fs::read_to_string(&path).unwrap().contains("first"));
    cx.update(|w, cx| b.update(cx, |b, cx| b.command(&Command::Bypass, w, cx)));
    cx.run_until_parked();
    assert_eq!(
        b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().problem),
        Some(Problem::Cleanup)
    );
    let bytes = fs::read_to_string(&path).unwrap();
    assert!(bytes.ends_with("first second Personal"));
    fs::remove_file(&drafts).unwrap();
    fs::rename(saved, &drafts).unwrap();
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.edit.is_none()));
    assert_eq!(fs::read_to_string(path).unwrap(), bytes);
    assert_eq!(fs::read_dir(drafts).unwrap().count(), 0);
}

#[gpui::test]
fn refresh_reloads_clean_source_but_keeps_dirty_input(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    start(&b, cx);
    fs::write(&path, "new disk contents").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert_eq!(working(&b, cx), "new disk contents");
    cx.simulate_input("local ");
    fs::write(&path, "external").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert_eq!(working(&b, cx), "local new disk contents");
    assert_eq!(
        b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().problem),
        Some(Problem::Conflict)
    );
    assert_eq!(fs::read_to_string(path).unwrap(), "external");
}

#[gpui::test]
fn rejected_header_preserves_exact_fields_then_correction_saves(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    fs::write(&path, "plain").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    start(&b, cx);
    let field = b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().body.clone());
    let local = "---\nsecret: value\n---\ntext";
    cx.update(|w, cx| {
        field.update(cx, |f, cx| {
            f.replace_text_in_range(Some(0..5), local, w, cx)
        })
    });
    clock.advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    assert_eq!(working(&b, cx), local);
    assert_eq!(
        b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().problem),
        Some(Problem::Invalid)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "plain");
    cx.simulate_keystrokes("ctrl-home");
    cx.simulate_input("prefix");
    cx.simulate_keystrokes("ctrl-enter");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(path).unwrap(), format!("prefix{local}"));
}

#[gpui::test]
fn busy_waits_five_seconds_without_looping(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (dir, b, cx) = setup(cx);
    start(&b, cx);
    let storage = b.read_with(cx, |b, _| b.session.vault.as_ref().unwrap().storage.clone());
    let guard = storage.saved_data_writer().unwrap();
    cx.simulate_input("retry ");
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(
        b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().problem),
        Some(Problem::Busy)
    );
    drop(guard);
    clock.advance_clock(Duration::from_millis(4999));
    cx.run_until_parked();
    let path = dir.path().join("a/personal/weekly.md");
    assert!(fs::read_to_string(&path).unwrap().ends_with("Personal"));
    assert!(!fs::read_to_string(&path).unwrap().contains("retry"));
    clock.advance_clock(Duration::from_millis(1));
    cx.run_until_parked();
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .ends_with("retry Personal")
    );
}

#[gpui::test]
fn find_uses_unsaved_lines_and_never_resets_idle_deadline(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (dir, b, cx) = setup(cx);
    start(&b, cx);
    cx.simulate_keystrokes("ctrl-end enter");
    cx.simulate_input("LOCAL");
    clock.advance_clock(Duration::from_secs(1));
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("local");
    cx.run_until_parked();
    assert_eq!(
        b.read_with(cx, |b, _| b.session.find.as_ref().unwrap().lines.clone()),
        [2]
    );
    assert!(
        !fs::read_to_string(dir.path().join("a/personal/weekly.md"))
            .unwrap()
            .contains("LOCAL")
    );
    clock.advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(
        fs::read_to_string(dir.path().join("a/personal/weekly.md"))
            .unwrap()
            .contains("LOCAL")
    );
}

#[gpui::test]
fn stale_saved_hit_cannot_jump_or_write(cx: &mut TestAppContext) {
    let clock = cx.executor();
    let (dir, b, cx) = setup(cx);
    cx.simulate_keystrokes("ctrl-shift-f");
    cx.simulate_input("first");
    cx.run_until_parked();
    clock.advance_clock(Duration::from_millis(149));
    assert!(b.read_with(cx, |b, _| {
        b.session.search.as_ref().unwrap().hits.is_empty()
    }));
    // The core worker uses an OS thread; advance the GUI clock until its bounded batch arrives.
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while b.read_with(cx, |b, _| {
        b.session.search.as_ref().unwrap().hits.is_empty()
    }) {
        assert!(std::time::Instant::now() < until);
        clock.advance_clock(Duration::from_millis(16));
        cx.run_until_parked();
        std::thread::yield_now();
    }
    b.read_with(cx, |b, _| {
        let hit = &b.session.search.as_ref().unwrap().hits[0];
        assert_eq!(hit.id, "team/weekly.md");
        assert_eq!(hit.line, 2);
    });
    let path = dir.path().join("a/team/weekly.md");
    fs::write(&path, "different\nFirst\n").unwrap();
    cx.simulate_keystrokes("enter enter");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.edit.is_none()
        && b.session.notice.is_some()));
    assert!(!dir.path().join("a/.clin").exists());
    assert_eq!(fs::read_to_string(path).unwrap(), "different\nFirst\n");
}

#[gpui::test]
fn review_is_explicit_and_never_replays_a_peer(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let storage = b.read_with(cx, |b, _| b.session.vault.as_ref().unwrap().storage.clone());
    let base = storage.load_document("personal/weekly.md").unwrap();
    storage.write_document_draft(&base, "restored").unwrap();
    cx.simulate_keystrokes("ctrl-shift-r");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.review.is_some()));
    assert_eq!(
        fs::read_to_string(dir.path().join("a/personal/weekly.md")).unwrap(),
        base.source()
    );
    cx.update(|w, cx| b.update(cx, |b, cx| b.command(&Command::Apply, w, cx)));
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "restored");
    assert!(!storage.pending_document_recovery().unwrap());
}
