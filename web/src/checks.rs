use crate::{database_path, now};
use laravel::prelude::*;
use serde_json::{Value, json};
use stacklens_app::assessment::{Reason, Status};
use stacklens_app::catalog::{Feed, SyncError, refresh};
use stacklens_app::cooldown::{self, Settings, Timing};
use stacklens_app::evidence::Sources;
use stacklens_app::guidance::Guidance;
use stacklens_app::history::{DeviceHistory, HistoryError};
use stacklens_app::report::{self, Snapshot, snapshot};
use stacklens_app::runtime::{self, Phase, RuntimeCheck};
use stacklens_app::updates::{self, Release, Update};
use stacklens_app::{
    decision::Decisions,
    hold::{self, Store as _},
    package_decision::Store as _,
    priority,
};
use stacklens_infra::feeds::distribution::{BrewFeed, PharFeed};
use stacklens_infra::feeds::evidence::{EpssFeed, KevFeed};
use stacklens_infra::feeds::macos::MacFeed;
use stacklens_infra::feeds::runtime::{NodeFeed, PhpFeed};
use stacklens_infra::feeds::{PublicDownload, composer::ComposerFeed};
use stacklens_infra::sqlite::SqliteLog;

pub async fn sync<F: Feed + 'static>(request: Request) -> laravel::Result<Redirect> {
    let path = database_path();
    let saved = tokio::task::spawn_blocking(move || {
        let mut log = SqliteLog::open(&path?)?;
        refresh::<F>(&PublicDownload, &mut log, now()?).map_err(|_| HistoryError)
    })
    .await
    .map_err(|_| laravel::abort(500))?;
    if saved.is_err() {
        request.session()?.flash("sync_failed", true);
    }
    Ok(Redirect::to("/").status(303))
}

fn source<T>(s: &Snapshot<T>, title: &str) -> Value {
    let error = s.error.map(|e| match e {
        SyncError::Transport => "Download failed",
        SyncError::TooLarge => "Response too large",
        SyncError::Invalid => "Invalid or unreadable data",
    });
    json!({"id":s.id,"url":s.url,"title":title,"generation":s.generation.map(|v|v.to_string()),
        "attemptedAt":s.attempted_at,"syncedAt":s.synced_at,"stale":s.stale,"error":error})
}

fn copy_check(check: report::CopyCheck<'_>, sources: Sources<'_>) -> Value {
    let guidance = check.guidance.map(|g| match g {
        Guidance::Brew { command } => json!({"source":"brew","command":command,"url":"https://docs.brew.sh/Manpage",
            "steps":"Verify the Homebrew prefix and check for pinned or multiple kegs. Upgrade the composer formula in that prefix, then rescan. Other kegs may remain."}),
        Guidance::Manual => json!({"source":"phar","command":null,"url":"https://getcomposer.org/download/",
            "steps":"Verify this file and its ownership. Choose a compatible PHAR from the official downloads, verify its published checksum and replace only this copy. Preserve permissions and rescan."}),
    });
    let result = check.assessment;
    let status = match result.status {
        Status::Affected => "Affected",
        Status::Clear => "Checked · no matches",
        Status::Unknown => "Unknown",
        Status::Unsupported => "Out of scope",
        Status::Failed => "Check failed",
    };
    let reason = match result.reason {
        Reason::Matched => "Version falls within an upstream affected range.",
        Reason::OutsideRanges => "Outside the ranges in the saved Composer advisories.",
        Reason::Patched => "Distribution fix confirmed.",
        Reason::CheckDistribution => "Upstream match. Homebrew patch status is unverified.",
        Reason::MissingVersion => "A stable release version is required.",
        Reason::NoData => "Sync Composer advisories to check this copy.",
        Reason::OtherProduct => "Only Composer itself is checked.",
        Reason::ReadFailed => "No usable advisory data. Retry sync.",
    };
    let findings: Vec<_> = result
        .findings
        .iter()
        .map(|f| {
            let a = f.advisory;
            let evidence: Vec<_> = sources.for_advisory(a).iter().map(|e| json!({
                "cve":e.cve,"epss":e.probability,"listedOn":e.listed_on,
            })).collect();
            json!({"cvss":a.cvss.map(|v|v as f64/10.),"updated":a.updated,"evidence":evidence,"id":a.id,"aliases":a.aliases,"url":a.reference,
                "start":f.range.start.map(|v|v.to_string()),
                "end":f.range.end_exclusive.map(|v|v.to_string()),
                "fixed":f.range.fixed.map(|v|v.to_string())})
        })
        .collect();
    json!({"guidance":guidance,"path":check.path,"scan":check.scan_id.to_string(),"generation":check.generation.map(|v|v.to_string()),"status":status,"reason":reason,"findings":findings})
}

