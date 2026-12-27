use super::*;
use crate::browser::{
    view::Command,
    visual::{
        Destination, Kind, Prompt,
        document::{Edit, Model, Tool},
    },
    workflow::Confirm,
};
use gpui::Context;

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
    b.read_with(cx, |b, _| assert!(b.visual().form.is_some()));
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
    assert_eq!(fs::read_to_string(path).unwrap(), external);
}
