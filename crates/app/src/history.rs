//! Record one macOS observation, or read a consistent view of the saved history.

use crate::collection::{Collection, Collector, Observations, collect_assets, composer_inventory};
use crate::{Inventory, ReleaseSource, inspect_os};
use stacklens_domain::MacOsRelease;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt<T> {
    pub id: i64,
    pub source: String,
    pub unix_seconds: i64,
    pub result: T,
}

#[derive(Debug, PartialEq, Eq)]
pub struct OsHistory {
    pub latest: Attempt<Inventory>,
    pub last_success: Option<Attempt<MacOsRelease>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct HistoryError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanTime {
    pub id: i64,
    pub unix_seconds: i64,
}

pub trait ScanLog {
    /// Append exactly one attempt. The assigned ID orders attempts even if the clock changes.
    fn append(
        &mut self,
        source: &str,
        unix_seconds: i64,
        result: Inventory,
        collections: &[Collection],
    ) -> Result<i64, HistoryError>;

    fn collections(&self, id: i64) -> Result<Vec<Collection>, HistoryError>;

    /// A missing ID is distinct from an existing scan with no confirmed assets.
    fn outcome(&self, id: i64) -> Result<Option<Inventory>, HistoryError>;

    /// Newest first, up to the latest ID displayed by this reader.
    fn scans_through(&self, latest: i64) -> Result<Vec<ScanTime>, HistoryError>;

