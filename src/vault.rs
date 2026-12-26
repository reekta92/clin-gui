use crate::Options;
use clin_core::{
    catalog::sort_notes,
    config::{ClinConfig, SortField, SortOrder},
    context::VaultContext,
    notes::is_note,
    search::{MatchMode, TextMatcher},
    storage::{NoteSummary, Storage},
};
use std::{collections::HashSet, path::PathBuf, sync::Arc};

pub struct Vault {
    pub storage: Storage,
    pub config: ClinConfig,
    pub config_path: PathBuf,
}

#[derive(Default)]
pub struct Catalog {
    pub notes: Vec<NoteSummary>,
    pub folders: Vec<String>,
    pub incomplete: bool,
    pub failed: HashSet<String>,
}

pub enum Progress {
    Counting(usize, usize),
    First(Arc<Vault>, Catalog),
}

impl Vault {
    pub fn open(opts: Options, picked: Option<PathBuf>) -> Result<Arc<Self>, &'static str> {
        if opts.vault.as_ref().is_some_and(|p| p.to_str().is_none()) && picked.is_none() {
            return Err("Vault path is not UTF-8. Choose it with Open folder instead.");
        }
        let context = VaultContext::open(opts.config, opts.vault)
            .map_err(|_| "Check the Clin config file and path, then retry.")?;
        let storage = match picked {
            None => context.storage(),
            Some(path) => Storage::open_existing(&context.config, &path, &context.config_path),
        }
        .map_err(|_| "Cannot open vault. Check the directory, permissions and skip rules.")?;
        Ok(Arc::new(Self {
            storage,
            config: context.config,
            config_path: context.config_path,
        }))
    }

    // A catalog entry can become an in-vault alias between a scan and inspection.
    pub fn direct_path(&self, id: &str) -> Option<PathBuf> {
        let path = self.storage.public_path(id).ok()?;
        let root = self.storage.notes_dir.canonicalize().ok()?;
        (path == root.join(id)).then_some(path)
    }

    pub fn record_goals(&self, id: &str, before: Option<&str>, after: &str) -> bool {
        !self.config.features.goals.is_enabled()
            || clin_core::paths::AppPaths::discover(self.config_path.clone())
                .and_then(|paths| {
                    clin_core::goals::record_saved_note(
                        &paths.state_path(),
                        &self.storage.notes_dir,
                        id,
                        before,
                        after,
                    )
                })
                .is_ok()
    }

    pub fn scan(
        self: &Arc<Self>,
        progress: &async_channel::Sender<Progress>,
        first: bool,
        previous: Option<&Catalog>,
    ) -> Result<Catalog, &'static str> {
        let list = &self.config.list;
        let mut scan = self
            .storage
            .scan_catalog(false, &list.file_extensions)
            .map_err(|_| "Cannot scan vault. Check permissions and retry.")?;
        scan.files.retain(|entry| is_note(&entry.id));
        let total = scan.files.len();
        let mut result = Catalog {
            folders: scan.folders,
            incomplete: !scan.complete,
            ..Default::default()
        };
        result
            .folders
            .sort_by(|a, b| a.split('/').cmp(b.split('/')));
        let sort = |notes: &mut [NoteSummary]| {
            sort_notes(
                notes,
                list.pinned_on_top,
                list.default_sort_field.unwrap_or(SortField::Title),
                list.default_sort_order.unwrap_or(SortOrder::Ascending),
            )
        };
        for (i, entry) in scan.files.into_iter().enumerate() {
            if progress.is_closed() {
                return Err("Scan cancelled");
            }
            if i % 256 == 0 {
                let _ = progress.try_send(Progress::Counting(i, total));
            }
            match self.storage.load_note_summary_from_entry(&entry) {
                Ok(summary) => result.notes.push(summary),
                Err(_) => {
                    result.failed.insert(entry.id);
                }
            }
            if first && i == 63 && total > 128 {
                let mut notes = result.notes.clone();
                sort(&mut notes);
                let _ = progress.try_send(Progress::First(
                    self.clone(),
                    Catalog {
                        notes,
                        folders: result.folders.clone(),
                        incomplete: result.incomplete,
                        failed: result.failed.clone(),
                    },
                ));
            }
        }
        if !result.retain_on_partial(previous) {
            sort(&mut result.notes);
        }
        Ok(result)
    }
}

