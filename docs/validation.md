# Phase 3 validation

Linux development evidence, not release sign-off. GUI `eb22d3a` and connected terminal
`bb59b1a` pin [clin-core 7f263b9](https://github.com/reekta92/clin-core/commit/7f263b9eb861861e160d40304dcf647097dffc8d).
All tests and interactions below used disposable files. Do not use a personal vault.
For writing tests, isolate HOME and XDG roots as well as the profile. For example, after
building the app, reuse the reading fixture below with:

```sh
mkdir -p "$root/home" "$root/data" "$root/cache"
printf '[features]\ngoals = "disabled"\n' > "$root/profile/config.toml"
env HOME="$root/home" XDG_CONFIG_HOME="$root/profile" XDG_DATA_HOME="$root/data" \
  XDG_CACHE_HOME="$root/cache" ./target/debug/clin-gui \
  --config "$root/profile/config.toml" --vault "$root/a"
```

## Checks and interaction evidence

- Formatting, Clippy with warnings denied, 33 GUI tests, production dependency exclusion
  and locked debug/release builds passed. A standalone clean clone built offline with the
  populated Cargo cache and shared target directory. No path overrides or terminal install.
- Core: stable Clippy, Rust 1.90 locked tests and the packaged client probe passed.
  Terminal: `scripts/check.sh clippy test msrv` and `scripts/check_upstream.py` passed.
  The NAR serializer reproduced the previous dependency hash before computing the new
  one. Nix itself was unavailable; the derivation has not been built.
- GPUI tests use a controlled clock for two-second idle saves and five-second busy retry.
  Tests cover late input and undo during publication, failed checkpoint and cleanup,
  invalid header repair, title-only identity, filtering, refresh, conflicting quit,
  vault switch, stale search activation, UTF-16, marked input, clipboard, wrap and EOF.
  Core tests also cover scoped recovery, alias retargeting and post-publication sync errors.
- X11 on an isolated 1280×820 Xvfb screen, no DRI3. XTest selected the second team hit
  among duplicate titles at body line 4. Editing preserved the path, CRLF bytes, comments,
  custom YAML and trailing lines. Checked the 480×360 editor, Find and conflict controls.
  A read-only fixture (0555 directory, 0444 note) showed no inotify mutation events at the
  monitored vault, profile or local-data directories during search, source jump, refresh
  and quit. This was not a read-only mount.
- A separate connected CLI append invalidated the displayed version. A CLI write during
  a desktop checkpoint returned exit 5. Sending WM_DELETE_WINDOW saved the pending edit;
  the CLI read it back. An external edit instead blocked Ctrl+Q without replacing the file.
- Killed only the disposable GUI after observing its draft record with the working text.
  Relaunch and Recovery left the public file untouched. Clicking Apply restored the selected
  bytes and removed the record. This proves restart behavior after a visible checkpoint,
  not power-loss durability. The core tests separately wait for flush acknowledgement.

## Editor measurements

Ryzen 7 7840HS, Linux x86_64, 30 GiB RAM, tmpfs, Rust 1.100.1, GPUI 0.3.0. Warm
release builds on Xvfb. One run per size, one 64 KiB document with soft wrap enabled,
other files short. XTest injected 100 single characters with a 30 ms pause after each
observed change. XGetImage polled a body rectangle every ~2 ms. All 100 characters were
present after close. These measure input to changed pixels, not GPU frame times.

| Notes | Median | p95 | Max |
| ---: | ---: | ---: | ---: |
| 50 | 33.31 ms | 36.93 ms | 37.26 ms |
| 10,000 | 33.30 ms | 36.76 ms | 36.94 ms |

Before removing redundant checkpoint redraws p95 was ~67 ms. A separate 100-key sample
of Down in completed saved search results (10,000 notes) measured 35.81 ms p95. A
stress run changed the search twice across 128 files of 1 MiB each (8 KiB rows including
newlines). The final search reported 16,384 lines; process high-water RSS before opening
the hit was 258,036 KiB. An insertion over the size limit was rejected intact.

Still unverified: physical Wayland and X11 interaction, real IME and screen-reader output,
hardware scaling, macOS/Windows, cold runs, precise first-batch/cancellation and durable
checkpoint timings, active-search selection latency and long-run resource stability.
Earlier Phase 2 measurements below are historical reader results, not editor coverage.

# Phase 2 validation (historical)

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
