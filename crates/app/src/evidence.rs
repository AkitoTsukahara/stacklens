//! Join only exact CVE aliases, keeping observations separate even on one GHSA.
use crate::assessment::Advisory;
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Epss {
    pub date: String,
    pub probabilities: BTreeMap<String, f64>,
}

#[derive(Debug)]
pub struct Kev {
    pub date: String,
    pub added: BTreeMap<String, String>,
}

pub fn is_cve(id: &str) -> bool {
    let Some((year, number)) = id.strip_prefix("CVE-").and_then(|s| s.split_once('-')) else {
        return false;
    };
    year.len() == 4
        && number.len() >= 4
        && year
            .bytes()
            .chain(number.bytes())
            .all(|c| c.is_ascii_digit())
}

#[derive(Debug, PartialEq)]
pub struct Evidence<'a> {
    pub cve: &'a str,
    pub probability: Option<f64>,
    pub listed_on: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub struct Sources<'a> {
    pub epss: Option<&'a Epss>,
    pub kev: Option<&'a Kev>,
}

impl<'a> Sources<'a> {
    pub fn for_advisory(self, advisory: &'a Advisory) -> Vec<Evidence<'a>> {
        self.for_aliases(&advisory.aliases)
    }
    pub fn for_aliases(self, aliases: &'a [String]) -> Vec<Evidence<'a>> {
        aliases
            .iter()
            .filter(|id| is_cve(id))
            .map(|id| Evidence {
                cve: id,
                probability: self.epss.and_then(|e| e.probabilities.get(id).copied()),
                listed_on: self.kev.and_then(|k| k.added.get(id).map(String::as_str)),
            })
            .collect()
    }
}

#[test]
fn distinct_aliases_never_exchange_evidence() {
    let mut item = Advisory {
        id: "GHSA-fixture".into(),
        aliases: vec!["vendor-123".into()],
        ranges: vec![],
        reference: String::new(),
        cvss: None,
        updated: None,
    };
    let epss = Epss {
        date: "2026-01-02".into(),
        probabilities: BTreeMap::from([("CVE-2026-1234".into(), 0.)]),
    };
    let kev = Kev {
        date: "2026-01-02".into(),
        added: BTreeMap::from([("CVE-2026-12345".into(), "2026-01-01".into())]),
    };
    let sources = Sources {
        epss: Some(&epss),
        kev: Some(&kev),
    };
    assert!(sources.for_advisory(&item).is_empty());
    item.aliases.extend([
        "CVE-2026-1234".into(),
        "CVE-2026-12345".into(),
        "CVE-2026-123".into(),
    ]);
    let rows = sources.for_advisory(&item);
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].probability, rows[0].listed_on), (Some(0.), None));
    assert_eq!(
        (rows[1].probability, rows[1].listed_on),
        (None, Some("2026-01-01"))
    );
}
