# Signal workspace validation

Linux GPUI build `b48c125`, Rust 1.101.0. Same lockfile and engine revisions as
Phase 5. All vault interactions below used synthetic data.

- Passed formatting, locked Clippy with warnings denied, 69 default tests, debug
  and release builds and the inverse core tree check. The one ignored load test
  also passed separately: `cargo test --release --locked visual_load_budgets -- --ignored`.
- On isolated Xwayland, checked both appearances at 1200×780, 936×680 and
  480×360. See the [editor with saved references](signal.png) and
  [compact Search](signal-compact.png). With seven notes in four folders, searching
  for `ebb tide` returned six lines. All seven file checksums stayed unchanged
  and no `.clin` appeared before editing.
- Confirmed first-edit disclosure, Find selecting only `harbor`, and the saved
  query surviving float, maximize, restore and a right-edge drop. At minimum width,
  switched between Editor and Search and used End to scroll to Refresh in Panels.
- Regression tests cover the editor's checkpoint and save states, conflict on
  pane closure, docking and keyboard focus, and UTF-8 highlight boundaries.
- A separate native Wayland startup check on headless Gamescope confirmed the
  480×360 minimum and frame submission. Input checks used Xwayland.

Direct Wayland input, assistive technology and live terminal interoperability
were not retested. The 35-state [interactive reference](mockups/signal.html)
uses sample data, not the native storage or input paths.

# Phase 5 validation (historical)

Linux development evidence for GUI `1cb1788` and terminal `97292c9c`, not a release.
Initial interaction checks used development builds through `11f835c`. Performance
measurements used `11f835c` except for the final stroke painting probe on `1cb1788`.

The two lockfiles resolve each of these dependencies to exactly the same Git commit:

