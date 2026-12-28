use super::Field;
use gpui::{Bounds, ClipboardItem, EntityInputHandler, TestAppContext, prelude::*, px, size};

#[test]
fn literal_highlights_use_original_grapheme_boundaries() {
    let source = "İ CAFÉ café e\u{301}";
    let hits = |q| {
        super::match_ranges(source, q)
            .into_iter()
            .map(|r| &source[r])
            .collect::<Vec<_>>()
    };
    assert_eq!(hits(" Café "), ["CAFÉ", "café"]);
    assert_eq!(hits("i"), ["İ"]);
    assert_eq!(hits("e"), ["e\u{301}"]);
    assert!(hits(" ").is_empty());
    let pair = "🇫🇷🇫🇷";
    assert_eq!(super::match_ranges(pair, "🇫"), vec![0..8, 8..16]);
}

#[gpui::test]
fn wrapped_body_maps_platform_ranges_and_keeps_context_at_eof(cx: &mut TestAppContext) {
    let text = format!("🦀{}\n", "word ".repeat(120));
    let end = text.encode_utf16().count();
    let (field, cx) = cx.add_window_view(|w, cx| {
        let field = Field::new(text, false, true, false, true, cx);
        field.focus.focus(w, cx);
        field
    });
    cx.simulate_window_resize(cx.window_handle(), size(px(480.), px(360.)));
    cx.run_until_parked();
    cx.update(|w, cx| {
        field.update(cx, |field, cx| {
            let rects = field.selection_bounds_for_range(0..end, Bounds::default(), w, cx);
            assert!(rects.len() > 1);
            let point = field
                .bounds_for_range(2..2, Bounds::default(), w, cx)
                .unwrap()
                .origin;
            assert_eq!(field.character_index_for_point(point, w, cx), Some(2));
            field.set_selected_text_range(std::ops::Range { start: 6, end: 2 }, w, cx);
            assert!(field.selected_text_range(false, w, cx).unwrap().reversed);
        })
    });
    cx.simulate_keystrokes("ctrl-end");
    cx.run_until_parked();
    cx.update(|w, cx| {
        field.update(cx, |field, cx| {
            let end = field
                .bounds_for_range(end..end, Bounds::default(), w, cx)
                .unwrap();
            assert!(end.top() > px(0.) && end.bottom() <= px(360.));
            assert_eq!(field.current_line(), 2);
        })
    });
}

#[gpui::test]
fn unwrapped_unicode_paste_and_grapheme_delete_are_undoable(cx: &mut TestAppContext) {
    let (field, cx) = cx.add_window_view(|w, cx| {
        let field = Field::new(String::new(), false, false, false, false, cx);
        field.focus.focus(w, cx);
        field
    });
    let text = format!("{}\n\t👩‍💻e\u{301}", "x".repeat(500));
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(text.clone())));
    cx.simulate_keystrokes("ctrl-v backspace backspace");
    assert!(field.read_with(cx, |field, _| field.buffer.text.ends_with("\n\t")));
    cx.simulate_keystrokes("ctrl-z ctrl-z");
    assert_eq!(
        field.read_with(cx, |field, _| field.buffer.text.clone()),
        text
    );
    cx.simulate_keystrokes("ctrl-z");
    assert!(field.read_with(cx, |field, _| field.buffer.text.is_empty()));
    cx.simulate_keystrokes("ctrl-shift-z ctrl-home end");
    cx.run_until_parked();
    cx.update(|w, cx| {
        field.update(cx, |field, cx| {
            let caret = field
                .bounds_for_range(500..500, Bounds::default(), w, cx)
                .unwrap();
            assert!(caret.left() >= px(0.) && caret.right() <= w.viewport_size().width);
            assert_eq!(
                field.character_index_for_point(caret.origin, w, cx),
                Some(500)
            );
        })
    });
}
