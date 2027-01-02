//! Offline restore has a strict order: validate the replacement, preserve the
//! current state, then switch the database. No user-controlled filesystem paths.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Empty,
    Invalid,
    KeyMismatch,
    Busy,
    Storage,
}

#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd)]
pub struct Id(String);

impl Id {
    pub fn parse(text: &str) -> Option<Self> {
        let (time, sequence) = text.strip_prefix("sl-")?.split_once('-')?;
        (time.len() == 10
            && sequence.len() == 3
            && time
                .bytes()
                .chain(sequence.bytes())
                .all(|b| b.is_ascii_digit()))
        .then(|| Self(text.to_owned()))
    }
    pub fn label(&self) -> &str {
        &self.0
    }
}

pub trait Archive {
    type Staged;
    fn list(&self) -> Result<Vec<Id>, Error>;
    fn save(&self, now: i64) -> Result<Id, Error>;
    fn stage(&self, id: &Id) -> Result<Self::Staged, Error>;
    fn preserve(&self, now: i64) -> Result<Option<String>, Error>;
    fn install(&self, staged: Self::Staged) -> Result<(), Error>;
}

pub fn restore(store: &impl Archive, id: &Id, now: i64) -> Result<Option<String>, Error> {
    let staged = store.stage(id)?;
    let previous = store.preserve(now)?;
    store.install(staged)?;
    Ok(previous)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    struct Fake(RefCell<Vec<&'static str>>, Option<Error>);
    impl Archive for Fake {
        type Staged = ();
        fn list(&self) -> Result<Vec<Id>, Error> {
            unreachable!()
        }
        fn save(&self, _: i64) -> Result<Id, Error> {
            unreachable!()
        }
        fn stage(&self, _: &Id) -> Result<(), Error> {
            self.0.borrow_mut().push("check");
            if self.1 == Some(Error::Invalid) {
                return Err(Error::Invalid);
            }
            Ok(())
        }
        fn preserve(&self, _: i64) -> Result<Option<String>, Error> {
            self.0.borrow_mut().push("preserve");
            if self.1 == Some(Error::Storage) {
                return Err(Error::Storage);
            }
            Ok(Some("old".into()))
        }
        fn install(&self, _: ()) -> Result<(), Error> {
            self.0.borrow_mut().push("install");
            Ok(())
        }
    }
    #[test]
    fn reject_paths_and_never_replace_on_validation_or_snapshot_failure() {
        for bad in [
            "",
            "..",
            "/tmp",
            "sl-1234567890-00/",
            "sl-1234567890-001/..",
            "sl-1234567890-001\n",
        ] {
            assert!(Id::parse(bad).is_none());
        }
        let id = Id::parse("sl-1234567890-001").unwrap();
        for (error, n) in [
            (Some(Error::Invalid), 1),
            (Some(Error::Storage), 2),
            (None, 3),
        ] {
            let fake = Fake(Default::default(), error);
            assert_eq!(restore(&fake, &id, 100).err(), error);
            assert_eq!(&*fake.0.borrow(), &["check", "preserve", "install"][..n]);
        }
    }
}
