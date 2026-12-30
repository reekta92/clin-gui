# clin-gui

Read, search and edit [Clin](https://github.com/reekta92/clin-rs) notes in a native GPUI
window. Create notes from templates, link events, query Bases, explore the note graph,
edit Canvas boards and sketch drawings.
The desktop app uses [clin-core](https://github.com/reekta92/clin-core) directly.
No terminal client, service, or sibling checkout is required.

![Signal workspace: editing The first ferry above saved matches for “ebb tide” in a sample vault](docs/signal.png)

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
- A failed switch leaves the current vault open. Use **Settings → Reload profile** to
  pick up external configuration changes. Refresh only rereads saved data.
- Notes lists only public Markdown and text files admitted by the profile. Configured sorting,
  pinned rows, skipped directories and the outline setting come from core.
- Browsing and searching do not initialize or write to the vault. No startup migrations,
  draft replay, vault registration or persistent catalog. Refresh reads saved files.
  Editing notes, recovery, saving events, changing links, applying property edits and
  creating or saving visual files can write to the vault. Applying settings writes to
  the shared profile.

## Arrange the workspace

Use **Panels** to open or focus a pane. Use Tab or Up/Down to move through
the menu, Enter to choose and Escape to return to the Panels button. To switch
vaults, click the vault name or press Ctrl+O.

- Drag a tiled pane by its header. Drop at an edge to split the space or in the
  center to swap panes. The highlighted area shows the destination.
- Drag a divider to resize. Double-click it for an even split. Double-click a tiled
  header to maximize or restore that pane.
- Choose **Float** on Search to move it over the draft. Choose **Dock** to put it
  back below the note, or drag it to an edge. The search query stays with the pane.
- **Panels → Reset layout** returns to automatic sizing. By default, the folder
  rail hides below 1020 px. Below 760 px, use **Editor** and **Search** to switch
  [one pane at a time](docs/signal-compact.png). Reopen **Folders** from **Panels**.

## Controls

| Key | Action |
| --- | --- |
| Ctrl+O / Ctrl+R / Ctrl+Q | Open folder / refresh / quit |
| Ctrl+Shift+P | Open or dismiss Commands |
| Ctrl+E | Edit the selected saved note. Confirm the first time in each vault. |
| Ctrl+S / Ctrl+Enter | Save / finish editing and return to reading |
| Ctrl+F | Filter title or path in the reader; find in the working body while editing |
| F3 / Shift+F3 | Next / previous matching line, wrapping around |
| Ctrl+Shift+F | Search saved bodies in the filtered folder and descendants |
| Ctrl+Shift+R | Review recovery records from the reader |
| Ctrl+A / C / X / V | Select all / copy / cut / paste in a field |
| Ctrl+Z / Ctrl+Shift+Z | Undo / redo in the focused title or body |
| Ctrl+Left / Right, Ctrl+Home / End | Move by word or to a document boundary. Hold Shift to select. |
| Tab / Shift+Tab | Next / previous control |
| Tree arrows, Enter | Move, expand or collapse; select folder scope |
| Up / Down, Home / End, Page Up / Page Down | Navigate results or scroll the reader |
| Enter in filter / results | Focus results / open reader |
| Ctrl+Shift+O, arrows, Enter | Choose and jump to a heading |
| Escape | Cancel composition, clear filter, dismiss headings or return to results |

In compact mode, **Back** returns from the reader to the list.
A removed selection stays empty until you select another note.
An incomplete refresh keeps the previous list except known failures. Retry after fixing access.

Markdown supports headings, paragraphs, emphasis, strong, strike, lists, task markers,
quotes, rules and code. Links, images, HTML and embeds are inert. Tables and unsupported
blocks display as source. Text files stay plain. Core rejects invalid or oversized reads
(16 MiB limit). Large or complex previews show a labelled excerpt of at most 32 KiB.
See [validation and limitations](docs/validation.md).

## Commands and shared settings

Choose **Commands** or press Ctrl+Shift+P. Type part of a command name, use Up/Down
and Enter, or click a result. Escape closes the list without running anything. The
query is separate from note search. Only actions available in the current context
appear. If the profile disables or deletes `features.templates` or `features.calendar`,
the desktop hides that feature and rejects commands for it.

**Settings**, **Templates** and **Calendar** open in the same window. When leaving
the editor, Clin finishes saving the latest text and cleaning up its draft first.
A conflict blocks the switch. Unsaved form changes live only in memory. Tab and
Shift+Tab move between controls. Escape backs out; confirm before discarding changes.

In **Settings**, check the profile name, then select a value to cycle through its
choices. Choose Title or Modified, ascending or descending, whether to put pinned
notes first, soft wrap for the next editor and Sunday or Monday as the first day of
the week. **Apply** saves changes for all clients using this profile. It can create
a missing default profile but does not register or switch the active vault.

Changes to unrelated fields merge. If another client changed the same field, compare
the proposed value before choosing **Reload profile**. Reload discards staged changes.
If the profile was saved but could not be activated, fix access and reload, not Apply.

## Bases, Graph, Canvas and Draw

Open **Commands** (Ctrl+Shift+P) or use the workspace buttons. The profile's
`[features]` settings `bases_view`, `graph_view`, `canvas_view` and `draw_view` control
availability. File pickers start in the selected folder. Use **Whole vault** to widen
the search. Ctrl+F focuses Find; Enter runs it. Use Up/Down in the list and Enter
to open a file or linked note. **Back to …** in Commands reopens the saved view
and looks up the previous selection by path or object ID. Ctrl+R reloads from disk.

- **Open Base** selects a `.base` file. Choose a saved view. Cards and Kanban use a
  list preview; unsupported views aren't editable. Select a Markdown row and choose
  **Edit** beside a property. **Apply to note** writes that one value immediately;
  **Clear property** removes the key. Neither changes the Base definition. Formulas,
  file metadata, compound values and multiline properties are read-only.
- **Graph** shows saved links and embeds between notes. Check paths when titles
  match. **To** and **From** focus neighbors. The profile's Graf filters and node
  limit apply; `max_node = 0` removes the cap. Above 1,000 displayed notes the
  layout is static. Panning and selection never edit notes or save a layout.
- **New Canvas** / **Open Canvas** use native `.canvas` files. Add text or a note
  by vault path. Select a node, choose **Connect**, select another node and apply
  a label. Drag a node to move it or its lower-right handle to resize it. **Move**
  takes offsets; **Resize** takes width and height. Links are inert. Missing note
  references can't be opened. No auto-layout, import or `.pinstar` migration.
- **New Drawing** / **Open Drawing** use native v2 `.draw` files. Choose a color
  for new marks, use Pen, Rectangle or Line, or add text. **Enter points** accepts
  world coordinates such as `10,20 30,40`. Use Select to move or delete an item.
  Existing arrows, ellipses and diamonds display but have no creation tools.
  Unsupported versions and unknown fields are rejected, not converted.

In narrow widgets, switch between **Items and details** and **Show workspace**.
Zoom around the pointer with the wheel, use **Pan** with the arrow keys or drag,
and choose **Fit** to see everything. Escape cancels a gesture or form first.
Text fields are single-line (4,096-byte input limit). Spatial labels preview the
first line. Editing never saves a truncated preview.

### Saving boards and drawings

**Create** writes an empty file once. Enter the full vault-relative path, including
the suffix, in an existing public folder. Clin won't create folders, follow symlinks
or replace an existing file on creation. Documents must fit within 16 MiB.

**Save** (Ctrl+S) writes subsequent edits. **There is no autosave or crash recovery
for unsaved boards and drawings.** Outside a field, Ctrl+Z and Ctrl+Shift+Z undo
and redo completed changes. History is limited to 40 changes and a 32 MiB undo
budget measured in encoded bytes. A successful save clears history.

Before leaving dirty work, finish any open form, then save, discard or stay.
If another client changed the file, Clin keeps your work and refuses to overwrite
the saved copy. Use **Copy local JSON** to keep a separate copy before discarding
and refreshing. If publication is uncertain, check the file and recovery status
before another write. Never delete recovery records to unblock a save.

## Create a note from a template

1. Open **Templates** or run **New note from template**. Choose an existing folder
   and check the filename when two templates share a name.
2. Leave the title blank to use the template, or enter a literal title. **Preview**
   shows the destination and generated Markdown, including frontmatter. Folder
   variables come from inherited `.clin-template.toml` files. Unknown variables stay
   literal and trigger a warning.
3. **Create note** writes the approved source with the preview's timestamps. The
   preview shows at most 8 KiB; the saved source can be up to 16 MiB. If the inputs
   changed, reload and preview again. If the path exists, change the title and
   preview again. Clin won't overwrite it, add a suffix or create missing folders.
4. Use **Show created note** if a filter hides the result. The note opens for
   reading. **Edit** still requires normal consent and editor limits apply.

Templates must already exist in `.clin/templates/*.toml`. This app doesn't install
or edit templates. A writing-goals warning after creation does not mean creation failed.

## Calendar and note links

**Month** shows six weeks. Use arrows to move by day or week. **Agenda** covers 30
days from the selected date; use Up/Down to select a row. Enter opens details,
Page Up/Down changes period and **Today** returns to the current date. Escape goes
back one level. A partial-results warning means some occurrences may be missing
(limits: 4,096 per series and 10,000 per period). Note links load separately.

- **New event** creates a local event. Use `YYYY-MM-DD` for all-day dates; the end
  is exclusive. For example, a one-day event on June 1 ends June 2. Use
  `YYYY-MM-DDTHH:MM` for system-local times or include an offset. An optional
  RRULE defines recurrence. Form fields are single-line, up to 4,096 bytes each.
- Edits and deletions affect the **entire series**. Cached remote and conflicted
  events are read-only. There is no network sync, calendar import or export.
- Open Calendar with a saved Markdown note selected. In event details, **Link** or
  **Unlink** changes that note's `calendar-events` property. Only direct, public
  Markdown paths are writable. One note can link to several events and vice versa.
  Open a linked path to read it; **Back to Calendar** returns to the occurrence.
- Deleting a series leaves references in notes. **Manage note events** can remove
  missing references. Unlinking never deletes an event.
- **Schedule note** saves the event first, then links the note. If you see **Event
  saved; note not linked**, reload and review both targets, then use **Retry link**.
  Do not create the event again.

If another writer is busy, wait before retrying. Review pending drafts in **Recovery**.
If a revision changed, reload and review the saved data. If a write's outcome is
uncertain, inspect the destination before retrying.

## Editing and recovery

Editing replaces the preview with a title field and a source body. Enter moves from the
title to the body. Changing the title does not rename the file. Core preserves the header
and applies the profile's managed-property rules. The editor follows `editor.soft_wrap`.
It accepts bodies up to 1 MiB, lines up to 8,192 bytes and a single-line title. Oversized
pastes are rejected as a unit. Undo history is bounded per field (2,048 changes or 4 MiB
of deltas). Only one existing public `.md` or `.txt` file can be edited at a time.

**Changes autosave after two seconds without typing.** Unsaved input is also checkpointed
as private **plaintext** in `.clin/document-recovery-v2`. **Unsaved** means the latest
change is not yet protected. **Draft checkpointed** means the draft is protected
against forced termination, but the note on disk is still out of date. Wait for
**Saved** before expecting another client to see the change. The terminal client can
apply valid drafts automatically after the desktop releases its lease. Writing goals, when
enabled, also update local state. Selecting another note, switching vaults, Done, Back and
closing the window all wait for the latest save and cleanup.

If another client changed the file, autosave stops. Compare **Review disk** with your
working text. **Copy changes** copies the title and body, not the YAML. **Keep editing**
cancels the pending departure. Confirmed **Discard** removes this editor's draft and
reloads disk; it cannot undo previous saves. If a checkpoint fails, retry or explicitly
choose **Save without draft**. The disk revision check still applies.

After a crash, choose **Recovery** in the reader. Compare the selected draft with the
current file. Apply restores matching prepared bytes. Clean up removes a record whose bytes
are already saved. Changed or missing targets are never overwritten. Copy rejected input
before using terminal repair; unsupported records stay in place. Close active editors before
reviewing drafts. Never delete the vault's `.clin` directory as a recovery shortcut.

## Search

**Search** (Ctrl+Shift+F) shows saved lines in the current folder and title/path
filter. Read the excerpts without leaving the draft. Press Enter to focus results,
then use the arrows and Enter to open a verified **read-only source line**. Opening
another note waits for pending saves and stops on conflict. A hit in the note
you're editing returns focus to the editor instead.

**Find** (Ctrl+F in the editor) includes unsaved changes and selects the first
match on each matching line. Search excludes YAML, drafts, hidden files and
unsaved changes. Both are literal, case insensitive and count matching body lines,
not occurrences. Saved results show at most 200 lines per note and 20,000 overall.
Refresh or repeat the search if a result changed on disk.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
cargo tree --locked -i clin-core
```

`src/browser.rs` owns the current session and cancellable work; `src/browser/view.rs`
owns the controls and presentation. The [Signal design guide](DESIGN.md) describes
the shared colors in `src/signal.rs` and pane layouts in `src/browser/workspace.rs`.
`src/vault.rs` calls core inspection APIs.
`src/navigation.rs` and `src/preview.rs` prepare tree rows and document blocks.
`src/editor.rs` owns native input and layout. `src/browser/edit.rs` serializes writes.
New navigation actions must use `Browser::depart`, and save actions must use
`Browser::request_save`. Never replace a live editor directly or cancel an in-flight
publication. Core owns revisions, frontmatter, guarded persistence and recovery.

`src/browser/workflow.rs` builds eligible commands and rechecks the origin and action
on activation. Route new destinations through `Departure::Workflow` and
`finish_departure`. Use `Browser::inspect` for cancellable reads and `Browser::publish`
for writes that must finish before close. Calendar period and link reads have separate
cancellation tokens. Keep approval checks with the resource: profile baseline, template
revision and variables, event store revision, and both note and store for links.

`src/browser/visual.rs` owns the active visual workflow. Its `data` and `document`
modules prepare projections and edits off the UI thread; `view/visual_view` paints
them. The lockfile pins headless engines from Graf 1.1.4, Pinstar 1.1.8 and
Draw 0.1.5 development branches alongside core. See [validation](docs/validation.md)
for exact revisions and remaining release checks.

GPL-3.0-only. The filter and editor adapt GPUI 0.3.0's Apache-2.0
[`examples/input.rs`](https://docs.rs/crate/gpui/0.3.0/source/examples/input.rs);
see [LICENSE-APACHE](LICENSE-APACHE). No package publication or installers.
