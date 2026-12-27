use super::{Arc, Browser, Options, bind};
use gpui::{Entity, TestAppContext, VisualTestContext, prelude::*, px, size};
use gpui::{EntityInputHandler, Focusable};
use std::fs;

mod editing;
mod visual;
mod workflows;
mod workspace;

fn setup(cx: &mut TestAppContext) -> (tempfile::TempDir, Entity<Browser>, &mut VisualTestContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let cfg = root.join("config.toml");
    fs::write(
        &cfg,
        "[features]\ngoals = \"disabled\"\ncalendar = \"enabled\"\ntemplates = \"enabled\"\n",
    )
    .unwrap();
    for folder in ["a/personal", "a/team", "b/team"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    let header = "---\ntitle: Meeting notes\n---\n";
    fs::write(
        root.join("a/personal/weekly.md"),
        format!("{header}Personal"),
    )
    .unwrap();
    fs::write(
        root.join("a/team/weekly.md"),
        format!(
            "{header}# Decisions\nFirst\n\n{}# Decisions\nSecond\n\n{}",
            "line\n\n".repeat(26),
            "end\n\n".repeat(30)
        ),
    )
    .unwrap();
    fs::write(root.join("b/team/weekly.md"), "Different vault").unwrap();
    let options = Options {
        config: Some(cfg),
        vault: Some(root.join("a")),
    };
    cx.update(|cx| {
        crate::filter::bind(cx);
        bind(cx)
    });
    let (b, cx) = cx.add_window_view(|w, cx| Browser::new(options, w, cx));
    cx.simulate_window_resize(cx.window_handle(), size(px(1280.), px(800.)));
    cx.run_until_parked();
    (dir, b, cx)
}

fn body(b: &Entity<Browser>, cx: &VisualTestContext) -> String {
    b.read_with(cx, |b, _| {
        b.session.preview.as_ref().unwrap().blocks[0].text.clone()
    })
}

#[gpui::test]
fn keyboard_refresh_and_switch(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    assert_eq!(body(&b, cx), "Personal");
    assert!(
        cx.debug_bounds("reader").unwrap().origin.x > cx.debug_bounds("results").unwrap().origin.x
    );
    cx.simulate_keystrokes("ctrl-f");
    assert!(cx.update(|w, cx| b.read(cx).input.focus_handle(cx).is_focused(w)));
    cx.simulate_input("team");
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "Decisions");
    cx.simulate_keystrokes("enter enter ctrl-shift-o down");
    assert_eq!(b.read_with(cx, |b, _| b.session.menu), Some(1));
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let anchor = b.read_with(cx, |b, _| {
        b.session.preview.as_ref().unwrap().headings[1].index
    });
    assert_eq!(
        b.read_with(cx, |b, _| b.body.logical_scroll_top().item_ix),
        anchor
    );
    cx.simulate_window_resize(cx.window_handle(), size(px(1100.), px(670.)));
    cx.simulate_window_scale_factor_change(cx.window_handle(), 2.);
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-r ctrl-r");
    cx.run_until_parked();
    assert_eq!(
        b.read_with(cx, |b, _| b.body.logical_scroll_top().item_ix),
        anchor
    );
    let path = dir.path().join("a/team/weekly.md");
    for content in ["Saved one", "Saved two"] {
        fs::write(&path, content).unwrap();
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        assert_eq!(body(&b, cx), content);
    }
    for path in [
        None,
        Some(dir.path().join("invalid")),
        Some(dir.path().join("b")),
    ] {
        cx.simulate_keystrokes("ctrl-o");
        cx.simulate_path_prompt_response(|opts| {
            assert!(opts.directories && !opts.files && !opts.multiple);
            path.clone().map(|p| vec![p])
        });
        cx.run_until_parked();
        if path.as_ref().is_none_or(|p| !p.exists()) {
            assert_eq!(body(&b, cx), "Saved two");
            assert_eq!(b.read_with(cx, |b, _| b.session.query.to_string()), "team");
        }
    }
    assert_eq!(body(&b, cx), "Different vault");
    assert!(b.read_with(cx, |b, _| b.session.query.is_empty()));
    assert!(!dir.path().join("a/.clin").exists());
    assert!(!dir.path().join("b/.clin").exists());
    cx.simulate_keystrokes("ctrl-f");
    assert!(cx.update(|w, cx| b.read(cx).input.focus_handle(cx).is_focused(w)));
}

