use super::{Failure, Repositories, Result, Slug};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Sbom,
    Alerts,
    Issues,
}
impl Source {
    pub fn key(self) -> &'static str {
        match self {
            Self::Sbom => "sbom",
            Self::Alerts => "alerts",
            Self::Issues => "issues",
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
    pub first_patched: Option<String>,
    pub ecosystem: String,
    pub name: String,
    pub ids: Vec<String>,
    pub state: String,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Issue {
    pub number: i64,
    pub title: String,
    pub created_at: i64,
    pub is_new: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Data {
    Sbom(Vec<Component>),
    Alerts(Vec<Alert>),
    Issues(Vec<Issue>),
}
impl Data {
    pub fn source(&self) -> Source {
        match self {
            Self::Sbom(_) => Source::Sbom,
            Self::Alerts(_) => Source::Alerts,
            Self::Issues(_) => Source::Issues,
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
// Opening a saved view never advances the baseline. A reopened old issue isn't a new filing.
fn mark_new(issues: &mut [Issue], previous: Option<(i64, Data)>) {
    let Some((since, Data::Issues(old))) = previous else {
        return;
    };
    let known = old
        .into_iter()
        .map(|i| i.number)
        .collect::<std::collections::BTreeSet<_>>();
    for issue in issues {
        issue.is_new = issue.created_at >= since && !known.contains(&issue.number);
    }
}

pub fn sync(
    store: &mut impl HistoryStore,
    client: &impl Fetch,
    id: i64,
    source: Source,
    at: i64,
) -> Result<()> {
    let repo = super::selected(store, id)?;
    let previous = if source == Source::Issues {
        store.history(id, source)?.last
    } else {
        None
    };
    let result = client.fetch(&repo, source).and_then(|mut data| {
        if let Data::Issues(items) = &mut data {
            mark_new(items, previous);
        }
        if data.source() == source {
            Ok(data)
        } else {
            Err(Failure::Invalid)
        }
    });
    store.record(id, source, at, &result)?;
    result.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguish_new_filings_from_existing_and_reopened_issues() {
        let issue = |number, created_at| Issue {
            number,
            created_at,
            title: "Example".into(),
            is_new: false,
        };
        let mut items = [issue(1, 10), issue(2, 9), issue(3, 10)];
        mark_new(&mut items, Some((10, Data::Issues(vec![issue(1, 10)]))));
        assert_eq!(items.map(|i| i.is_new), [false, false, true]);
    }
}