| Dependency | Development revision |
| --- | --- |
| clin-core | [8c24e17](https://github.com/reekta92/clin-core/commit/8c24e170dceff9240abd6436c9d3167df33bed76) |
| graf-engine | [8cf211b](https://github.com/reekta92/graf/commit/8cf211b29b03982d68564405a3f9ee2b056f91c0) |
| pinstar-engine | [8174dc5](https://github.com/reekta92/pinstar/commit/8174dc5bd6725100e45429ca5e9e8cfe915b8b71) |
| draw-rs-engine | [527b0f6](https://github.com/reekta92/draw-rs/commit/527b0f6309932a386372d2c93bd343a3e3d2faa6) |

## Checks and interaction evidence

- Clean local clone outside the workspace: formatting, Clippy with warnings denied,
  locked tests (66 passed, one ignored), release build and inverse core tree passed.
  Offline Cargo used a populated cache and shared target directory, without path
  overrides. Ran the ignored load probe separately in release mode. Production
  dependency checks found no terminal client or terminal UI in the GUI, and no
  GPUI or terminal frontend under any of the three engines.
- Each upstream passed workspace tests, Clippy and independent package verification
  for its engine. Core passed Rust 1.90 tests (253 passed, one ignored), stable
  linting and the packaged consumer probe. Terminal passed `scripts/check.sh`
  (813 tests passed, 12 ignored) and all four `scripts/check_upstream.py` runs.
- GPUI tests cover the editor save barrier, delayed input and conflicts before
  switching to Bases, disabled features after profile reload, duplicate titles,
  changing a property's type, stale note and Base bytes, empty vs cleared values,
  Canvas extension fields and all-zero positions over undo and two saves, reference
  swaps to aliases, A → B → A, malformed documents and failed Draw departure.
- Disposable vaults with separate HOME and XDG roots, writing goals disabled.
  Two notes titled Weekly had 2 and 1 points. Editing the team note to 3 in GPUI
  changed the CLI sum of `note.points * 2` from 6 to 8. The Base revision did not
  change. Both projections resolved `team/Index.md` → `team/Weekly.md`.
- XTest on Xvfb created a board with text and a relative `../team/Weekly.md`
  reference and a v2 drawing with a stroke, rectangle and label. CLI validated
  both. With local edits pending, CLI additions using `--if-match` made both GUI
  saves report **Conflict**. Disk retained the exact CLI bytes; refresh offered
  Stay, Save and continue, or Discard and continue.
- On separate fixture copies, a pseudo-terminal probe caught `tui --open` sending
  visual files to Markdown autosave. After the terminal fix, reopening kept the
  JSON intact. Moving the board node and drawing another stroke in the TUI kept
  existing IDs and order. The GUI reopened both, a clean Ctrl+S preserved exact
  bytes and CLI validation saw three nodes and five items. CLI writes using the
  pre-TUI revisions returned `stale_revision` without changing either file.
- With write bits removed from vault and profile, opened, refreshed and selected
  in all four workflows. Inotify saw no changes under those directories. Names,
  sizes, modes, modification and change times matched before/after; no `.clin`.
  Sampled 1200×780, 720×600 and 480×360 windows. These were permission bits and
  virtual X11, not a read-only mount or a physical display.

## Warm release measurements

Rust 1.100.1, GPUI 0.3.0, Ryzen 7 7840HS, Linux x86_64, tmpfs. For the worker
probe run `cargo test --locked --release visual_load_budgets -- --ignored --nocapture`.
One run, milliseconds. Includes constructing rows and positions, **not** painting.
Graf cap disabled, orphans included. Dynamic layout runs at most 32 steps.

| Notes | Graph | Base |
| ---: | ---: | ---: |
| 0 | 0.07 | — |
| 1 | 1.15 | — |
| 50 | 2.62 | 1.93 |
| 500 | 58.44 | — |
| 501 | 54.89 | — |
| 1,000 | 183.65 | — |
| 1,001 (static) | 43.24 | — |
| 5,000 (static) | 226.76 | 140.80 |
| 10,000 (static) | 478.66 | 273.85 |

Loading, validating and preparing a 1,000-node board took 4.95 ms; a single
100,000-point stroke took 29.11 ms. The probe checks counts and finite graph
positions, rejects an already-canceled request and checks for no vault initialization.

Xvfb 1280×820, 1200×780 window, software rendering. XTest and XGetImage,
polling about every 2 ms, with a 30 ms pause after each observed change.
100 actions per row. Times are input to changed pixels, not GPU frame durations.

| Action | p50 (ms) | p95 (ms) | Max (ms) |
| --- | ---: | ---: | ---: |
| Graph list Up/Down, 50 notes | 33.92 | 35.84 | 36.73 |
| Graph list Up/Down, 5,000 notes | 33.90 | 36.41 | 37.73 |
| Graph list Up/Down, 10,000 notes | 34.00 | 36.43 | 45.81 |
| Pan, 1,000-node Canvas | 35.05 | 48.25 | 50.16 |
| Pan, 100,000-point drawing | 35.36 | 50.51 | 53.51 |

Both pan probes alternated 30-pixel pointer movements with the button held,
canceled with Escape, then checked Ctrl+S preserved exact bytes without creating
`.clin`. The drawing used a smooth sampled curve. At `11f835c` its pan p95 was
109.84 ms. Skipping adjacent samples closer than 0.25 logical pixels **only in
the painter** more than halved median latency (98.22 → 35.36 ms). The new p95
missed the 50 ms target by 0.51 ms. Large jagged strokes and extreme zoom can
still require the full path.

Graph button click to visible Fit control (including reload) took a median
38.92 ms with 50 notes and 665.00 ms with 10,000 notes over 50 reopenings per
size. The three 5,000-note timings were 370.38, 368.52 and 346.90 ms. This is
not the same task as selecting in a loaded list. Idle CPU over three seconds
in Graph was 0, 1 and 2 process ticks respectively at 100 ticks per second
for 50, 5,000 and 10,000 notes.

Across 50 Graph open/close cycles, threads and descriptors stayed at 65 and
71. RSS after cycles 1 / 10 / 25 / 50 (MiB rounded):

| Notes | 1 | 10 | 25 | 50 | High water |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 292 | 293 | 294 | 294 | 294 |
| 10,000 | 401 | 538 | 541 | 560 | 564 |

Memory grew substantially early in the large run and did not return to its
initial level. Profile retained memory before claiming a steady-state budget.
These are single runs. They do not establish an improvement over the Phase 4
Commands/editor numbers below; those measurements covered different actions.

## Outstanding before release

- Physical X11 and Wayland, real IME and screen reader behavior, both themes,
  high DPI, minimum floating sizes, full keyboard/pointer matrix, and macOS
  and Windows probes. No real read-only mount or network traffic capture.
- Still needed: repeated vault-switch resource measurements, GPU frame timings,
  cancellation mid-load at maximum size, repeat Phase 4 inputs on both builds
  and the full fault-injection matrix. Unsaved boards and drawings have no
  crash recovery.
- No registry publication, installer, Nix build or release sign-off. The terminal
  Nix hashes were calculated but the derivation wasn't run. Keep candidate
  commits reachable. Recheck lockfiles, packaging and both clients after upstream
  revisions change. Roll back a failing consumer, not users' documents or journals.

# Phase 4 validation (historical)

Linux development evidence, not release sign-off. GUI `14c382a` (workflows) and
`c5c8f84` (including workspace changes) and terminal `4c4241b1` use the same
[clin-core a74d8f6](https://github.com/reekta92/clin-core/commit/a74d8f67085a98e01e0d947e84ee2ad073273efa).
Keep that commit reachable. If replaced, update both lockfiles and the terminal Nix
hash and repeat the paired checks.

## Checks and interaction evidence

- GUI `c5c8f84`: stable formatting and Clippy with warnings denied, 55 tests,
  locked debug and release builds and the production dependency exclusion passed.
  Used an independent local clone outside the workspace with offline Cargo, a
  populated cache and shared target directory. No path overrides or terminal install.
- Core: stable formatting and Clippy, locked Rust 1.90 tests (251 passed, one ignored)
  and the packaged client probe passed. Terminal: `scripts/check.sh clippy test msrv`
  and `python3 scripts/check_upstream.py ../clin-core` passed. The NAR serializer
  reproduced the previous hash before calculating the new one. Nix was unavailable.
- GPUI tests cover the editor-to-Calendar save barrier and conflict refusal, palette
  composition and stale actions, profile merge and conflicts, template input changes,
  collisions and duplicate submission. Calendar tests include a corrupt store,
  retargeted paths, stale note and store revisions, repeated titles, many-to-many
  links, return to an occurrence, series deletion and retrying only the failed link.
  The connected CLI regression rejects link writes through note aliases.
- Before the workspace changes, XTest on Xvfb exercised sorting and Monday week
  start, a Meeting template with inherited and unknown variables, scheduling a local
  event and opening a linked note. The connected CLI read back the event ID and the
  same ID in `team/intro.md`. Checked views at 1280×820, 720×600 and 480×360,
  including keyboard scrolling to offscreen form controls.
- On `c5c8f84`, XTest at 1280×820 exercised Commands, Settings cancellation, empty
  Templates, Calendar, Agenda, saved search and quit without a `.clin` directory.
  A second fixture previewed a template with a typed property, inherited variable
  and unknown placeholder, then discarded the form on quit. Both runs used 0555
  vault directories and 0444 files, **not** a read-only mount. Inotify reported
  no mutations under the vault, HOME or XDG config, data, state and runtime roots.
  Bytes, modes and mtimes there matched after exit. The separate graphics/font cache
  was excluded. Tracing the app and its threads with `strace -f` showed only Unix
  sockets, no IPv4 or IPv6 sockets. This is not a network sandbox.

## Reproduce safely

Build both binaries before changing their environment. Use the disposable two-vault
fixture under **Reproduce the reading flow** below. In a subshell, isolate **both**
clients and disable goals before testing writes:

```sh
test -d "${root:?Create the disposable fixture first}/a/team" || exit 1
export HOME="$root/home" XDG_CONFIG_HOME="$root/profile" XDG_DATA_HOME="$root/data"
export XDG_CACHE_HOME="$root/cache" XDG_STATE_HOME="$root/state"
mkdir -p "$HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME"
printf '[features]\ngoals = "disabled"\n' > "$root/profile/config.toml"
./target/release/clin-gui --config "$root/profile/config.toml" --vault "$root/a"
```

Check inspection before adding any templates. For a writable run, create
`a/.clin/templates/Meeting.toml` in the fixture with the following content and put
`team = "North"` under `[variables]` in `a/.clin-template.toml`:

```toml
name = "Meeting"
[title]
template = "Weekly"
[frontmatter]
count = 2
[content]
template = "{team} {date} {time} {unknown}"
```

Select `team`, preview and create `team/Weekly.md` on a case-sensitive filesystem.
Edit the body and open Calendar
immediately. Schedule a local event, open the linked note and go back to Calendar.
Run the connected CLI with the same `--config` and `--vault` and compare
`notes get team/Weekly.md --source` with `calendar events list`. Check the ID,
not just the title. Repeat creation to check collision refusal.

## Warm release measurements

GUI `c5c8f84`, Rust 1.100.1, GPUI 0.3.0, Ryzen 7 7840HS, Linux x86_64, tmpfs,
Xvfb 1280×820. One wrapped 64 KiB body, remaining notes short. XTest sent 50
pairs of `e` and Backspace in Commands and 100 insertions at the start of the
body, pausing 30 ms after each observed change. XGetImage polled the input area
roughly every 2 ms. All 100 inserted characters were present on disk after quit
at each size. Times are input to changed pixels, not GPU frame durations.

| Notes | Input | p50 | p95 | Max |
| ---: | --- | ---: | ---: | ---: |
| 50 | Commands | 46.72 ms | 50.35 ms | 53.10 ms |
| 50 | Editor | 45.64 ms | 51.03 ms | 52.48 ms |
| 10,000 | Commands | 45.80 ms | 49.98 ms | 52.37 ms |
| 10,000 | Editor | 46.26 ms | 50.33 ms | 51.95 ms |

**The p95 target of less than 50 ms was missed in three of four samples.**
One run per size is insufficient to distinguish small differences near this threshold.

Three warm returns per size from Commands → Back to Calendar with an empty agenda.
Both columns measure from Enter, not from completion of the previous column.
Readiness was detected by matching pixels for **New event** and **Manage note events**.

| Notes | Agenda usable (ms) | Note links ready (ms) |
| ---: | --- | --- |
| 50 | 37.91, 53.30, 45.61 | 38.03, 53.39, 45.70 |
| 10,000 | 86.24, 50.08, 49.46 | 308.16, 306.02, 306.45 |

## Remaining checks and rollback

The full two-vault demo has not been repeated end-to-end with both keyboard and
pointer on the latest workspace. The Folders title can crowd its controls when
four panels are tiled. Recheck compact layouts, both themes, large text and 2×
scaling. Physical X11, Wayland, real IME and screen-reader output, macOS/Windows,
cold runs, long-running resource use and the full fault-injection matrix remain
unverified.

Stop on unexpected writes, private data exposure, stale overwrites, duplicate saves
or lost edits. Disable the affected entry point or revert the app to a reviewed
build. Preserve all user files, profile, calendar and recovery data. Never delete
`.clin` or roll back a user's saved data.

# Phase 3 validation (historical)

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
