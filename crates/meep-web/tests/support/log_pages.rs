//! A Meep that serves the page of the technical log and its files over a real store and log. Synthetic values only.
#![allow(clippy::panic)]

use super::{Ask, Meep, Reply, launch_pages, with_target};
use meep_core::clock::{FixedClock, parse_rfc3339};
use meep_core::errors::Error;
use meep_core::ids::StoreId;
use meep_core::log::{self, DiagnosticCode, LogQuery};
use meep_storage::keychain::{KeyStore, KeychainKey};
use meep_storage::records::Records;
use meep_storage::startup::{self, Recovery, Started};
use meep_web::ui;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

pub const FAILED: &str = "E-BACKUP-FAILED";
pub const STALE: &str = "E-RECORD-STALE";

/// Keys of a store that is made once and never opened again.
struct NoKeys;

impl KeyStore for NoKeys {
    fn get(&self, _: &StoreId) -> Result<Option<KeychainKey>, Error> {
        Ok(None)
    }
    fn set(&self, _: &StoreId, _: &KeychainKey) -> Result<(), Error> {
        Ok(())
    }
    fn delete(&self, _: &StoreId) -> Result<(), Error> {
        Ok(())
    }
}

/// A new store whose clock stands at 14:05 UTC in a zone six hours behind it.
fn records(folder: &Path) -> (Arc<Records>, Arc<FixedClock>) {
    let now = parse_rfc3339("2027-01-01T14:05:00Z").unwrap();
    let clock = Arc::new(FixedClock::with_zone(now, |_| {
        parse_rfc3339("2027-01-01T00:00:00-06:00").unwrap().offset()
    }));
    let started = startup::start(
        &folder.join("store"),
        &NoKeys,
        Recovery::NotGiven,
        clock.as_ref(),
    );
    let Ok(Started::Created { mut setup }) = started else {
        panic!("a new store");
    };
    let printed = setup.show_once().unwrap().printed();
    let open = setup.confirm_first_run(&printed).unwrap();
    let records = open.into_records(clock.clone()).unwrap();
    (Arc::new(records), clock)
}

/// A Meep that serves the pages of the log, with what a test needs to write to it.
pub struct Served {
    /// The store is in its folder `store`.
    pub folder: tempfile::TempDir,
    pub records: Arc<Records>,
    pub meep: Meep,
}

impl Served {
    pub async fn new() -> Served {
        let folder = tempfile::tempdir().unwrap();
        let (records, clock) = records(folder.path());
        Served::over(folder, records, clock).await
    }

    pub async fn over(
        folder: tempfile::TempDir,
        records: Arc<Records>,
        clock: Arc<FixedClock>,
    ) -> Served {
        let pages = ui::log::pages(Arc::clone(&records), clock);
        let meep = launch_pages(&mut HashSet::new(), pages).await;
        Served {
            folder,
            records,
            meep,
        }
    }

    pub fn add(&self, code: &str, times: usize) {
        let code = DiagnosticCode::find(code).expect("a registered code");
        for _ in 0..times {
            log::write_code(|entry| self.records.diagnostics().append(entry), code);
        }
    }

    pub fn total(&self) -> u64 {
        let all = self.records.diagnostics().page(&LogQuery::default());
        all.expect("the log reads").total
    }

    pub fn ask(&self, page: &str) -> Ask {
        with_target(self.meep.ask("GET"), self.meep.target(page))
    }

    pub async fn get(&self, page: &str) -> Reply {
        self.meep.send(&self.ask(page)).await
    }

    pub async fn page(&self, page: &str) -> String {
        let reply = self.get(page).await;
        assert_eq!(reply.status, 200, "{page}");
        reply.body_text()
    }
}
