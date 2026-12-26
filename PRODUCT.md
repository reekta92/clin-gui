# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Desktop-first Linux Markdown note-takers who use `clin-gui` as their standalone daily workspace for plain-text and Markdown note vaults (using the `clin-rs` terminal client optionally or not at all).

## Product Purpose

Read, search, organize, edit, schedule, template, and safely recover existing local Markdown (`.md`) and plain-text (`.txt`) notes inside a native Linux GPUI desktop window backed directly by `clin-core`. Success means a desktop note-taker can move effortlessly across folders, notes, long-form reading, focused source editing, full-vault saved search, templates, calendar scheduling, and crash recovery in one cohesive, fast, trustworthy workspace without ever needing a terminal or risking silent data loss.

## Positioning

Local-first, zero-daemon native Rust/GPUI desktop workspace over plain-text vaults (`clin-core`) where browsing and searching stay strictly write-free, every mutation (editing, template creation, profile edits, calendar series changes, recovery) is explicitly guarded with revisions, checkpoints, and conflict comparison, and full vault interoperability with `clin-rs` stays intact without requiring a terminal.

## Operating Context

- Native Linux desktop window (Rust, GPUI 0.3.0, Wayland and X11; minimum window 480×360, default 1200×780, system light and dark appearance).
- Primary workspace: folder tree rail, filterable note list (and full-vault saved-body search), note reader with Markdown rendering and heading outline jump, and source editor with title/body fields, in-note find, 2-second idle autosave, plaintext recovery checkpoints in `.clin/document-recovery-v2`, and conflict/disk comparison.
- Secondary workflows and overlays: modal Command Palette (`Ctrl+Shift+P`), Recovery and Disk Comparison view (`Ctrl+Shift+R`), Settings (shared TOML profile), Templates (folder selection, title override, frozen source preview, note creation), and Calendar (Month grid, 30-day Agenda, event detail, note-event many-to-many linking, and event/series editor form).
- Keyboard-first workflows paired with direct pointer control across wide (>=1020px), medium (760–1019px), and compact (<760px) window widths.

## Capabilities and Constraints

- Target platform note: native Linux desktop GPUI application (`## Platform` records `web` only as the non-iOS/Android schema value; rendering is Rust GPUI `div()` flexbox/canvas, not browser DOM/CSS).
- Preserve all existing keybindings (`Ctrl+Shift+P`, `Ctrl+O`, `Ctrl+R`, `Ctrl+Q`, `Ctrl+F`, `Ctrl+E`, `Ctrl+S`, `Ctrl+Enter`, `Ctrl+Shift+F`, `Ctrl+Shift+R`, `Ctrl+Shift+C`, `Ctrl+Shift+D`, `F3`/`Shift+F3`, `Ctrl+Shift+O`, `Tab`/`Shift+Tab`, `Escape`, pane arrows/Home/End/PageUp/PageDown/Enter).
- Preserve strictly write-free browsing and searching (no startup migrations, vault initialization, draft replay, or `.clin` creation until explicit Edit, Recovery, Template creation, Settings apply, or Calendar write).
- Preserve all `clin-core` guarded persistence invariants: `Browser::depart` for navigation, `Browser::request_save` for saves, explicit first-edit disclosure consent, revision checks, conflict/draft/cleanup/busy recovery banners, IME composition guards, and existing GPUI test suite compatibility.
- Markdown preview keeps links, images, HTML, and embeds inert; tables/unsupported blocks render as source; large/complex previews show a labeled 32 KiB excerpt.
- One existing `.md` or `.txt` file editable at a time (1 MiB body, 8 KiB line, single-line title limits).

## Brand Commitments

- **User-pinned visual & structural inspiration (`clin` v0.14.0 TUI)**: Translate the original `clin` terminal app's layout architecture and visual grammar into a native GPUI desktop application across both Dark and Light system appearances:
  - Single-row top mode bar with solid accent view badge left (`Notes`, `Editor`, `Calendar`, `Templates`, `Settings`, `Recovery`), centered view/mode tabs, and right-aligned context telemetry pills (sort order, modified recency, tags, or active date).
  - Persistent single-row bottom keybinding & vault status ledger across every view (`key hint` badges left, live mode/count/`clin` stamp right).
  - Multi-pane spatial layouts tailored per view: Miller-column Folders (with note counts) + Rich Notes (pinned/tags/time) + Markdown Reader with full-width tinted heading bands (`H1` sky, `H2` amber, `H3` lavender) and side-by-side Outline; calm centered Editor canvas; amber-framed Command Palette modal with centered `COMMANDS` pill and two-line rows; side-by-side Calendar (Month grid showing inline event previews left, stacked Day Events + Event Detail & Linked Notes inspector right); two-column Templates workbench; and structured grouped Settings and Recovery comparison views.
  - Deep obsidian-indigo dark surfaces (`#10131b` / `#141720` / `#1a1d28`) paired with multi-accent semantic coding (warm amber, sky blue, sage green, soft lavender, alert coral) and an equally legible warm-alabaster Light Mode counterpart.

## Evidence on Hand

- Existing codebase: `src/browser/view.rs`, `src/browser/view/editing.rs`, `src/browser/view/workflows.rs`, `src/browser/view/schedule.rs`, `src/filter.rs`, `src/editor.rs`, `src/editor/layout.rs`, `src/preview.rs`, `src/main.rs`.
- Historical validation screenshots in `docs/reader.png` (1200×780) and `docs/compact.png` (720×600) and test notes in `docs/validation.md`.
- Automated GPUI test suite in `src/browser/tests.rs`, `src/browser/tests/editing.rs`, `src/browser/tests/workflows.rs`, `src/editor/tests.rs`, `src/preview.rs`.
- No external brand assets, logos, or custom bundled font files currently in repository (relies on installed Linux system fonts).

## Product Principles

1. **Trust through legibility**: Every safety boundary (read-only vs editing, autosave status, conflict, recovery state, read-only calendar series) must read at a glance without cluttering calm daily writing.
2. **Task-first speed**: Desktop note-takers switch rapidly between reading, filtering, searching, editing, templates, and scheduling; navigation and focus must stay immediate and predictable.
3. **Calm reading, crisp source**: Long-form Markdown reading and monospace source editing are distinct mental modes that share one coherent workspace grammar.
4. **Full desktop reach at every size**: Wide three-pane workstations and narrow 480×360 side-by-side windows remain equally capable without hidden or broken controls.

## Accessibility & Inclusion

- Full keyboard navigation, deterministic tab order, and explicit GPUI `Role` / `aria_label` / `aria_selected` / `aria_expanded` / `aria_active_descendant` / `aria_level` semantics across all panes and workflows.
- Support both system Light and Dark appearances with legible contrast and clear focus indicators.
