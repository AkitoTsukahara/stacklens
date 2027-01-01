use super::{Failure, Repositories, Result, Slug};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Sbom,
    Alerts,
}
impl Source {
    pub fn key(self) -> &'static str {
        match self {
            Self::Sbom => "sbom",
            Self::Alerts => "alerts",
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct Component {
    pub key: String,
    pub ecosystem: String,
    pub name: String,
    pub version: Option<String>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Alert {
    pub number: i64,
    pub manifest: String,
    pub ecosystem: String,
    pub name: String,
    pub ids: Vec<String>,
    pub state: String,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Data {
    Sbom(Vec<Component>),
    Alerts(Vec<Alert>),
}
impl Data {
    pub fn source(&self) -> Source {
        match self {
            Self::Sbom(_) => Source::Sbom,
            Self::Alerts(_) => Source::Alerts,
        }
    }
}
#[derive(Default)]
pub struct History {
    pub attempted: Option<i64>,
    pub failure: Option<Failure>,
    pub last: Option<(i64, Data)>,
}
pub trait HistoryStore: Repositories {
    fn record(&mut self, id: i64, source: Source, at: i64, response: &Result<Data>) -> Result<()>;
    fn history(&self, id: i64, source: Source) -> Result<History>;
}
pub trait Fetch {
    fn fetch(&self, slug: &Slug, source: Source) -> Result<Data>;
}
pub fn sync(
    store: &mut impl HistoryStore,
    client: &impl Fetch,
    id: i64,
    source: Source,
    at: i64,
) -> Result<()> {
    let repo = super::selected(store, id)?;
    let result = client.fetch(&repo, source).and_then(|data| {
        if data.source() == source {
            Ok(data)
        } else {
            Err(Failure::Invalid)
        }
    });
    store.record(id, source, at, &result)?;
    result.map(|_| ())
}
