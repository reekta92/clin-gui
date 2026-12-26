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
