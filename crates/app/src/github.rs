//! Authenticated reads are explicit and bound to an active repository selection.
pub mod data;
use crate::history::HistoryError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Slug(String);
impl Slug {
    pub fn parse(raw: &str) -> Option<Self> {
        let (owner, repo) = raw.split_once('/')?;
        if owner.is_empty()
            || owner.len() > 39
            || owner.starts_with('-')
            || owner.ends_with('-')
            || !owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || repo.is_empty()
            || repo.len() > 100
            || matches!(repo, "." | "..")
            || !repo
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return None;
        }
        Some(Self(raw.to_ascii_lowercase()))
    }
    pub fn name(&self) -> &str {
        &self.0
    }
}
pub struct Repository {
    pub id: i64,
    pub slug: Slug,
    pub active: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Authentication,
    Permission,
    Unavailable,
    Disabled,
    Transport,
    Invalid,
    Limit,
    Storage,
    Inactive,
}
pub type Result<T> = std::result::Result<T, Failure>;
impl From<HistoryError> for Failure {
    fn from(_: HistoryError) -> Self {
        Self::Storage
    }
}
pub trait Repositories {
    fn repositories(&self) -> Result<Vec<Repository>>;
    fn enable(&mut self, slug: &Slug) -> Result<()>;
    fn disable(&mut self, id: i64) -> Result<()>;
}
pub fn selected(store: &impl Repositories, id: i64) -> Result<Slug> {
    store
        .repositories()?
        .into_iter()
        .find(|r| r.id == id && r.active)
        .map(|r| r.slug)
        .ok_or(Failure::Inactive)
}
pub trait Access {
    fn check(&self, repo: &Slug) -> Result<()>;
}
pub fn verify(store: &impl Repositories, remote: &impl Access, id: i64) -> Result<()> {
    remote.check(&selected(store, id)?)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[derive(Default)]
    struct Fake {
        active: bool,
        calls: Cell<u32>,
    }
    impl Repositories for Fake {
        fn repositories(&self) -> Result<Vec<Repository>> {
            Ok(vec![Repository {
                id: 1,
                slug: Slug::parse("org/chosen").unwrap(),
                active: self.active,
            }])
        }
        fn enable(&mut self, _: &Slug) -> Result<()> {
            self.active = true;
            Ok(())
        }
        fn disable(&mut self, _: i64) -> Result<()> {
            self.active = false;
            Ok(())
        }
    }
    impl Access for Fake {
        fn check(&self, repo: &Slug) -> Result<()> {
            assert_eq!(repo.name(), "org/chosen");
            self.calls.set(self.calls.get() + 1);
            Err(Failure::Permission)
        }
    }
    #[test]
    fn explicit_selection_only() {
        for invalid in [
            "org/..",
            "org/user/repo",
            "org/repo?x",
            "user@evil/repo",
            "org/%2e",
        ] {
            assert!(Slug::parse(invalid).is_none())
        }
        let mut f = Fake::default();
        assert_eq!(verify(&f, &f, 1), Err(Failure::Inactive));
        f.enable(&Slug::parse("org/chosen").unwrap()).unwrap();
        assert_eq!(verify(&f, &f, 2), Err(Failure::Inactive));
        assert_eq!(f.calls.get(), 0);
        assert_eq!(verify(&f, &f, 1), Err(Failure::Permission));
        f.disable(1).unwrap();
        assert_eq!(verify(&f, &f, 1), Err(Failure::Inactive));
        assert_eq!(f.calls.get(), 1);
    }
}
