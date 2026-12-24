mod filter;
mod navigation;
mod preview;
mod vault;

use clap::Parser;
use gpui::Focusable;
use gpui::{Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use std::path::PathBuf;

#[derive(Clone, Debug, Parser)]
#[command(version, about = "Browse saved Clin notes without changing the vault")]
struct Options {
    /// Existing Clin configuration
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,
    /// Existing vault (overrides the configured path)
    #[arg(long, value_name = "DIR")]
    vault: Option<PathBuf>,
}

fn main() {
    let options = Options::parse();
    gpui_platform::application().run(move |cx| {
        filter::bind(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(480.), px(360.))),
                ..Default::default()
            },
            move |window, cx| {
                window.set_window_title("Clin");
                let _ = options;
                let input = cx.new(|cx| filter::TextInput::new(cx));
                input.focus_handle(cx).focus(window, cx);
                input
            },
        );
        cx.spawn(async move |cx| {
            if opening.await.is_err() {
                eprintln!("Clin could not open a window. Check the display and graphics driver.");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}

#[test]
fn rejects_ambiguous_launch_options() {
    for args in [
        vec!["--vault"],
        vec!["--config", "a", "--config", "b"],
        vec!["--unknown"],
    ] {
        assert!(Options::try_parse_from(std::iter::once("clin-gui").chain(args)).is_err());
    }
}
