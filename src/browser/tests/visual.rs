use super::*;
use crate::browser::visual::{data, document::Version};
use crate::browser::{
    view::Command,
    visual::{
        Destination, Kind, Prompt,
        document::{Edit, Model, Tool},
    },
    workflow::Confirm,
};
use gpui::Context;
use std::sync::atomic::AtomicBool;

fn act(
    b: &Entity<Browser>,
    cx: &mut VisualTestContext,
    action: impl FnOnce(&mut Browser, &mut Context<Browser>),
) {
    cx.update(|_, cx| b.update(cx, action));
    cx.run_until_parked();
}
fn run(cx: &mut VisualTestContext, name: &str) {
    cx.simulate_keystrokes("ctrl-shift-p");
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}
fn submit(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input(text);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}
fn edit(b: &Entity<Browser>, cx: &mut VisualTestContext, change: Edit) {
    act(b, cx, |b, cx| b.edit_visual(change, cx));
}
const BASE: &str = r#"filters:
  and:
    - 'file.ext == "md"'
    - 'file.hasProperty("points")'
formulas:
  doubled: 'note.points * 2'
views:
  - type: table
    name: Plan
    order: [file.path, points, formula.doubled]
    sort:
      - property: formula.doubled
        direction: DESC
    summaries:
      formula.doubled: Sum
  - type: list
    name: List
    order: [file.path, points]
"#;