fn runtime_check(c: RuntimeCheck<'_>) -> Value {
    let status = match c.phase {
        Phase::Active => "Active",
        Phase::SecurityOnly => "Security fixes only",
        Phase::Maintenance => "Maintenance",
        Phase::Ended => "End of life",
        Phase::Unknown => "Unknown",
    };
    let transition = c
        .schedule
        .and_then(|s| s.transition.as_ref())
        .map(|d| d.label());
    let end = c.schedule.and_then(|s| s.end.as_ref()).map(|d| d.label());
    json!({"name":c.name,"version":c.version,"path":c.path,"source":c.source,"series":c.series,
        "status":status,"transition":transition,"end":end})
}

fn release(r: &Release) -> Value {
    json!({"version":r.label,"builds":r.builds})
}

fn mac_check(update: Update<'_>) -> Value {
    use updates::Status::*;
    let reason = match update.status {
        Current => "This build matches the latest release in its series in the saved feed.",
        Candidate => "The saved feed lists a newer release in this series.",
        UnknownBuild => "Unknown version and build combination. Check Software Update on this Mac.",
        UnknownSeries => "This macOS series is outside the saved feed.",
        NoData => "Sync macOS releases to check for updates.",
        Failed => "No usable macOS release data. Retry sync.",
    };
    json!({"reason":reason,"incomplete":!matches!(update.status,Current | Candidate),"sameSeries":update.same_series.map(release),
        "migration":update.migration.map(release)})
}

fn task((item, timing): (priority::Task, Timing)) -> Value {
    use priority::{Kind, Reason};
    let reason = match item.kind.reason() {
        Reason::Security if matches!(item.kind, Kind::Update { .. }) => {
            "Release includes security fixes"
        }
        Reason::ExploitedInUse => "CISA KEV · confirmed use",
        Reason::Exploited => "Exploitation confirmed by CISA KEV",
        Reason::EndOfLife => "Upstream support has ended",
        Reason::Security => "Affected upstream range · exploitation unconfirmed",
        Reason::Routine => "Release available · check compatibility",
    };
    let (kind, severity) = match item.kind {
        Kind::Vulnerability {
            cvss,
            uncertain_patch,
            ..
        } => (
            if uncertain_patch {
                "Verify distribution fix"
            } else {
                "Security fix"
            },
            Some(cvss.map_or("CVSS unknown".into(), |score| {
                format!("CVSS {:.1}", score as f64 / 10.)
            })),
        ),
        Kind::EndOfLife => ("End of life", None),
        Kind::Update { security: true, .. } => ("Security fix", None),
        Kind::Update { .. } => ("Routine update", None),
    };
    let (state, until) = match timing {
        Timing::Ready => ("ready", None),
        Timing::WarnNow => ("security", None),
        Timing::HoldUntil(t) => ("hold", Some(t)),
        Timing::UnknownDate => ("unknown", None),
    };
    json!({"timing":state,"until":until,"kind":kind,"reason":reason,"severity":severity,"name":item.name,"path":item.path,
        "package":item.package,"advisory":item.advisory,"source":item.source})
}

