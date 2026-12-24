use std::collections::HashSet;

#[derive(Default)]
pub struct Tree {
    pub scope: String,
    pub expanded: HashSet<String>,
    pub rows: Vec<Folder>,
    pub cursor: usize,
}

pub struct Folder {
    pub path: String,
    pub branch: bool,
    pub level: usize,
}

impl Tree {
    pub fn rebuild(&mut self, paths: &[String]) {
        let focused = self.rows.get(self.cursor).map(|r| r.path.clone());
        self.rows.clear();
        self.rows.push(Folder {
            path: String::new(),
            level: 0,
            branch: false,
        });
        let mut hidden = None;
        for (i, path) in paths.iter().enumerate() {
            let level = path.split('/').count();
            if hidden.is_some_and(|depth| level > depth) {
                continue;
            }
            let branch = paths
                .get(i + 1)
                .is_some_and(|next| next.strip_prefix(path).is_some_and(|s| s.starts_with('/')));
            hidden = (branch && !self.expanded.contains(path)).then_some(level);
            self.rows.push(Folder {
                path: path.clone(),
                branch,
                level,
            });
        }
        self.cursor = self
            .rows
            .iter()
            .position(|r| Some(&r.path) == focused.as_ref())
            .unwrap_or(0);
        if !paths.contains(&self.scope) {
            self.scope.clear();
        }
    }

    pub fn toggle(&mut self, i: usize, paths: &[String]) {
        self.cursor = i;
        let row = &self.rows[i];
        if row.branch {
            if !self.expanded.remove(&row.path) {
                self.expanded.insert(row.path.clone());
            }
            self.rebuild(paths);
        }
    }

    pub fn horizontal(&mut self, right: bool, paths: &[String]) {
        let row = &self.rows[self.cursor];
        if row.branch && self.expanded.contains(&row.path) != right {
            self.toggle(self.cursor, paths);
        } else if right && (row.branch || row.level == 0) {
            self.cursor = (self.cursor + 1).min(self.rows.len() - 1);
        } else if !right {
            self.cursor = self.rows[..self.cursor]
                .iter()
                .rposition(|r| r.level < row.level)
                .unwrap_or(0);
        }
    }
}

#[test]
fn disclosure_does_not_change_scope() {
    let paths = ["work", "work/a", "work/a/b", "workshop"].map(String::from);
    let mut t = Tree::default();
    t.rebuild(&paths);
    assert_eq!(t.rows.len(), 3);
    t.toggle(1, &paths);
    t.horizontal(true, &paths);
    assert_eq!(t.rows[t.cursor].path, "work/a");
    t.horizontal(false, &paths);
    assert_eq!(t.cursor, 1);
    assert!(t.scope.is_empty());
}
