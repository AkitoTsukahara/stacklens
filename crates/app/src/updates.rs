use crate::{Inventory, history::DeviceHistory, report::Snapshot};
use stacklens_domain::updates::compare;
pub use stacklens_domain::updates::{Release, Series, Status, Update};

/// A previous successful OS scan is for display only.
pub fn check<'a>(
    history: Option<&DeviceHistory>,
    source: &'a Snapshot<Vec<Series>>,
) -> Option<Update<'a>> {
    let Inventory::Observed(os) = &history?.os.latest.result else {
        return None;
    };
    Some(match &source.data {
        Some(data) => compare(os, data),
        None if source.error.is_some() => Update::unknown(Status::Failed),
        None => Update::unknown(Status::NoData),
    })
}
