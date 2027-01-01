//! Refresh and offline reads are separate use cases. Neither port accepts inventory data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncError {
    Transport,
    TooLarge,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoreError;

pub const LIMIT: usize = 4 * 1024 * 1024;

pub trait Feed {
    type Data;
    const ID: &'static str;
    const URL: &'static str;
    const DOWNLOAD_LIMIT: usize = LIMIT;
    fn prepare(bytes: Vec<u8>) -> Result<Vec<u8>, SyncError> {
        Ok(bytes)
    }
    fn decode(bytes: &[u8]) -> Result<Self::Data, SyncError>;
}

pub trait Download {
    fn get(&self, url: &'static str, limit: usize) -> Result<Vec<u8>, SyncError>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edition<T> {
    pub generation: i64,
    pub synced_at: i64,
    pub origin: String,
    pub data: T,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State<T> {
    pub attempted_at: Option<i64>,
    pub error: Option<SyncError>,
    pub current: Option<Edition<T>>,
}

impl<T> Default for State<T> {
    fn default() -> Self {
        Self {
            attempted_at: None,
            error: None,
            current: None,
        }
    }
}

pub trait CatalogStore {
    /// Replace the complete edition atomically on success, or record only the failure.
    fn record(
        &mut self,
        id: &str,
        origin: &str,
        at: i64,
        result: Result<&[u8], SyncError>,
    ) -> Result<(), StoreError>;
    fn read(&self, id: &str) -> Result<State<Vec<u8>>, StoreError>;
}

pub fn refresh<F: Feed>(
    download: &impl Download,
    store: &mut impl CatalogStore,
    at: i64,
) -> Result<(), StoreError> {
    let result = download.get(F::URL, F::DOWNLOAD_LIMIT).and_then(|bytes| {
        if bytes.len() > F::DOWNLOAD_LIMIT {
            return Err(SyncError::TooLarge);
        }
        let bytes = F::prepare(bytes)?;
        if bytes.len() > LIMIT {
            return Err(SyncError::TooLarge);
        }
        F::decode(&bytes)?;
        Ok(bytes)
    });
    store.record(F::ID, F::URL, at, result.as_deref().map_err(|e| *e))
}

/// Revalidate cached data, including its source, without granting network access.
pub fn offline<F: Feed>(store: &impl CatalogStore) -> Result<State<F::Data>, StoreError> {
    let State {
        attempted_at,
        error,
        current,
    } = store.read(F::ID)?;
    let current = match current {
        Some(e) => {
            if e.origin != F::URL || e.data.len() > LIMIT {
                return Err(StoreError);
            }
            let data = F::decode(&e.data).map_err(|_| StoreError)?;
            Some(Edition {
                generation: e.generation,
                synced_at: e.synced_at,
                origin: e.origin,
                data,
            })
        }
        None => None,
    };
    Ok(State {
        attempted_at,
        error,
        current,
    })
}

#[cfg(any(test, feature = "test-support"))]
pub mod contract {
    use super::*;
    struct Example;
    impl Feed for Example {
        type Data = u8;
        const ID: &str = "example";
        const URL: &str = "https://example.org/test";
        fn decode(bytes: &[u8]) -> Result<u8, SyncError> {
            match bytes {
                [v] => Ok(*v),
                _ => Err(SyncError::Invalid),
            }
        }
    }
    struct Response(Result<Vec<u8>, SyncError>);
    impl Download for Response {
        fn get(&self, url: &'static str, limit: usize) -> Result<Vec<u8>, SyncError> {
            assert_eq!(url, Example::URL);
            assert_eq!(limit, LIMIT);
            self.0.clone()
        }
    }
    pub fn exercise(store: &mut impl CatalogStore) {
        assert_eq!(offline::<Example>(store).unwrap(), State::default());
        store
            .record("other", "https://example.org/other", 1, Ok(&[3]))
            .unwrap();
        let other = store.read("other").unwrap();
        refresh::<Example>(&Response(Err(SyncError::Transport)), store, 2).unwrap();
        let failed = offline::<Example>(store).unwrap();
        assert_eq!(failed.error, Some(SyncError::Transport));
        assert!(failed.current.is_none());
        refresh::<Example>(&Response(Ok(vec![42])), store, 3).unwrap();
        let saved = offline::<Example>(store).unwrap();
        assert_eq!(saved.current.as_ref().unwrap().data, 42);
        assert_eq!(saved.current.as_ref().unwrap().synced_at, 3);
        for (response, error) in [
            (Err(SyncError::Transport), SyncError::Transport),
            (Ok(vec![]), SyncError::Invalid),
            (Ok(vec![1; LIMIT + 1]), SyncError::TooLarge),
        ] {
            refresh::<Example>(&Response(response), store, 4).unwrap();
            let state = offline::<Example>(store).unwrap();
            assert_eq!(state.current, saved.current);
            assert_eq!(state.error, Some(error));
            assert_eq!(state.attempted_at, Some(4));
        }
        refresh::<Example>(&Response(Ok(vec![43])), store, 5).unwrap();
        let last = offline::<Example>(store).unwrap();
        assert_eq!(last.error, None);
        assert_eq!(
            last.current.unwrap(),
            Edition {
                generation: 2,
                synced_at: 5,
                origin: Example::URL.into(),
                data: 43
            }
        );
        assert_eq!(store.read("other").unwrap(), other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Memory(std::collections::BTreeMap<String, State<Vec<u8>>>);
    impl CatalogStore for Memory {
        fn read(&self, id: &str) -> Result<State<Vec<u8>>, StoreError> {
            Ok(self.0.get(id).cloned().unwrap_or_default())
        }
        fn record(
            &mut self,
            id: &str,
            origin: &str,
            at: i64,
            result: Result<&[u8], SyncError>,
        ) -> Result<(), StoreError> {
            let s = self.0.entry(id.into()).or_default();
            s.attempted_at = Some(at);
            s.error = result.err();
            if let Ok(bytes) = result {
                s.current = Some(Edition {
                    generation: s.current.as_ref().map_or(1, |e| e.generation + 1),
                    synced_at: at,
                    origin: origin.into(),
                    data: bytes.to_vec(),
                });
            }
            Ok(())
        }
    }
    #[test]
    fn records_refreshes_independently() {
        contract::exercise(&mut Memory::default());
    }
}
