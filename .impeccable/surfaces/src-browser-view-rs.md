---
version: 1
slug: "src-browser-view-rs"
primary_target: "src/browser/view.rs"
related_targets: ["src/browser/view/editing.rs","src/browser/view/workflows.rs","src/browser/view/schedule.rs","src/filter.rs","src/editor/layout.rs"]
---

# Surface Brief — clin-gui Desktop Workspace

- **Scope:** Full redesign of all sections and views (`src/browser/view.rs`, `src/browser/view/editing.rs`, `src/browser/view/workflows.rs`, `src/browser/view/schedule.rs`, `src/filter.rs`, `src/editor/layout.rs`, plus display helpers in `src/browser/workflow.rs` and `src/vault.rs`).
- **Visitor Mode:** Operate (native Linux desktop Rust/GPUI 0.3.0 workspace).
- **Audience & Job:** Desktop-first Linux Markdown note-takers browsing, searching, editing, templating, recovering, and scheduling plain-text `clin-core` vaults daily without requiring a terminal.
- **Constraints:** Preserve every existing keybinding, write-free browse/search guarantee, `clin-core` guarded edit/recovery/conflict invariants, system Light + Dark appearance, 480×360 compact layout, and all automated GPUI tests.

## Direction contract

**THESIS:** Replace the flat utilitarian three-slab layout with a native GPUI realization of `clin` v0.14.0's structural architecture — anchored top mode ribbon + persistent bottom key-hint telemetry bar framing purpose-built multi-pane views (Miller explorer + tinted-band Markdown reader, serene centered editor, split Month-grid + Day/Detail calendar, amber-framed two-line command palette, two-column templates, and structured settings/recovery) — refusing both generic flat SaaS chrome and crude ASCII-costume skeuomorphism.

**OWN-WORLD:** Deep obsidian-indigo dark surfaces (`#10131b` chrome, `#141720` canvas, `#1a1d28` surface, `#202433` elevated, `#2c3245` 1px hairlines) and harmonized warm-alabaster light surfaces (`#eae7df` chrome, `#faf9f5` canvas, `#f3f1eb` surface, `#ffffff` elevated), driven by `clin`'s five semantic roles: warm amber (`#e8a838`) for active mode pills/calendar selection/H2/warnings, sky blue (`#6cb6ff`) for active selection/focus/H1, sage green (`#7cc98b`) for verified read-only/saved/apply actions, lavender (`#c099ff`) for tags/keycaps/code/H3, and coral (`#f27474`) for conflicts/recovery/destructive actions. Paired clean UI sans (`Adwaita Sans` / `Noto Sans`) and tabular monospace (`JetBrainsMono Nerd Font` / `Adwaita Mono`) for paths, counts, timestamps, keycaps, and source editing.

**STORY:** A user opens a vault and immediately reads the active mode pill, vault name, folder counts, pinned/tagged notes, and read-only safety badge at a glance; jumps to any heading in a side-by-side outline without losing prose; enters a calm centered editor with unambiguous save/conflict state; switches straight to a two-column Calendar showing inline grid events beside Day Events and Linked Notes; launches commands from an amber-framed two-line palette; and handles Templates, Settings, and Recovery in the same unified chrome.

**FIRST VIEWPORT:** Full-window GPUI shell (`1200×780` default, responsive to `480×360`): 38px top mode ribbon (solid amber `Notes` badge + vault name left, centered `Notes · Calendar · Templates · Settings` tabs, right sort/recency/tags telemetry & utility triggers), three-pane body (216px Folder Tree with live note counts, 310px Filter + rich Note List with pinned badges, timestamps, and tag pills, flex-1 Reader with document header, full-width tinted heading bands, and primary `Edit` action), and 30px bottom keybinding & telemetry bar (`Ctrl+F` / `Ctrl+Shift+F` / `Ctrl+E` / `Ctrl+Shift+O` / `Ctrl+Shift+P` hints left, `READ-ONLY` + vault count + `clin` stamp right).

**FORM:** User-pinned native GPUI translation of the original `clin` v0.14.0 TUI screenshots (overriding roll candidates; prior seed reference `seed:8d80eca07247ab5c`, pinned by user quote: "ok i want you to get inspiration from the original TUI app here are some pictures from it"). Signature interaction: live context-coupled top mode bar + bottom key-hint status ledger paired with full-width tinted Markdown heading bands and side-by-side split inspectors across Reader Outline, Calendar Day/Detail, and Templates Preview.

**FINISH:** unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance.