pub fn props(log: Option<&SqliteLog>, history: Option<&DeviceHistory>, now: i64) -> Value {
    use stacklens_app::{
        impact::{Catalogs, Report},
        packages,
    };
    use stacklens_infra::feeds::packages::{Npm, Packagist};
    let php_packages = snapshot::<Packagist>(log, now);
    let npm_packages = snapshot::<Npm>(log, now);
    let feeds = Catalogs {
        packagist: &php_packages,
        npm: &npm_packages,
    };
    let mut impact = Report::default();
    if let Some(store) = log {
        impact.github(store, &feeds);
    }
    let epss = snapshot::<EpssFeed>(log, now);
    let kev = snapshot::<KevFeed>(log, now);
    let sources = Sources {
        epss: epss.data.as_deref(),
        kev: kev.data.as_ref(),
    };
    let targets = log
        .map(|db| packages::targets(db, history))
        .transpose()
        .ok()
        .map(Option::unwrap_or_default);
    let mut overview = stacklens_app::overview::Overview::default();
    let packages = targets.as_ref().map(|items| {
        let mut rows = Vec::new();
        for p in items {
            let feed = feeds.feed(p.manager);
            impact.package(p, &feeds, false);
            let check = p.check(feed);
            use packages::{Gap, Reason};
            let reason = check.reason.map(|reason| match reason {
                Reason::NotSynced => "notSynced",
                Reason::FeedUnavailable => "unavailable",
                Reason::Assessment(Gap::Version) => "version",
                Reason::Assessment(Gap::Identity) => "identity",
                Reason::Assessment(Gap::Ranges) => "ranges",
            });
            let risks=check.hits.iter().map(|notice| {
                let risk=p.risk(notice,sources);
                overview.include(rows.len(),p,feed.id,&risk);
                let evidence = risk.evidence.iter().map(|e|json!({
                    "cve":e.cve,"epss":e.probability,"listedOn":e.listed_on
                })).collect::<Vec<_>>();
                json!({"id":notice.id,"fixed":risk.fixed,"severity":format!("{:?}",notice.severity),
                    "cvss":notice.cvss.map(|s|s as f64/10.),"evidence":evidence})
            }).collect::<Vec<_>>();
            let hits = check.hits.iter().map(|a| &a.id).collect::<Vec<_>>();
            rows.push(json!({
                "scan":p.scan.map(|id| id.to_string()),"source":feed.id,"scope":p.scope,"observed":p.observed,"revision":p.revision,
                "inactive":p.inactive,"position":p.position,"name":p.name,"version":p.version,
                "complete":reason.is_none(),"reason":reason,"hits":hits,"risks":risks,"generation":feed.generation.map(|v|v.to_string()),"unverified":check.unverified
            }));
        }
        rows
    });
    let advisories = snapshot::<ComposerFeed>(log, now);
    let rechecks = crate::verification::props(log, history.map(|h| h.os.latest.id), &advisories);
    let brew = snapshot::<BrewFeed>(log, now);
    let phar = snapshot::<PharFeed>(log, now);
    let versions = |s: &Snapshot<Vec<stacklens_app::assessment::Version>>| {
        s.data
            .as_ref()
            .map(|v| v.iter().map(ToString::to_string).collect::<Vec<_>>())
    };

    let copies = report::composer(history, &advisories);
    impact.copies(history, &copies, &advisories);
    let php = snapshot::<PhpFeed>(log, now);
    let node = snapshot::<NodeFeed>(log, now);
    let support = runtime::checks(history, &php, &node, now);
    let mac = snapshot::<MacFeed>(log, now);
    let update = updates::check(history, &mac);
    let stored = log.map(Settings::cooldown).transpose();
    let unavailable = stored.is_err();
    let policy = stored.ok().flatten().unwrap_or_default();
    let tasks = priority::tasks(
        &copies,
        sources,
        &support,
        std::mem::take(&mut overview.tasks),
        update.as_ref(),
    );
    let schedule = cooldown::schedule(tasks, policy, now);
    let decisions = log
        .map(|db| db.decisions())
        .transpose()
        .ok()
        .map(Option::unwrap_or_default);
    let package_decisions = log
        .map(|db| db.package_decisions())
        .transpose()
        .ok()
        .map(Option::unwrap_or_default);
    let updates = log
        .map(|db| db.update_holds())
        .transpose()
        .ok()
        .map(Option::unwrap_or_default);
    let generations = [
        (php.id, php.generation),
        (node.id, node.generation),
        (mac.id, mac.generation),
    ];
    let priorities: Vec<_> = schedule.ready.into_iter().map(|pair|{
        let item=&pair.0;
        let mut device=None;
        let held=(||{
            if let Some(index)=item.package {
                let target=targets.as_ref()?.get(index)?;
                return hold::package(package_decisions.as_deref()?,item,target,now);
            }
            if item.source=="composer" {
                return hold::composer(decisions.as_deref()?,item,history?,log?,now);
            }
            let target=hold::Update::for_task(item,history?)?;
            let generation=generations.iter().find(|(id,_)| *id==item.source)?.1?;
            let entries=updates.as_ref()?;
            device=Some(json!({"scan":history?.os.latest.id.to_string(),"generation":generation.to_string()}));
            entries.iter().find(|(key,_)|key==&target).map(|(_,d)| d).filter(|d| d.on_hold(now))
        })();
        let mut value=task(pair);
        if let Some(device)=device {value["device"]=device;}
        if let Some(d)=held {
            value["hold"]=json!({"reason":d.reason,"review":d.review.as_ref().map(|r|r.label())});
        }
        value
    }).collect();
    let deferred: Vec<_> = schedule.deferred.into_iter().map(task).collect();
    let groups = overview
        .groups()
        .into_iter()
        .map(|g| {
            json!({
                "name":g.name,"source":g.source,"id":g.id,"severity":format!("{:?}",g.severity),
                "exploited":g.exploited,"rows":g.rows,"environments":g.scopes.len()
            })
        })
        .collect::<Vec<_>>();
    let composer: Vec<_> = copies.into_iter().map(|c| copy_check(c, sources)).collect();
    let runtimes: Vec<_> = support.into_iter().map(runtime_check).collect();
    let os = update.map(mac_check);
    let registry_allowed = log
        .and_then(|s| stacklens_app::github::registry::Permission::registry_allowed(s).ok())
        .unwrap_or(false);
    json!({
        "registryAllowed":registry_allowed,
        "cooldown":{"days":policy.days(),"bypass":policy.bypass_security,"unavailable":unavailable},
        "deferred":deferred,
        "rechecks": rechecks,
        "updateHoldsUnavailable": updates.is_none(),
        "decisions": crate::decisions::props(decisions,now),
        "packageDecisions":crate::decisions::package_props(package_decisions,now),
        "packages":packages,"overview":groups,
        "impact":crate::impact::props(impact),
        "sources": [
            source(&php_packages,"Packagist · OSV / GHSA"),
            source(&npm_packages,"npm · OSV / GHSA · large download (200+ MB)"),
            source(&advisories,"Composer advisories · GitHub"),
            source(&epss,"EPSS · FIRST"),
            source(&kev,"Known exploited vulnerabilities · CISA"),
            source(&brew,"Composer formula · Homebrew"),
            source(&phar,"Stable PHARs · Composer"),
            source(&php,"PHP support · endoflife.date"),
            source(&node,"Node.js release schedule"),
            source(&mac,"macOS releases · SOFA")
        ],
        "versions": {"brew":versions(&brew),"phar":versions(&phar)},
        "priorities": priorities,
        "os": os,
        "epssDate": sources.epss.map(|e|&e.date),
        "kevDate": sources.kev.map(|k|&k.date),
        "composer": composer,
        "runtimes": runtimes,
        "checkedAt": now
    })
}