impl Catalog {
    fn retain_on_partial(&mut self, previous: Option<&Catalog>) -> bool {
        if self.incomplete
            && let Some(old) = previous
        {
            // Missing entries are inconclusive; known failures must still disappear.
            self.notes = old
                .notes
                .iter()
                .filter(|n| !self.failed.contains(&n.id))
                .cloned()
                .collect();
            self.folders.clone_from(&old.folders);
            return true;
        }
        false
    }
    pub fn matching(&self, folder: &str, query: &str) -> Vec<usize> {
        let matcher = TextMatcher::new(query, MatchMode::Literal);
        let prefix = format!("{folder}/");
        self.notes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let in_scope = folder.is_empty() || n.id.starts_with(&prefix);
                (in_scope && (matcher.matches(&n.title) || matcher.matches(&n.id))).then_some(i)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn strict_open_and_literal_picker() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let cfg = root.join("config.toml");
        let target = root.join("文 $HOME");
        let options = Options {
            config: Some(cfg.clone()),
            vault: Some(target.clone()),
        };
        fs::create_dir(&target).unwrap();
        assert!(Vault::open(options.clone(), None).is_err());
        assert!(!cfg.exists());
        fs::write(&cfg, "invalid = [").unwrap();
        assert!(Vault::open(options.clone(), Some(target.clone())).is_err());
        fs::write(&cfg, "").unwrap();
        assert!(Vault::open(options.clone(), None).is_err());
        assert!(Vault::open(options.clone(), Some(cfg)).is_err());
        let v = Vault::open(options, Some(target.clone())).unwrap();
        assert_eq!(v.storage.notes_dir, target.canonicalize().unwrap());
        assert_eq!(fs::read_dir(target).unwrap().count(), 0);
    }

    #[test]
    fn first_batch_does_not_replace_final_sort_or_ignore_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = dir.path().join("config.toml");
        fs::write(&cfg, "[list]\ndefault_sort_order = \"descending\"").unwrap();
        for n in 0..150 {
            fs::write(dir.path().join(format!("{n:03}.md")), "# Sample").unwrap();
        }
        let vault = Vault::open(
            Options {
                config: Some(cfg),
                vault: Some(dir.path().into()),
            },
            None,
        )
        .unwrap();
        let (tx, rx) = async_channel::bounded(2);
        let all = vault.scan(&tx, true, None).unwrap();
        assert!(matches!(rx.try_recv(), Ok(Progress::Counting(0, 150))));
        let Progress::First(_, batch) = rx.try_recv().unwrap() else {
            panic!("no first batch")
        };
        assert_eq!(batch.notes.len(), 64);
        assert_eq!(batch.notes[0].id, "063.md");
        assert_eq!(all.notes[0].id, "149.md");
        drop(rx);
        assert!(vault.scan(&tx, false, None).is_err());
    }

    #[test]
    fn public_catalog_and_partial_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let cfg = root.join("config.toml");
        let profile = format!(
            r#"[core]
storage_path = {root:?}
[list]
file_extensions = ["all"]
pinned_on_top = true
skip_dirs = ["skip"]
"#
        );
        fs::write(&cfg, profile).unwrap();
        for folder in ["work/empty", "workshop", ".clin", "skip"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in [
            "work/a.md",
            "workshop/a.md",
            ".clin/a.md",
            ".private.md",
            "skip/a.md",
            "test.canvas",
            "doc.draw",
            "doc.base",
            "img.png",
        ] {
            fs::write(root.join(file), "---\ntitle: Same [文]\n---\nsecret body").unwrap();
        }
        fs::write(root.join("z.txt"), "---\npinned: true\n---\ntext").unwrap();
        fs::write(root.join("bad.md"), [255]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(".clin/a.md", root.join("alias.md")).unwrap();
        let v = Vault::open(
            Options {
                config: Some(cfg),
                vault: None,
            },
            None,
        )
        .unwrap();
        let (tx, _rx) = async_channel::bounded(2);
        let c = v.scan(&tx, false, None).unwrap();
        assert_eq!(c.notes.len(), 3);
        assert_eq!(c.notes[0].id, "z.txt");
        assert!(c.failed.contains("bad.md"));
        assert!(c.folders.contains(&"work/empty".into()));
        assert_eq!(c.matching("", "same [文]").len(), 2);
        assert_eq!(c.matching("work", "").len(), 1);
        assert_eq!(c.matching("", "WORKSHOP/a").len(), 1);
        assert!(c.matching("", "secret body").is_empty());
        let mut partial = Catalog {
            incomplete: true,
            ..Default::default()
        };
        partial.failed.insert("z.txt".into());
        assert!(partial.retain_on_partial(Some(&c)));
        assert_eq!(partial.notes.len(), 2);
        assert!(partial.notes.iter().all(|n| n.id != "z.txt"));
        assert_eq!(partial.folders, c.folders);
    }
}
