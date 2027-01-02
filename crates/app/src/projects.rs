use crate::history::HistoryError;
pub use stacklens_domain::selectors::{Resolution, Selection};
pub type Result<T> = std::result::Result<T, HistoryError>;

pub struct Project {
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
    fn select(&mut self, root: &str) -> Result<()>;
    fn deselect(&mut self, id: i64) -> Result<()>;
    fn append(&mut self, id: i64, snapshot: Snapshot) -> Result<()>;
    fn latest(&self, id: i64) -> Result<Option<(i64, Snapshot)>>;
}
pub trait WorkingTree {
    fn observe(&self, root: &str, at: i64) -> Snapshot;
}
pub fn scan(store: &mut impl Projects, reader: &impl WorkingTree, at: i64) -> Result<()> {
    for project in store.projects()?.into_iter().filter(|p| p.active) {
        store.append(project.id, reader.observe(&project.root, at))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Fake;
    impl WorkingTree for Fake {
        fn observe(&self, root: &str, at: i64) -> Snapshot {
            assert_eq!(root, "chosen");
            Snapshot {
                at,
                head: Err(HeadIssue::NoGitDirectory),
                locks: vec![],
                selections: vec![],
            }
        }
    }
    impl Projects for Fake {
        fn projects(&self) -> Result<Vec<Project>> {
            Ok(vec![
                Project {
                    id: 1,
                    root: "removed".into(),
                    active: false,
                },
                Project {
                    id: 2,
                    root: "chosen".into(),
                    active: true,
                },
            ])
        }
        fn select(&mut self, _: &str) -> Result<()> {
            unreachable!()
        }
        fn deselect(&mut self, _: i64) -> Result<()> {
            unreachable!()
        }
        fn append(&mut self, id: i64, s: Snapshot) -> Result<()> {
            assert_eq!((id, s.at), (2, 9));
            Err(HistoryError)
        }
        fn latest(&self, _: i64) -> Result<Option<(i64, Snapshot)>> {
            unreachable!()
        }
    }
    #[test]
    fn skips_removed_and_reports_storage_failure() {
        assert!(scan(&mut Fake, &Fake, 9).is_err())
    }
}