    /// Read both results from the same snapshot. Only an empty log returns Ok(None).
    fn history(&self) -> Result<Option<OsHistory>, HistoryError>;
}

pub struct DeviceHistory {
    pub os: OsHistory,
    pub composer: Option<Observations>,
    pub groups: Vec<Collection>,
}

/// Use the saved attempt ID for every collection, even if another scan finishes during the read.
pub fn latest_inventory(log: &impl ScanLog) -> Result<Option<DeviceHistory>, HistoryError> {
    let Some(os) = log.history()? else {
        return Ok(None);
    };
    let (groups, other) = log
        .collections(os.latest.id)?
        .into_iter()
        .partition(|c| crate::collection::ADDITIONAL_SOURCES.contains(&c.source.as_str()));
    let composer = composer_inventory(other);
    Ok(Some(DeviceHistory {
        os,
        composer,
        groups,
    }))
}

pub fn scan_os<S: ReleaseSource>(
    source: &S,
    log: &mut impl ScanLog,
    unix_seconds: i64,
) -> Result<i64, HistoryError> {
    scan_device(source, &[], log, unix_seconds)
}

pub fn scan_device<S: ReleaseSource>(
    source: &S,
    collectors: &[&dyn Collector],
    log: &mut impl ScanLog,
    unix_seconds: i64,
) -> Result<i64, HistoryError> {
    let os = inspect_os(source);
    let collections = collect_assets(collectors);
    log.append(S::NAME, unix_seconds, os, &collections)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ReadError;

    #[derive(Default)]
    struct MemoryLog {
        attempts: Vec<Attempt<Inventory>>,
        collections: std::collections::BTreeMap<i64, Vec<Collection>>,
        unavailable: bool,
    }

    impl ScanLog for MemoryLog {
        fn append(
            &mut self,
            source: &str,
            unix_seconds: i64,
            result: Inventory,
            collections: &[Collection],
        ) -> Result<i64, HistoryError> {
            if self.unavailable {
                return Err(HistoryError);
            }
            let id = self.attempts.len() as i64 + 1;
            self.attempts.push(Attempt {
                id,
                source: source.to_owned(),
                unix_seconds,
                result,
            });
            self.collections.insert(id, collections.to_vec());
            Ok(id)
        }

        fn outcome(&self, id: i64) -> Result<Option<Inventory>, HistoryError> {
            if self.unavailable {
                return Err(HistoryError);
            }
            Ok(self
                .attempts
                .iter()
                .find(|a| a.id == id)
                .map(|a| a.result.clone()))
        }

        fn collections(&self, id: i64) -> Result<Vec<Collection>, HistoryError> {
            self.collections.get(&id).cloned().ok_or(HistoryError)
        }

        fn scans_through(&self, latest: i64) -> Result<Vec<ScanTime>, HistoryError> {
            Ok(self
                .attempts
                .iter()
                .rev()
                .filter(|a| a.id <= latest)
                .map(|a| ScanTime {
                    id: a.id,
                    unix_seconds: a.unix_seconds,
                })
                .collect())
        }

        fn history(&self) -> Result<Option<OsHistory>, HistoryError> {
            if self.unavailable {
                return Err(HistoryError);
            }
            Ok(self.attempts.last().map(|latest| OsHistory {
                latest: latest.clone(),
                last_success: self.attempts.iter().rev().find_map(|a| match &a.result {
                    Inventory::Observed(os) => Some(Attempt {
                        id: a.id,
                        source: a.source.clone(),
                        unix_seconds: a.unix_seconds,
                        result: os.clone(),
                    }),
                    _ => None,
                }),
            }))
        }
    }

    struct Unavailable;
    impl ReleaseSource for Unavailable {
        const NAME: &'static str = "fixture";
        fn read(&self) -> Result<MacOsRelease, ReadError> {
            Err(ReadError::UnsupportedPlatform)
        }
    }

    #[test]
    fn records_unsupported_without_a_release() {
        let mut log = MemoryLog::default();
        let id = scan_os(&Unavailable, &mut log, 100).unwrap();
        let saved = log.history().unwrap().unwrap();
        assert_eq!(
            saved.latest,
            Attempt {
                id,
                source: "fixture".into(),
                unix_seconds: 100,
                result: Inventory::Unsupported
            }
        );
        assert_eq!(saved.last_success, None);
        assert_eq!(log.attempts.len(), 1);
    }

    #[test]
    fn distinguishes_store_errors_from_empty_history_and_source_errors() {
        let mut log = MemoryLog::default();
        scan_os(&Unavailable, &mut log, 100).unwrap();
        let before = log.history().unwrap();
        log.unavailable = true;
        assert_eq!(scan_os(&Unavailable, &mut log, 200), Err(HistoryError));
        assert_eq!(log.history(), Err(HistoryError));
        assert_eq!(crate::export::components(&log, 1), Err(HistoryError));
        log.unavailable = false;
        assert_eq!(log.history().unwrap(), before);
    }

    #[test]
    fn memory_log_preserves_the_last_success() {
        let mut log = MemoryLog::default();
        super::contract::check_comparison(&mut MemoryLog::default());
        super::contract::check_global_packages(&mut MemoryLog::default());
        super::contract::check_history(&mut log);
        super::contract::check_collections(&mut log);
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod contract {
    use super::*;
    use crate::ReadError;

    struct Source(Result<MacOsRelease, ReadError>);
    impl ReleaseSource for Source {
        const NAME: &'static str = "fixture";
        fn read(&self) -> Result<MacOsRelease, ReadError> {
            self.0.clone()
        }
    }

    /// Exercise the same sequence against a fake and each persistent adapter.
    pub fn check_history(log: &mut impl ScanLog) {
        assert_eq!(log.history(), Ok(None));
        let release = MacOsRelease::parse("15.1", "24B83").unwrap();
        let first = scan_os(&Source(Ok(release.clone())), log, 100).unwrap();
        let success = Attempt {
            id: first,
            source: "fixture".into(),
            unix_seconds: 100,
            result: release.clone(),
        };
        let saved = log.history().unwrap().unwrap();
        assert_eq!(saved.latest.result, Inventory::Observed(release));
        assert_eq!(saved.last_success.as_ref(), Some(&success));

        let second = scan_os(&Source(Err(ReadError::InvalidOutput)), log, 200).unwrap();
        assert!(second > first);
        let original = crate::export::components(log, first).unwrap().unwrap();
        assert_eq!(original.len(), 1);
        assert_eq!(original[0].version.as_deref(), Some("15.1"));
        assert_eq!(
            crate::export::components(log, second).unwrap(),
            Some(vec![])
        );
        assert_eq!(crate::export::components(log, second + 1).unwrap(), None);
        let expected = OsHistory {
            latest: Attempt {
                id: second,
                source: "fixture".into(),
                unix_seconds: 200,
                result: Inventory::Failed(ReadError::InvalidOutput),
            },
            last_success: Some(success),
        };
        assert_eq!(log.history().unwrap(), Some(expected));

        // Saving order, not wall-clock time, determines "latest".
        let updated = MacOsRelease::parse("15.2", "24C101").unwrap();
        let third = scan_os(&Source(Ok(updated.clone())), log, 100).unwrap();
        let saved = log.history().unwrap().unwrap();
        assert_eq!(saved.latest.id, third);
        assert_eq!(
            saved.last_success,
            Some(Attempt {
                id: third,
                source: "fixture".into(),
                unix_seconds: 100,
                result: updated
            })
        );
    }

    pub fn check_collections(log: &mut impl ScanLog) {
        use crate::collection::{Failure, Gap, Observations};
        use stacklens_domain::asset::{Asset, Installation};

        struct Fixed(Collection);
        impl Collector for Fixed {
            fn source(&self) -> &str {
                &self.0.source
            }
            fn collect(&self) -> Observations {
                self.0.observations.clone()
            }
        }
        let brew = Fixed(Collection {
            source: "homebrew/composer".into(),
            observations: Observations {
                assets: vec![Asset {
                    name: "composer".into(),
                    installation: Installation::Homebrew {
                        prefix: "/brew".into(),
                        formula: "composer".into(),
                    },
                    path: "/brew/Cellar/composer/2/bin/composer".into(),
                    preferred: true,
                    aliases: vec!["/brew/bin/composer".into(), "/tools/composer".into()],
                    version: Some("2".into()),
                    evidence: "receipt".into(),
                }],
                checked_environments: Default::default(),
                absent: Default::default(),
                gaps: vec![],
            },
        });
        let manual = Fixed(Collection {
            source: "manual/composer".into(),
            observations: Observations {
                assets: vec![Asset {
                    name: "composer".into(),
                    installation: Installation::Manual,
                    path: "/fixture/composer.phar".into(),
                    preferred: false,
                    aliases: vec![],
                    version: None,
                    evidence: "PHAR manifest".into(),
                }],
                checked_environments: Default::default(),
                absent: ["/fixture/missing".into()].into(),
                gaps: vec![Gap {
                    path: "/fixture/private".into(),
                    reason: Failure::Unreadable,
                }],
            },
        });
        let empty = Fixed(Collection {
            source: "empty".into(),
            observations: Observations::default(),
        });
        let os = Source(Err(ReadError::CommandFailed));
        let id = scan_device(&os, &[&brew, &manual, &empty], log, 300).unwrap();
        let inventory = latest_inventory(log).unwrap().unwrap();
        assert_eq!(inventory.os.latest.id, id);
        let composer = inventory.composer.unwrap();
        assert_eq!(composer.assets.len(), 2);
        assert_eq!(composer.gaps.len(), 1);
        let next = scan_os(&os, log, 301).unwrap();
        assert!(latest_inventory(log).unwrap().unwrap().composer.is_none());
        assert!(log.collections(next).unwrap().is_empty());
        assert_eq!(
            log.collections(id).unwrap(),
            vec![brew.0, manual.0, empty.0]
        );
        assert_eq!(log.collections(next + 1), Err(HistoryError));
    }

    pub fn check_global_packages(log: &mut impl ScanLog) {
        use crate::collection::{COMPOSER_GLOBAL, NPM_GLOBAL};
        use crate::comparison::{Change, Selection, compare_inventory};
        use stacklens_domain::asset::{Asset, Installation, Manager};
        for (manager, source, name) in [
            (Manager::Composer, COMPOSER_GLOBAL, "vendor/tool"),
            (Manager::Npm, NPM_GLOBAL, "@scope/tool"),
        ] {
            let packages = |version: &str| Collection {
                source: source.into(),
                observations: Observations {
                    assets: ["/one", "/two"]
                        .into_iter()
                        .map(|env| Asset {
                            name: name.into(),
                            installation: Installation::Global {
                                manager,
                                environment: env.into(),
                            },
                            path: format!("{env}/{name}"),
                            aliases: vec![],
                            preferred: false,
                            version: Some(if env == "/one" {
                                version.into()
                            } else {
                                "1.0.0".into()
                            }),
                            evidence: "fixture".into(),
                        })
                        .collect(),
                    checked_environments: ["/one".into(), "/two".into()].into(),
                    ..Default::default()
                },
            };
            let a = log
                .append("fixture", 1, Inventory::Unsupported, &[packages("1.0.0")])
                .unwrap();
            let b = log
                .append("fixture", 2, Inventory::Unsupported, &[packages("1.1.0")])
                .unwrap();
            assert_eq!(log.collections(a).unwrap(), [packages("1.0.0")]);
            let Selection::Compared { diff, .. } =
                compare_inventory(log, b, Some((a, b))).unwrap().result
            else {
                panic!()
            };
            assert!(
                matches!(&diff.changes[..],[Change::Updated{before,after}] if before.path==format!("/one/{name}") && after.version.as_deref()==Some("1.1.0"))
            );
        }
    }

    pub fn check_comparison(log: &mut impl ScanLog) {
        use crate::collection::{Failure, Gap};
        use crate::comparison::{Selection, Uncertain, compare_inventory};
        use stacklens_domain::asset::{Asset, Installation};

        let mut sources = [
            Collection {
                source: "homebrew/composer".into(),
                observations: Observations::default(),
            },
            Collection {
                source: "manual/composer".into(),
                observations: Observations::default(),
            },
        ];
        sources[1].observations.assets.push(Asset {
            name: "composer".into(),
            installation: Installation::Manual,
            path: "/tools/composer".into(),
            aliases: vec![],
            preferred: false,
            version: Some("2.0.0".into()),
            evidence: "manifest".into(),
        });
        let first = log
            .append("fixture", 200, Inventory::Unsupported, &sources)
            .unwrap();
        assert!(matches!(
            compare_inventory(log, first, None).unwrap().result,
            Selection::FirstScan
        ));
        let second = log
            .append("fixture", 100, Inventory::Unsupported, &sources)
            .unwrap();
        sources[1].observations.assets.clear();
        sources[1].observations.gaps.push(Gap {
            path: "/tools/composer".into(),
            reason: Failure::Unreadable,
        });
        let third = log
            .append("fixture", 100, Inventory::Unsupported, &sources)
            .unwrap();
        let same = compare_inventory(log, second, None).unwrap();
        assert_eq!(
            same.scans,
            [
                ScanTime {
                    id: second,
                    unix_seconds: 100
                },
                ScanTime {
                    id: first,
                    unix_seconds: 200
                }
            ]
        );
        assert!(
            matches!(same.result,Selection::Compared{diff,gaps,..} if diff == Default::default() && gaps.is_empty())
        );
        let selected = compare_inventory(log, third, Some((first, third))).unwrap();
        let Selection::Compared {
            before,
            after,
            diff,
            gaps,
        } = selected.result
        else {
            panic!()
        };
        assert_eq!((before, after), (first, third));
        assert!(diff.changes.is_empty());
        assert_eq!(
            diff.uncertain,
            [Uncertain::NotChecked("/tools/composer".into())]
        );
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].scan, third);
        assert_eq!(gaps[0].gap.as_ref().unwrap().reason, Failure::Unreadable);
        for invalid in [(first, third + 1), (second, first), (first, first)] {
            assert!(matches!(
                compare_inventory(log, third, Some(invalid)).unwrap().result,
                Selection::Invalid
            ));
        }
    }
}