#[gpui::test]
fn bases_and_graph_use_saved_paths_and_return_to_selection(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let root = dir.path().join("a");
    fs::write(root.join("Plan.base"), BASE).unwrap();
    for (folder, n) in [("personal", 1), ("team", 2)] {
        fs::write(
            root.join(format!("{folder}/weekly.md")),
            format!("---\ntitle: Weekly\npoints: {n}\n---\n# Weekly\n"),
        )
        .unwrap();
    }
    fs::write(root.join("team/Index.md"), "# Index\n[[weekly]]\n").unwrap();
    cx.simulate_keystrokes("ctrl-r");
    cx.run_until_parked();
    run(cx, "Open Base");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    act(&b, cx, |b, cx| {
        assert!(
            b.visual().results.status.contains("doubled: 6"),
            "{} {:?}",
            b.visual().results.status,
            b.session.flow.message
        );
        assert_eq!(b.visual().rows()[0].id, "team/weekly.md");
        assert!(!root.join(".clin").exists());
        b.select_visual(0, cx);
        b.prepare_cell("points".into(), cx);
    });
    submit(cx, "3");
    b.read_with(cx, |b, _| {
        assert!(
            b.visual().results.status.contains("doubled: 8"),
            "{} {:?}",
            b.visual().results.status,
            b.session.flow.message
        );
        assert_eq!(b.visual().selected().unwrap().id, "team/weekly.md");
    });
    assert_eq!(fs::read_to_string(root.join("Plan.base")).unwrap(), BASE);
    assert!(
        fs::read_to_string(root.join("team/weekly.md"))
            .unwrap()
            .ends_with("points: 3\n---\n# Weekly\n")
    );
    run(cx, "Graph");
    act(&b, cx, |b, cx| {
        let v = b.visual();
        let edges = &v.results.map.as_ref().unwrap().edges;
        assert_eq!(edges.len(), 1);
        let (i, j) = edges[0];
        assert_eq!(v.rows()[i].id, "team/Index.md");
        assert_eq!(v.rows()[j].id, "team/weekly.md");
        b.select_visual(j, cx);
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    b.read_with(cx, |b, _| {
        assert!(b.session.flow.visual.is_none());
        assert_eq!(b.session.selected.as_deref(), Some("team/weekly.md"));
    });
    run(cx, "Back to Graph");
    b.read_with(cx, |b, _| {
        assert_eq!(b.visual().selected().unwrap().id, "team/weekly.md")
    });
}

#[gpui::test]
fn property_apply_rejects_changed_definition_and_retains_input(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let root = dir.path().join("a");
    fs::write(root.join("Plan.base"), BASE).unwrap();
    let id = root.join("team/weekly.md");
    let original = "---\npoints: 2\n---\nbody";
    fs::write(&id, original).unwrap();
    run(cx, "Open Base");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    act(&b, cx, |b, cx| {
        b.select_visual(0, cx);
        b.prepare_cell("points".into(), cx);
    });
    fs::write(root.join("Plan.base"), format!("{BASE}\n")).unwrap();
    submit(cx, "42");
    b.read_with(cx, |b, cx| {
        assert!(b.visual().conflict);
        assert_eq!(b.visual().input().read(cx).content, "42");
    });
    assert_eq!(fs::read_to_string(id).unwrap(), original);
}

#[gpui::test]
fn property_apply_rechecks_type_and_distinguishes_empty_from_clear(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let root = dir.path().join("a");
    fs::create_dir(root.join(".obsidian")).unwrap();
    let registry = root.join(".obsidian/types.json");
    let id = root.join("team/weekly.md");
    let original = "---\ntitle: Weekly\npoints: 2\n---\nbody";
    fs::write(&id, original).unwrap();
    fs::write(root.join("Plan.base"), BASE).unwrap();
    let v = b.read_with(cx, |b, _| b.session.vault.clone().unwrap());
    let base = Arc::new(v.storage.load_direct_document("Plan.base").unwrap());
    let cancel = AtomicBool::new(false);
    let prepare = || {
        let metadata = Arc::new(v.storage.load_vault_metadata(&cancel).unwrap());
        data::Cell::prepare(
            &v,
            base.clone(),
            metadata,
            "team/weekly.md",
            "points",
            &cancel,
        )
        .unwrap()
    };
    let cell = prepare();
    fs::write(&registry, r#"{"types":{"points":"text"}}"#).unwrap();
    assert!(cell.apply(&v, Some("7")).is_err());
    assert_eq!(fs::read_to_string(&id).unwrap(), original);
    let cell = prepare();
    fs::write(&id, format!("{original} changed")).unwrap();
    assert!(cell.apply(&v, Some("7")).is_err());
    prepare().apply(&v, Some("")).unwrap();
    let empty = prepare();
    assert_eq!(empty.original, "");
    assert!(fs::read_to_string(&id).unwrap().contains("points:"));
    empty.apply(&v, None).unwrap();
    let cleared = fs::read_to_string(&id).unwrap();
    assert!(!cleared.contains("points:"));
    assert!(cleared.ends_with("---\nbody changed"));
}

#[gpui::test]
fn canvas_create_edit_history_and_guarded_departure(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let root = dir.path().join("a");
    fs::create_dir(root.join("boards")).unwrap();
    let path = root.join("boards/Plan.canvas");
    run(cx, "New Canvas");
    submit(cx, "boards/Plan.canvas");
    let initial = fs::read_to_string(&path).unwrap();
    act(&b, cx, |b, cx| {
        b.visual_prompt(Prompt::AddText, "Text", "", cx)
    });
    submit(cx, "Plan");
    edit(&b, cx, Edit::File("team/weekly.md".into(), (240., 0.)));
    let target = b.read_with(cx, |b, _| b.visual().selected().unwrap().id.clone());
    act(&b, cx, |b, cx| b.select_visual(0, cx));
    edit(&b, cx, Edit::Connect(target, "Next".into()));
    act(&b, cx, |b, cx| b.select_visual(1, cx));
    edit(&b, cx, Edit::Move((-5., 10.)));
    act(&b, cx, |b, cx| b.visual_history(false, cx));
    act(&b, cx, |b, cx| b.visual_history(true, cx));
    assert_eq!(fs::read_to_string(&path).unwrap(), initial);
    run(cx, "Graph");
    act(&b, cx, |b, cx| {
        assert!(matches!(b.session.flow.confirm, Some(Confirm::Visual)));
        b.keep_form(cx);
        assert!(b.visual().dirty());
        b.visual_depart(Destination::Workflow(Command::Visual(Kind::Graph)), cx);
        b.save_visual(cx);
        b.save_visual(cx);
    });
    b.read_with(cx, |b, _| assert_eq!(b.visual().loc.kind, Kind::Graph));
    let board = pinstar_engine::decode(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(board.nodes[1].text(), "../team/weekly.md");
    assert_eq!(board.nodes[1].pos(), (235., 10.));
    assert_eq!(board.edges.len(), 1);
    run(cx, "Open Canvas");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    act(&b, cx, |b, cx| {
        assert_eq!(b.visual().rows().len(), 3);
        b.select_visual(0, cx);
    });
    edit(&b, cx, Edit::Delete);
    act(&b, cx, |b, cx| {
        assert_eq!(b.visual().rows().len(), 1);
        b.visual_history(false, cx);
        assert_eq!(b.visual().rows().len(), 3);
        assert!(!b.visual().dirty());
    });
    run(cx, "New Canvas");
    submit(cx, "boards/Plan.canvas");
    b.read_with(cx, |b, _| {
        assert!(b.visual().form.is_some());
        assert!(
            b.session
                .flow
                .message
                .as_ref()
                .unwrap()
                .contains("Choose a different path")
        );
    });
    assert_eq!(
        pinstar_engine::decode(&fs::read_to_string(path).unwrap()).unwrap(),
        board
    );
}

#[gpui::test]
fn drawing_keeps_ids_across_saves_and_blocks_external_overwrite(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/Test.draw");
    run(cx, "New Drawing");
    submit(cx, "Test.draw");
    for tool in [Tool::Pen, Tool::Rect] {
        edit(&b, cx, Edit::Paint(tool, vec![(-5., 3.), (15., 10.)]));
    }
    edit(&b, cx, Edit::AddText("ラベル".into(), (3., 4.)));
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    let read = || draw_rs_engine::decode_v2(&fs::read_to_string(&path).unwrap()).unwrap();
    let first = read();
    assert_eq!(first.elements.len(), 3);
    act(&b, cx, |b, cx| b.select_visual(1, cx));
    edit(&b, cx, Edit::Move((7., -4.)));
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    let next = read();
    assert_eq!(next.elements[1].transform.translate_x, 7.);
    for (a, b) in first.elements.iter().zip(&next.elements) {
        assert_eq!(a.id, b.id);
    }
    edit(&b, cx, Edit::Delete);
    let external = format!("{}\n", fs::read_to_string(&path).unwrap());
    fs::write(&path, &external).unwrap();
    workspace::click(cx, "close-widget-draw");
    act(&b, cx, |b, cx| {
        assert!(b.session.flow.confirm.is_some());
        b.save_visual(cx);
    });
    b.read_with(cx, |b, _| {
        let v = b.visual();
        assert!(v.conflict && v.dirty() && v.next.is_none());
        let doc = v.doc.as_ref().unwrap();
        assert!(!doc.undo.is_empty());
        assert!(matches!(&doc.current.model,Model::Draw(d) if d.elements.len()==2));
    });
    assert_eq!(fs::read_to_string(&path).unwrap(), external);
    cx.simulate_keystrokes("ctrl-r");
    act(&b, cx, |b, cx| {
        assert!(matches!(b.session.flow.confirm, Some(Confirm::Visual)));
        b.accept(cx);
    });
    b.read_with(cx, |b, _| {
        let v = b.visual();
        assert!(!v.dirty() && !v.conflict);
        assert_eq!(v.rows().len(), 3);
        assert_eq!(v.source.as_ref().unwrap().source(), external);
    });
    assert_eq!(fs::read_to_string(path).unwrap(), external);
}

#[cfg(unix)]
#[gpui::test]
fn canvas_rechecks_file_nodes_on_follow_and_save(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let root = dir.path().join("a");
    run(cx, "New Canvas");
    submit(cx, "Plan.canvas");
    let original = fs::read(root.join("Plan.canvas")).unwrap();
    edit(&b, cx, Edit::File("team/weekly.md".into(), (1., 2.)));
    fs::remove_file(root.join("team/weekly.md")).unwrap();
    std::os::unix::fs::symlink("../personal/weekly.md", root.join("team/weekly.md")).unwrap();
    act(&b, cx, |b, cx| {
        b.visual_depart(Destination::Note("team/weekly.md".into()), cx);
        b.accept(cx);
    });
    act(&b, cx, |b, cx| {
        assert!(
            b.session
                .flow
                .message
                .as_ref()
                .unwrap()
                .contains("Note unavailable")
        );
        assert!(b.visual().dirty());
        b.save_visual(cx);
    });
    b.read_with(cx, |b, _| {
        assert!(b.visual().dirty() && b.session.flow.message.is_some());
        assert_eq!(b.visual().rows().len(), 1);
    });
    assert_eq!(fs::read(root.join("Plan.canvas")).unwrap(), original);
}

#[gpui::test]
fn rejected_visual_sources_do_not_replace_saved_bytes_or_create_storage(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let root = dir.path().join("a");
    for (name, source, kind) in [
        ("Old.draw", r#"{"version":1,"elements":[]}"#, Kind::Draw),
        (
            "Extra.draw",
            r#"{"version":2,"elements":[],"private":true}"#,
            Kind::Draw,
        ),
        (
            "Broken.canvas",
            r#"{"nodes":[{"type":"file","id":"n","file":"../outside","x":0,"y":0,"width":5,"height":3}],"edges":[]}"#,
            Kind::Canvas,
        ),
    ] {
        fs::write(root.join(name), source).unwrap();
        cx.update(|w, cx| b.update(cx, |b, cx| b.command(&Command::Visual(kind), w, cx)));
        cx.run_until_parked();
        act(&b, cx, |b, cx| {
            let i = b.visual().rows().iter().position(|r| r.id == name).unwrap();
            b.select_visual(i, cx);
        });
        b.read_with(cx, |b, _| {
            assert!(b.visual().doc.is_none());
            assert!(b.session.flow.message.is_some());
        });
        assert_eq!(fs::read_to_string(root.join(name)).unwrap(), source);
    }
    assert!(!root.join(".clin").exists());
}

#[gpui::test]
fn canvas_preserves_extensions_across_cascade_undo_two_saves_and_switch(cx: &mut TestAppContext) {
    let (dir, b, cx) = setup(cx);
    let path = dir.path().join("a/Board.canvas");
    let source = r#"{"ext":42,"nodes":[{"type":"text","id":"first","text":"old","x":0,"y":0,"width":50,"height":25,"custom":true},{"type":"text","id":"second","text":"label","x":0,"y":0,"width":50,"height":25}],"edges":[{"id":"link","fromNode":"first","toNode":"second","extra":"edge"}]}"#;
    fs::write(&path, source).unwrap();
    fs::write(
        dir.path().join("b/Board.canvas"),
        r#"{"nodes":[],"edges":[]}"#,
    )
    .unwrap();
    run(cx, "Open Canvas");
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    workspace::click(cx, "float-widget-canvas");
    act(&b, cx, |b, cx| b.select_visual(0, cx));
    edit(&b, cx, Edit::Delete);
    act(&b, cx, |b, cx| b.visual_history(false, cx));
    cx.simulate_keystrokes("ctrl-s");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    for text in ["one", "two"] {
        act(&b, cx, |b, cx| b.select_visual(0, cx));
        edit(&b, cx, Edit::Text(text.into()));
        cx.simulate_keystrokes("ctrl-s");
        cx.run_until_parked();
        let data: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(data["ext"], 42);
        assert_eq!(data["nodes"][0]["custom"], true);
        assert_eq!(data["nodes"][0]["text"], text);
        assert_eq!(data["nodes"][1]["x"], 0.);
        assert_eq!(data["edges"][0]["extra"], "edge");
    }
    for (folder, count) in [("b", 0), ("a", 3)] {
        cx.simulate_keystrokes("ctrl-r ctrl-o");
        cx.simulate_path_prompt_response(|_| Some(vec![dir.path().join(folder)]));
        cx.run_until_parked();
        run(cx, "Open Canvas");
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        b.read_with(cx, |b, _| {
            assert_eq!(b.visual().rows().len(), count);
            assert!(b.visual().selected().is_none());
        });
    }
}

#[test]
#[ignore = "large disposable vault; run in release mode"]
fn visual_load_budgets() {
    use crate::vault::Vault;
    use std::time::Instant;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("vault");
    fs::create_dir(&root).unwrap();
    let config = dir.path().join("config.toml");
    fs::write(&config,"[features]\ngoals = \"disabled\"\n[graf]\nmax_node = 0\n[graf.filter]\nshow_orphan = true\n").unwrap();
    let v = Vault::open(
        Options {
            config: Some(config),
            vault: Some(root.clone()),
        },
        None,
    )
    .unwrap();
    let storage = &v.storage;
    let flag = AtomicBool::new(false);
    let mut previous = 0usize;
    for n in [0, 1, 50, 500, 501, 1000, 1001, 5000, 10000] {
        for i in previous..n {
            fs::write(
                root.join(format!("Note{i}.md")),
                format!(
                    "---\npoints: 2\n---\n# Note{i}\n[[Note{}]]",
                    i.saturating_sub(1)
                ),
            )
            .unwrap();
        }
        previous = n;
        let now = Instant::now();
        let map = data::graph(&v, &flag).unwrap();
        assert_eq!(map.rows.len(), n);
        assert!(
            map.map
                .unwrap()
                .points
                .iter()
                .all(|(x, y)| x.is_finite() && y.is_finite())
        );
        eprintln!("Graph {n}: {:?}", now.elapsed());
        if matches!(n, 50 | 5000 | 10000) {
            fs::write(root.join("Plan.base"), BASE).unwrap();
            let base = storage.load_direct_document("Plan.base").unwrap();
            let now = Instant::now();
            let rows = data::base(&v, &base, None, "", &flag).unwrap();
            assert_eq!(rows.rows.len(), n, "{}", rows.status);
            eprintln!("Base {n}: {:?}", now.elapsed());
        }
    }
    assert!(data::graph(&v, &AtomicBool::new(true)).is_err());
    let board = serde_json::json!({"nodes":(0..1000).map(|i|serde_json::json!({"type":"text","id":i.to_string(),"text":"node","x":i,"y":0,"width":100,"height":20})).collect::<Vec<_>>(),"edges":[]});
    let mut draw = draw_rs_engine::DrawData::default();
    draw.elements.push(draw_rs_engine::DrawItem::new(
        draw_rs_engine::DrawElement::Stroke(draw_rs_engine::Stroke {
            points: (0..100000).map(|n| (n as f64, 1.)).collect(),
            color: (0, 0, 0),
        }),
    ));
    for (id, kind, text) in [
        ("Board.canvas", Kind::Canvas, board.to_string()),
        (
            "Sketch.draw",
            Kind::Draw,
            serde_json::to_string(&draw).unwrap(),
        ),
    ] {
        fs::write(root.join(id), text).unwrap();
        let now = Instant::now();
        let snapshot = storage.load_direct_document(id).unwrap();
        let version = Version::open(&v, kind, &snapshot).unwrap();
        assert!(!version.rows.is_empty());
        eprintln!("{id}: {:?}", now.elapsed());
    }
    assert!(!root.join(".clin").exists());
}
