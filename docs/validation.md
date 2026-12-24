# Phase 2 validation

Linux development build, not a release qualification. Only synthetic notes were used.
The reader pins [clin-core d31bc0b](https://github.com/reekta92/clin-core/pull/1).
The terminal client still uses its own pin. Keep the GUI pin reachable if the core PR is squashed.

## Reproduce the reading flow

From this checkout, build with `cargo build --locked` and create disposable inputs:

```sh
root=$(mktemp -d)
mkdir -p "$root/profile" "$root/a/team" "$root/a/personal" "$root/b/team"
: > "$root/profile/config.toml"
printf '%s\n' '---' 'title: Meeting notes' '---' '# Decisions' 'First' \
  '## Details' '**Read this**' '# Decisions' 'Second' > "$root/a/team/weekly.md"
printf '%s\n' '---' 'title: Meeting notes' '---' 'Personal' > "$root/a/personal/weekly.md"
printf '%s\n' '# Other vault' 'Different saved content' > "$root/b/team/weekly.md"
printf '%s\n' '# Plain text, not a heading' > "$root/a/plain.txt"
printf 'Fixture: %s\n' "$root"
./target/debug/clin-gui --config "$root/profile/config.toml" --vault "$root/a"
```

1. Ctrl+F, type `team`, Enter twice. Confirm the full relative ID and the formatted body.
2. Ctrl+Shift+O, Down twice, Enter. The **second** Decisions block should be marked,
   including when both headings fit on screen.
3. From another shell, append a line to the fixture's `a/team/weekly.md`. Ctrl+R should
   show it without moving to the personal copy. Cancel the picker once, then switch to
   `b`. The ID is identical but only the other vault's saved content should appear.
4. Repeat with pointer navigation. Check compact Back, tree disclosure, scroll, retry,
   empty folders and removal. Quit and verify no new files, including hidden files.

## Evidence

- Local Linux: Rust 1.100.1, GNU binutils 2.47, Ryzen 7 7840HS, 30 GiB RAM.
  GPUI and gpui_platform 0.3.0; one Comrak 0.56.0. Linux Cargo metadata reported
  licenses for all resolved packages and only core outside crates.io. The dependency
  check excludes the terminal package, widgets and plugin hosts. Core itself includes
  rquickjs for its existing functionality; the reader never evaluates note content.
- Formatting, Clippy with warnings denied, locked build, release build and 15 tests passed
  locally. The tests cover option parsing, literal picker paths, hidden and
  disallowed aliases, partial results, progress, selection, stale work, config retry,
  unreadable files, oversized notes, pending recovery, composition, navigation and Markdown.
  GPUI tests use actual test windows, simulated input, geometry and scroll anchors.
- Core: regression reproduced before the fix. Locked Rust 1.90 tests, stable Clippy,
  consumer packaging probe, clin-rs upstream compatibility probe and host Clippy/test/MSRV
  gates passed. No terminal source or pin change.
- Native Wayland on niri 26.04, DISPLAY unset: window mapped, configured at 936×1014,
  presented buffers and exited via compositor close. X11 backend also opened on XWayland.
- X11 on isolated Xvfb (1280×820 screen, no DRI3): XTest keyboard and pointer input,
  duplicate-heading jump, external edit, refresh, GTK portal cancellation and switch to
  a read-only second directory, Ctrl+Q and portal failure with direct vault launch.
  A dead acute accent followed by e produced é in the filter. Light and dark appearance
  observed. Screenshots: [1200×780](reader.png), [720×600](compact.png).
  GPUI tests also exercise 1280×800, resizing and simulated 2× scale.
- CI builds on Ubuntu 24.04 and makes best-effort native macOS/Windows compile checks.
  [Check runs](https://github.com/reekta92/clin-gui/actions/workflows/check.yml)
  are the source of truth for each commit. Compile success does not imply desktop support.

## Local measurements

Release build at `4db6610`, Xvfb, warm temporary files. Three launches per size.
Each Markdown file held one heading and eight short paragraphs (~280 bytes), in nested
folders of 100 files. Timings in milliseconds, rounded. X11 pixel polling (~3 ms interval)
observed toolbar, selected row, final layout without progress and a changed preview
heading. These are end-to-end observations, not isolated filesystem or parser timings.

| Notes | First paint / rows | Final view | Selection p95 | Preview p95 | No-match filter | Quit during refresh | Peak RSS MiB |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 625 / 626 | 626 | 50 | 50 | 63 | 64 | 283 |
| 50 | 576 / 576 | 576 | 49 | 50 | 29 | 115 | 261 |
| 50 | 344 / 344 | 344 | 50 | 50 | 32 | 64 | 223 |
| 10000 | 279 / 279 | 435 | 33 | 33 | 32 | 64 | 228 |
| 10000 | 279 / 279 | 434 | 33 | 34 | 62 | 64 | 228 |
| 10000 | 293 / 293 | 448 | 32 | 33 | 32 | 165 | 228 |

Each p95 used 30 alternating Up/Down transitions after indexing. A separate 30-transition
sample during 15 rescans of 10,000 notes measured 38 ms p95 to selection. Thirty idle
seconds consumed 11 process CPU ticks; this is not a frame count. During the six runs,
inotify recorded no create, delete, rename, attribute, modification or write-close events
under the monitored vault and profile roots. Paths, types, permissions, mtimes and bytes
also matched afterward. Runs included missing implicit config and a pending recovery
fixture. OS graphics/font caches outside these roots were excluded.

## Remaining sign-off

Repeat the full interaction flow on a physical X11 desktop and on Wayland, including
wheel input, maximized layout, hardware scaling, a full IME and screen-reader output.
Virtual X11 and synthetic GPUI checks do not prove these. Cold-cache timings, separate
enumeration/parse costs, frame counts and long-run descriptor/memory stability across
switches have not been established. A synchronous core filesystem call cannot be
interrupted mid-call. There is no watcher; refresh explicitly after saving elsewhere.
