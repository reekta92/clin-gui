# clin-gui

Read saved [Clin](https://github.com/reekta92/clin-rs) notes in a native GPUI window.
Browse a folder and its descendants, filter by title or path, and jump to headings.
The desktop reader uses [clin-core](https://github.com/reekta92/clin-core) directly.
No terminal client, service, or sibling checkout is required.

![Clin reading the second Decisions heading in a disposable vault](docs/reader.png)

## Run on Linux

Install stable Rust with rustup. The checked-in toolchain file selects stable independently
of Clin's terminal toolchain. Tested with Rust 1.100.1, edition 2024. Ubuntu 24.04 build dependencies:

```sh
sudo apt-get install build-essential pkg-config clang cmake libfontconfig-dev libfreetype-dev \
  libxkbcommon-x11-dev libwayland-dev libvulkan-dev libxcb1-dev libxcb-xkb-dev \
  libx11-xcb-dev libssl-dev libzstd-dev
cargo build --locked
./target/debug/clin-gui --vault /absolute/path/to/existing-vault
```

Use a Wayland or X11 session with a working graphics driver, keyboard layout and system
fonts. Noto Sans and Noto Sans Mono are good defaults. **Open folder…** needs an
xdg-desktop-portal file chooser backend. Pass `--vault DIR` if no picker is available.

- Without arguments, Clin reads the existing profile or core defaults.
- `--config FILE` selects an existing Clin TOML profile. `--vault DIR` overrides its vault.
  Core expands configured and command-line paths; picker paths are literal.
- A failed switch leaves the current vault open. Reopen to reload configuration.
- Only public Markdown and text files admitted by the profile are listed. Configured sorting,
  pinned rows, skipped directories and the outline setting come from core.
- No edits, setup, migrations, recovery replay, vault registration, or persistent catalog.
  Refresh reads **saved** changes, not another app's unsaved buffers.

## Controls

| Key | Action |
| --- | --- |
| Ctrl+O / Ctrl+R / Ctrl+Q | Open folder / refresh / quit |
| Ctrl+F | Filter by literal title or relative path, not body |
| Tab / Shift+Tab | Next / previous control |
| Tree arrows, Enter | Move, expand or collapse; select folder scope |
| Up / Down, Home / End, Page Up / Page Down | Navigate results or scroll the reader |
| Enter in filter / results | Focus results / open reader |
| Ctrl+Shift+O, arrows, Enter | Choose and jump to a heading |
| Escape | Cancel composition, clear filter, dismiss headings or return to results |

In [compact mode](docs/compact.png), use **Folders** to show the tree and **Back** to
return from the reader. A removed selection stays empty until you select another note.
An incomplete refresh keeps the previous list except known failures. Retry after fixing access.

Markdown supports headings, paragraphs, emphasis, strong, strike, lists, task markers,
quotes, rules and code. Links, images, HTML and embeds are inert. Tables and unsupported
blocks display as source. Text files stay plain. Core rejects invalid or oversized reads
(16 MiB limit). Large or complex previews show a labelled excerpt of at most 32 KiB.
See [validation and limitations](docs/validation.md).

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
cargo tree --locked -i clin-core
```

`src/browser.rs` owns the current session and cancellable work; `src/browser/view.rs`
owns the controls and presentation. `src/vault.rs` calls core inspection APIs.
`src/navigation.rs` and `src/preview.rs` prepare tree rows and document blocks.
The GUI owns focus, selection and filter input. Any future editor needs a fresh baseline
and an explicit interactive startup path. Revisions, frontmatter, guarded persistence,
drafts and recovery remain core responsibilities.

GPL-3.0-only. The filter adapts GPUI 0.3.0's Apache-2.0
[`examples/input.rs`](https://docs.rs/crate/gpui/0.3.0/source/examples/input.rs);
see [LICENSE-APACHE](LICENSE-APACHE). No package publication or installers.
