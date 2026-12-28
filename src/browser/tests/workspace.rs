use super::*;
use crate::browser::{edit::Problem, view::Command};
use gpui::{
    InputEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, point,
};

pub(super) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing debug bounds for {selector}"));
    let pos = bounds.center();
    cx.update(|w, cx| {
        w.dispatch_event(
            MouseDownEvent {
                position: pos,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.dispatch_event(
            MouseUpEvent {
                position: pos,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
    });
    cx.run_until_parked();
}

fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.update(|w, cx| {
        w.dispatch_event(
            MouseMoveEvent {
                position: from,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.dispatch_event(
            MouseDownEvent {
                position: from,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        // Cross GPUI's drag threshold first, then move to the drop position.
        w.dispatch_event(
            MouseMoveEvent {
                position: point(from.x + px(12.), from.y),
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.dispatch_event(
            MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        w.dispatch_event(
            MouseUpEvent {
                position: to,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
    });
    cx.run_until_parked();
}

#[gpui::test]
fn compact_panels_follow_keyboard_and_return_focus(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    cx.simulate_window_resize(cx.window_handle(), size(px(480.), px(360.)));
    click(cx, "panels");
    cx.simulate_keystrokes("tab end");
    cx.run_until_parked();
    assert!(b.read_with(cx, |b, _| b.session.panel_scroll.offset().y < px(0.)));
    cx.simulate_keystrokes("escape");
    assert!(b.read_with(cx, |b, _| b.session.panels.is_none()));
    click(cx, "panels");
    cx.simulate_keystrokes("down tab enter");
    cx.run_until_parked();
    assert!(cx.debug_bounds("widget-note").is_some());
    assert!(b.read_with(cx, |b, _| b.session.panels.is_none()));
    assert!(!dir.path().join("a/.clin").exists());
}

#[gpui::test]
fn search_tiles_below_editor_then_floats_restores_and_docks(cx: &mut TestAppContext) {
    let (_dir, b, cx) = setup(cx);
    cx.simulate_keystrokes("ctrl-e ctrl-e");
    cx.run_until_parked();
    cx.simulate_keystrokes("ctrl-shift-f");
    cx.simulate_input("Personal");
    cx.run_until_parked();
    let bounds = |cx: &mut VisualTestContext, id: &'static str| cx.debug_bounds(id).unwrap();
    let draft = bounds(cx, "widget-note");
    let results = bounds(cx, "widget-notes");
    assert_eq!(results.left(), draft.left());
    assert!(results.top() >= draft.bottom());
    assert!((results.size.height - px(235.)).abs() < px(4.));
    click(cx, "float-widget-notes");
    let popup = bounds(cx, "popup-widget-notes");
    click(cx, "maximize-widget-notes");
    assert_eq!(
        bounds(cx, "widget-notes").size,
        bounds(cx, "workspace").size
    );
    click(cx, "maximize-widget-notes");
    assert_eq!(bounds(cx, "popup-widget-notes"), popup);
    let handle = bounds(cx, "titlebar-widget-notes");
    let note = bounds(cx, "widget-note");
    drag(
        cx,
        handle.center(),
        point(note.right() - px(20.), note.center().y),
    );
    assert!(cx.debug_bounds("popup-widget-notes").is_none());
    assert!(bounds(cx, "widget-notes").left() >= bounds(cx, "widget-note").right());
    b.read_with(cx, |b, _| {
        assert_eq!(
            b.session.search.as_ref().unwrap().query.as_str(),
            "Personal"
        );
        assert!(b.session.edit.is_some());
    });
}

#[gpui::test]
fn solo_widget_fills_workspace_then_pair_splits_half_and_resizes(cx: &mut TestAppContext) {
    let (_dir, _b, cx) = setup(cx);
    click(cx, "close-widget-folders");
    click(cx, "close-widget-note");

    let ws = cx.debug_bounds("workspace").unwrap();
    let notes = cx.debug_bounds("widget-notes").unwrap();
    assert!(cx.debug_bounds("widget-folders").is_none());
    assert!(cx.debug_bounds("widget-note").is_none());
    assert_eq!(ws.size, notes.size);

    click(cx, "panels");
    click(cx, "dock-widget-note");

    let notes = cx.debug_bounds("widget-notes").unwrap();
    let note = cx.debug_bounds("widget-note").unwrap();
    assert!(note.origin.x > notes.origin.x);
    assert!((f32::from(notes.size.width) - f32::from(note.size.width)).abs() < 2.);

    let splitter = cx.debug_bounds("splitter-3").unwrap();
    drag(
        cx,
        splitter.center(),
        point(splitter.center().x + px(180.), splitter.center().y),
    );
    let notes_after = cx.debug_bounds("widget-notes").unwrap();
    let note_after = cx.debug_bounds("widget-note").unwrap();
    assert!(notes_after.size.width > notes.size.width + px(120.));
    assert!(note_after.size.width < note.size.width - px(120.));
}

#[gpui::test]
fn titlebar_drag_and_drop_docks_vertical_swaps_and_docks_calendar(cx: &mut TestAppContext) {
    let (_dir, b, cx) = setup(cx);
    click(cx, "close-widget-folders");

    let titlebar = cx.debug_bounds("titlebar-widget-note").unwrap();
    let notes = cx.debug_bounds("widget-notes").unwrap();
    let bottom_zone = point(notes.center().x, notes.bottom() - px(30.));
    drag(cx, titlebar.center(), bottom_zone);

    let notes_v = cx.debug_bounds("widget-notes").unwrap();
    let note_v = cx.debug_bounds("widget-note").unwrap();
    assert!(note_v.origin.y > notes_v.origin.y);
    assert!((f32::from(notes_v.size.width) - f32::from(note_v.size.width)).abs() < 2.);
    assert!((f32::from(notes_v.size.height) - f32::from(note_v.size.height)).abs() < 2.);

    // Drag Note onto the center of Notes to swap positions.
    let titlebar = cx.debug_bounds("titlebar-widget-note").unwrap();
    drag(cx, titlebar.center(), notes_v.center());
    let notes_swapped = cx.debug_bounds("widget-notes").unwrap();
    let note_swapped = cx.debug_bounds("widget-note").unwrap();
    assert!(note_swapped.origin.y < notes_swapped.origin.y);

    // Calendar docks alongside browse widgets on desktop widths.
    cx.update(|w, cx| b.update(cx, |b, cx| b.command(&Command::Calendar, w, cx)));
    cx.run_until_parked();
    assert!(cx.debug_bounds("widget-calendar").is_some());
    assert!(cx.debug_bounds("widget-notes").is_some());
    assert!(cx.debug_bounds("widget-note").is_some());
}

#[gpui::test]
fn closing_note_widget_while_editing_saves_or_blocks_on_conflict(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/personal/weekly.md");
    cx.simulate_keystrokes("ctrl-e ctrl-e");
    cx.run_until_parked();
    cx.simulate_input("saved ");
    click(cx, "close-widget-note");
    assert!(cx.debug_bounds("widget-note").is_none());
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .ends_with("saved Personal")
    );

    click(cx, "panels");
    click(cx, "dock-widget-note");
    cx.simulate_keystrokes("ctrl-e");
    cx.run_until_parked();
    cx.simulate_input("conflict ");
    fs::write(&path, "external").unwrap();
    click(cx, "close-widget-note");
    assert!(cx.debug_bounds("widget-note").is_some());
    assert_eq!(
        b.read_with(cx, |b, _| b.session.edit.as_ref().unwrap().problem),
        Some(Problem::Conflict)
    );
}

#[gpui::test]
fn titlebar_button_floats_moves_resizes_raises_and_docks_popup(cx: &mut TestAppContext) {
    let (_dir, b, cx) = setup(cx);
    click(cx, "close-widget-folders");

    // Floating Note leaves Notes filling 100% of the tiled workspace behind it.
    click(cx, "float-widget-note");
    let ws = cx.debug_bounds("workspace").unwrap();
    let notes = cx.debug_bounds("widget-notes").unwrap();
    let popup = cx.debug_bounds("popup-widget-note").unwrap();
    assert_eq!(ws.size, notes.size);
    assert!(popup.size.width < ws.size.width);

    // Dragging the floating titlebar moves the popup freely.
    let titlebar = cx.debug_bounds("titlebar-widget-note").unwrap();
    drag(
        cx,
        titlebar.center(),
        point(
            titlebar.center().x - px(140.),
            titlebar.center().y - px(60.),
        ),
    );
    let moved = cx.debug_bounds("popup-widget-note").unwrap();
    assert!(moved.origin.x < popup.origin.x - px(100.));
    assert!(moved.origin.y < popup.origin.y - px(40.));

    // Dragging the bottom-right corner resizes the popup.
    let corner = cx.debug_bounds("resize-widget-note").unwrap();
    drag(
        cx,
        corner.center(),
        point(corner.center().x + px(90.), corner.center().y + px(70.)),
    );
    let resized = cx.debug_bounds("popup-widget-note").unwrap();
    assert!(resized.size.width > moved.size.width + px(60.));
    assert!(resized.size.height > moved.size.height + px(40.));

    // Floating a second section stacks it on top; clicking Note raises Note back to front.
    click(cx, "float-widget-notes");
    assert_eq!(
        b.read_with(cx, |b, _| b
            .session
            .workspace
            .floating
            .last()
            .unwrap()
            .widget),
        crate::browser::workspace::Widget::Notes
    );
    click(cx, "titlebar-widget-note");
    assert_eq!(
        b.read_with(cx, |b, _| b
            .session
            .workspace
            .floating
            .last()
            .unwrap()
            .widget),
        crate::browser::workspace::Widget::Note
    );

    // Clicking the titlebar float/dock button again docks Note back into the tiling layout.
    click(cx, "float-widget-note");
    assert!(cx.debug_bounds("popup-widget-note").is_none());
    assert!(cx.debug_bounds("widget-note").is_some());
    assert!(cx.debug_bounds("popup-widget-notes").is_some());
}
