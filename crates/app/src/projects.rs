use crate::history::HistoryError;
pub use stacklens_domain::selectors::{Resolution, Selection};
pub type Result<T> = std::result::Result<T, HistoryError>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Search {
    Root,
    Subfolders { incomplete: bool },
}

pub struct Project {
    pub search: Search,
    pub id: i64,
    pub root: String,
    pub active: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadIssue {
    NoGitDirectory,
    Unreadable,
    Unsupported,
    NotRecorded,
}

pub type Revision = std::result::Result<String, HeadIssue>;

pub struct Snapshot {
    pub selections: Vec<Selection>,
    pub at: i64,
    pub head: Revision,
    pub locks: Vec<Lock>,
}
pub struct Package {
    pub name: String,
    pub version: Option<String>,
    pub position: String,
    pub dev: bool,
}
pub struct Lock {
    pub packages: Vec<Package>,
    pub name: String,
    pub digest: Option<String>,
    pub state: String,
}
impl Lock {
    pub fn incomplete(&self) -> bool {
        !matches!(self.state.as_str(), "Parsed" | "Missing")
    }
}
pub trait Projects {
    fn projects(&self) -> Result<Vec<Project>>;
    /// Apply the initial scope only when activating a new or removed project.
    fn select(&mut self, root: &str, initial: Search) -> Result<()>;
    fn deselect(&mut self, id: i64) -> Result<()>;
    fn append(&mut self, id: i64, snapshot: Snapshot, search: Search) -> Result<()>;
    fn latest(&self, id: i64) -> Result<Option<(i64, Snapshot)>>;
}
pub trait WorkingTree {
    fn observe(&self, root: &str, at: i64, subfolders: bool) -> (Snapshot, Search);
}
pub fn register(store: &mut impl Projects, root: &str) -> Result<()> {
    store.select(root, Search::Subfolders { incomplete: false })
}

pub fn scan(store: &mut impl Projects, reader: &impl WorkingTree, at: i64) -> Result<()> {
    for project in store.projects()?.into_iter().filter(|p| p.active) {
        let (snapshot, search) = reader.observe(&project.root, at, project.search != Search::Root);
        store.append(project.id, snapshot, search)?;
    }
    Ok(())
}
/// Change the scope only together with a fresh observation of the selected root.
pub fn rescan(
    store: &mut impl Projects,
    reader: &impl WorkingTree,
    id: i64,
    subfolders: bool,
    at: i64,
) -> Result<()> {
    let project = store
        .projects()?
        .into_iter()
        .find(|p| p.id == id && p.active)
        .ok_or(HistoryError)?;
    let (snapshot, search) = reader.observe(&project.root, at, subfolders);
    store.append(project.id, snapshot, search)
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake;
    impl WorkingTree for Fake {
        fn observe(&self, root: &str, at: i64, subfolders: bool) -> (Snapshot, Search) {
            assert!(subfolders);
            assert_eq!(root, "chosen");
            (
                Snapshot {
                    at,
                    head: Err(HeadIssue::NoGitDirectory),
                    locks: vec![],
                    selections: vec![],
                },
                Search::Subfolders { incomplete: false },
            )
        }
    }
    impl Projects for Fake {
        fn projects(&self) -> Result<Vec<Project>> {
            Ok(vec![
                Project {
                    id: 1,
                    root: "removed".into(),
                    active: false,
                    search: Search::Root,
                },
                Project {
                    id: 2,
                    root: "chosen".into(),
                    active: true,
                    search: Search::Subfolders { incomplete: true },
                },
            ])
        }
        fn select(&mut self, root: &str, initial: Search) -> Result<()> {
            assert_eq!(root, "new");
            assert_eq!(initial, Search::Subfolders { incomplete: false });
            Ok(())
        }
        fn deselect(&mut self, _: i64) -> Result<()> {
            unreachable!()
        }
        fn append(&mut self, id: i64, s: Snapshot, search: Search) -> Result<()> {
            assert_eq!(search, Search::Subfolders { incomplete: false });
            assert_eq!((id, s.at), (2, 9));
            Err(HistoryError)
        }
        fn latest(&self, _: i64) -> Result<Option<(i64, Snapshot)>> {
            unreachable!()
        }
    }
    #[test]
    fn registration_defaults_to_subfolders_without_scanning() {
        register(&mut Fake, "new").unwrap();
    }
    #[test]
    fn skips_removed_and_reports_storage_failure() {
        assert!(rescan(&mut Fake, &Fake, 1, true, 9).is_err());
        assert!(rescan(&mut Fake, &Fake, 9, true, 9).is_err());
        assert!(rescan(&mut Fake, &Fake, 2, true, 9).is_err());
        assert!(scan(&mut Fake, &Fake, 9).is_err())
    }
}
