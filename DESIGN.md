---
name: Clin Signal
description: A native Linux writing desk with saved references beside the working text.
colors:
  canvas: "#101113"
  paper: "#17191b"
  rail: "#1c1e20"
  panel: "#212326"
  cap: "#25282a"
  ink: "#f2f2ef"
  muted: "#adb4ba"
  edge: "#383c3e"
  rule: "#585e64"
  selected: "#392f1e"
  accent: "#fec04c"
  good: "#a8ddbf"
  quote: "#f0d7a2"
  warning: "#ff9990"
  light-canvas: "#f3f4f5"
  light-paper: "#ffffff"
  light-rail: "#f1f2f3"
  light-panel: "#eaedef"
  light-cap: "#e4e6e8"
  light-ink: "#17191b"
  light-muted: "#525960"
  light-edge: "#d1d6da"
  light-rule: "#8c9298"
  light-selected: "#ffedc9"
  light-accent: "#874a00"
  light-good: "#18613c"
  light-quote: "#754818"
  light-warning: "#982624"
  key: "#ffbf48"
  key-ink: "#1d180e"
  key-hover: "#ffd379"
typography:
  title:
    fontFamily: '"Adwaita Sans", "IBM Plex Sans", "Noto Sans", "DejaVu Sans", sans-serif'
    fontSize: "30px"
    fontWeight: 700
    lineHeight: "38px"
  body:
    fontFamily: '"Adwaita Sans", "IBM Plex Sans", "Noto Sans", "DejaVu Sans", sans-serif'
    fontSize: "1rem"
    lineHeight: 1.62
  source:
    fontFamily: '"Adwaita Mono", "Noto Sans Mono", "DejaVu Sans Mono", Menlo, Consolas, monospace'
    fontSize: "15px"
    lineHeight: "24px"
  label:
    fontFamily: '"Nimbus Sans Narrow", "Liberation Sans Narrow", "Adwaita Sans", sans-serif'
    fontSize: "15px"
    fontWeight: 700
  action:
    fontFamily: '"Adwaita Sans", "IBM Plex Sans", "Noto Sans", "DejaVu Sans", sans-serif'
    fontSize: "13px"
    fontWeight: 600
rounded:
  control: "4px"
  overlay: "0.5rem"
spacing:
  tight: "4px"
  inline: "8px"
  cell: "12px"
  inset: "16px"
components:
  button-primary:
    backgroundColor: "{colors.key}"
    textColor: "{colors.key-ink}"
    typography: "{typography.action}"
    height: "29px"
    padding: "0 10px"
    rounded: "{rounded.control}"
  button-primary-hover:
    backgroundColor: "{colors.key-hover}"
  button-quiet:
    textColor: "{colors.ink}"
    typography: "{typography.action}"
    height: "29px"
    padding: "0 10px"
    rounded: "{rounded.control}"
  search-field:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    height: "31px"
    rounded: "{rounded.control}"
  folder-selected:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.accent}"
    height: "31px"
    rounded: "{rounded.control}"
  result-selected:
    backgroundColor: "{colors.selected}"
    textColor: "{colors.ink}"
    height: "32px"
---

# Design System: Clin Signal

## Overview

**Creative North Star: "Signal"**

A writer checking a reference should be able to read a complete sentence without losing their place in the draft. The document gets a centered text column. Saved lines use the full width of their pane so paths, line numbers and excerpts line up.

The departure board influence shows in the narrow labels and aligned rows. Text changes immediately when the user types or moves a selection. The controls and save state travel with the document.

**Key Characteristics:**

- A readable measure for prose and a fixed pitch for source.
- Ruled rows for information that needs comparison.
- A visible distinction between working text and saved text.

## Colors

Follow the window appearance. The unprefixed surface tokens describe graphite mode; `light-` tokens describe daylight mode. The shared action colors work on both. Runtime values live in [`src/signal.rs`](src/signal.rs) and the button hover in [`src/browser/view.rs`](src/browser/view.rs).

- **Amber:** `key` with `key-ink` marks the main action and the selected hit's matching text. Use `accent` for focus, active labels and Markdown punctuation. Use `selected` behind the whole row.
- **Mint and coral:** `good` confirms a save. `warning` calls attention to a conflict or destructive choice. `quote` distinguishes quoted text from a highlighted match.
- **Graphite and steel:** `paper` holds text, `rail` holds navigation and status, `canvas` sits behind Search. Use `panel` for menus, `cap` for table headers, `edge` between rows and `rule` at movable boundaries. Keep paths legible in `muted` beside `ink` text.

**The Save State Rule.** Name the state in text. A protected draft and a saved note mean different things even when the writer cannot see color.

## Typography

Use installed fonts in the order above. Keep the narrow uppercase face for pane and column labels. Set reader headings at 1.75, 1.45, 1.25 and 1.1 rem by level. Source keeps a 24 px line height even when the type drops to 14 px in a narrower pane. Titles step down to 26 px, then 23 px in a short or problem-state editor. Use 12 px mono for line numbers.

## Layout

The default 1200×780 window has a 48 px command bar, roughly 206 px for folders and 256 px for the note list. Search replaces the list and docks below the document at about 235 px high. The reader and editor center up to 680 px of text. Editor numbers occupy a separate gutter.

Below 1020 px the automatic layout hides the folder rail. Below 760 px it shows one pane at a time with a 40 px command bar. At the 480×360 minimum, Panels must still scroll to Reset layout. User-arranged panes keep their split ratios until reset. Size each pane's controls to its own width.

## Elevation & Depth

Tiled panes meet at rules. Use GPUI `shadow_lg` for menus and drag labels, `shadow_xl` for floating panes. During a drag, show the target area with an amber outline, tint and action label before release.

## Shapes

Keep tiled surfaces and result rows square. Round small controls and tree selections by 4 px and detached menus and panes by 0.5 rem. Pair a 1 px rule with a 4 px draggable divider. Icons use a 24-unit view box, 1.75-unit strokes and round joins in [`icons.rs`](src/browser/view/icons.rs).

## Components

- **Actions:** Edit and Done use the filled button. Secondary actions pick up the header tint on hover. Focus outlines the control. Reduce horizontal padding from 10 to 6 px below 540 px.
- **Navigation:** Indent folder children, keep counts at the far edge and outline the keyboard cursor separately from the active scope. Pair icon-only controls with accessible names.
- **Search:** A focused field gets an amber border. In a pane at least 560 px wide, give the path 24% and the line 9%. Below that width, stack the excerpt under the path and line, doubling row height to 64 px.
- **Document status:** Keep the save state on the left and line, column and format on the right. When space runs out, drop format before position and keep the save state.

## Do's and Don'ts

- Do keep a saved excerpt's path and line visible together.
- Do keep focus visible after closing a menu.
- Don't label a checkpoint as Saved.
- Don't animate the words or shift columns when a row becomes selected.