#[gpui::test]
fn retry_bad_config_then_browse_read_only_saved_files(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    let vault = dir.path().join("vault");
    let recovery = vault.join(".clin/recovery");
    fs::create_dir_all(&recovery).unwrap();
    let draft = recovery.join("pending.json");
    fs::write(&draft, "unpublished").unwrap();
    fs::write(&config, "broken = [").unwrap();
    let note = vault.join("note.md");
    fs::write(&note, "# Saved").unwrap();
    let huge = vault.join("too-big.md");
    fs::File::create(&huge)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    let options = Options {
        config: Some(config.clone()),
        vault: Some(vault.clone()),
    };
    let (b, cx) = cx.add_window_view(|w, cx| Browser::new(options, w, cx));
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.error.is_some() && b.session.vault.is_none()));
    fs::write(&config, "[features]\noutline_view = false\n").unwrap();
    let paths = [&config, &note, &huge, &draft, &vault, &recovery];
    let snapshot = || {
        paths.map(|path| {
            let meta = path.metadata().unwrap();
            (
                meta.is_file(),
                meta.permissions(),
                meta.len(),
                meta.modified().unwrap(),
            )
        })
    };
    let before = snapshot();
    b.update(cx, |b, cx| b.scan(false, cx));
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "Saved");
    assert!(b.read_with(
        cx,
        |b, _| b.session.preview.as_ref().unwrap().headings.is_empty()
            && b.session.catalog.failed.contains("too-big.md")
    ));
    assert_eq!(before, snapshot());
    assert_eq!(fs::read_to_string(&draft).unwrap(), "unpublished");
    assert_eq!(fs::read_to_string(note).unwrap(), "# Saved");
    assert_eq!(fs::read_dir(vault).unwrap().count(), 3);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[gpui::test]
fn compact_navigation_and_deleted_selection(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    cx.simulate_window_resize(cx.window_handle(), size(px(720.), px(600.)));
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-f enter end enter");
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "Decisions");
    assert!(cx.debug_bounds("reader").is_some());
    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("results").is_some());
    fs::remove_file(dir.path().join("a/team/weekly.md")).unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.missing && b.session.preview.is_none()));
    cx.simulate_keystrokes("home");
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "Personal");
}

#[gpui::test]
fn keyboard_can_activate_headings_button(cx: &mut TestAppContext) {
    let (_dir, b, cx) = setup(cx);
    cx.simulate_keystrokes("ctrl-f enter end enter");
    cx.run_until_parked();
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("enter");
    cx.update(|w, cx| {
        let keystroke = gpui::Keystroke::parse("enter").unwrap();
        w.dispatch_event(
            gpui::PlatformInput::KeyUp(gpui::KeyUpEvent { keystroke }),
            cx,
        );
    });
    cx.run_until_parked();
    assert_eq!(b.read_with(cx, |b, _| b.session.menu), Some(0));
}

#[gpui::test]
fn tree_tab_order_and_filter_composition(cx: &mut TestAppContext) {
    let (_dir, b, cx) = setup(cx);
    cx.simulate_keystrokes("ctrl-f shift-tab end enter");
    cx.run_until_parked();
    assert_eq!(b.read_with(cx, |b, _| b.session.tree.scope.clone()), "team");
    assert_eq!(body(&b, cx), "Decisions");
    cx.simulate_keystrokes("tab");
    let input = b.read_with(cx, |b, _| b.input.clone());
    assert!(cx.update(|w, cx| input.focus_handle(cx).is_focused(w)));
    cx.update(|w, cx| {
        input.update(cx, |f, cx| {
            f.replace_text_in_range(None, "te", w, cx);
            f.replace_and_mark_text_in_range(None, "🌲", Some(0..2), w, cx);
            assert_eq!(f.marked_text_range(w, cx), Some(2..4));
        })
    });
    cx.simulate_keystrokes("escape");
    assert_eq!(input.read_with(cx, |f, _| f.content.to_string()), "te");
    cx.update(|w, cx| {
        input.update(cx, |f, cx| {
            f.replace_and_mark_text_in_range(None, "あ", None, w, cx);
            f.replace_text_in_range(None, "am👩‍💻e\u{301}", w, cx);
        })
    });
    cx.simulate_keystrokes("backspace backspace");
    cx.run_until_parked();
    assert_eq!(b.read_with(cx, |b, _| b.session.query.to_string()), "team");
    cx.simulate_keystrokes("escape escape");
    assert!(cx.update(|w, cx| b.read(cx).focus.notes.is_focused(w)));
}

#[gpui::test]
fn failed_refresh_keeps_scope_and_retry_reloads_selected_bytes(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a");
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("team");
    cx.run_until_parked();
    let moved = dir.path().join("offline");
    fs::rename(&path, &moved).unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.error.is_some()));
    assert_eq!(body(&b, cx), "Decisions");
    fs::rename(&moved, &path).unwrap();
    fs::write(path.join("team/weekly.md"), [255]).unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.missing
        && b.session.preview.is_none()
        && b.session.catalog.failed.len() == 1));
}

#[gpui::test]
fn rapid_selection_and_superseded_work(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    b.update(cx, |b, cx| {
        b.select(Some(1), cx);
        let first = Arc::downgrade(&b.session.read.ticket);
        b.select(Some(0), cx);
        b.select(Some(1), cx);
        assert!(first.upgrade().is_none());
        b.refresh(cx);
        b.refresh(cx);
        b.picked = Some(dir.path().join("bad"));
        b.scan(false, cx);
        b.picked = Some(dir.path().join("b"));
        b.scan(false, cx);
    });
    cx.run_until_parked();
    assert_eq!(body(&b, cx), "Different vault");
    assert!(b.read_with(cx, |b, _| b.error.is_none() && b.progress.is_none()));
}
