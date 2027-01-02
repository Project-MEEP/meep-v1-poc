//! Spec 001 T014, LOG-01, NAMES-02. The store attaches the primary alias
//! from the record being changed. Only a former record needs a second alias.
use crate::{
    alias::Alias,
    detail::{DetailKey, DetailValue, NameStatus, NameUse, PartRole, PronounSetting},
    errors::Error,
    ports::{ChangeLog, Event, EventKind},
};
use time::Date;

pub use crate::detail::PriorFingerprint;
pub enum NameEvent {
    NameAdded {
        date: Date,
        usage: NameUse,
        status: NameStatus,
    },
    /// `usage` is what the name was used as: a change of the Legal name raises a notice (NAMES-07, spec 010 FR-020).
    NameEdited {
        date: Date,
        usage: NameUse,
        changed_parts: Vec<(PartRole, u16)>,
        fingerprint: PriorFingerprint,
    },
    /// `usage` is what the name was used as until now (NAMES-07, spec 010 FR-020).
    NameRetired {
        date: Date,
        usage: NameUse,
        end_date: Option<Date>,
    },
    NameReactivated {
        date: Date,
    },
    NamePromoted {
        date: Date,
        former: Alias,
    },
    PreferredReplaced {
        date: Date,
        former: Alias,
    },
    NameDeleted {
        date: Date,
    },
    PronounSettingChanged {
        date: Date,
        setting: PronounSetting,
    },
}

const ADDED: &str = "name_added";
const EDITED: &str = "name_edited";
const RETIRED: &str = "name_retired";
const REACTIVATED: &str = "name_reactivated";
const PROMOTED: &str = "name_promoted";
const REPLACED: &str = "preferred_replaced";
const DELETED: &str = "name_deleted";
const PRONOUN: &str = "pronoun_setting_changed";

pub fn register_kinds(log: &impl ChangeLog) -> Result<(), Error> {
    use DetailKey::*;
    let kinds: &[(&str, &[DetailKey])] = &[
        (ADDED, &[Date, NameUse, NameStatus]),
        (EDITED, &[Date, NameUse, ChangedParts, PriorFingerprint]),
        (RETIRED, &[Date, NameUse, EndDate]),
        (REACTIVATED, &[Date]),
        (PROMOTED, &[Date, FormerAlias]),
        (REPLACED, &[Date, FormerAlias]),
        (DELETED, &[Date]),
        (PRONOUN, &[Date, PronounSetting]),
    ];
    for (kind, keys) in kinds {
        log.register_kind(EventKind::new(*kind), keys)?;
    }
    Ok(())
}

impl From<NameEvent> for Event {
    fn from(event: NameEvent) -> Self {
        use DetailValue::*;
        use NameEvent::*;
        let (kind, details) = match event {
            NameAdded {
                date,
                usage,
                status,
            } => (ADDED, vec![Date(date), NameUse(usage), NameStatus(status)]),
            NameEdited {
                date,
                usage,
                changed_parts,
                fingerprint,
            } => (
                EDITED,
                vec![
                    Date(date),
                    NameUse(usage),
                    ChangedParts(changed_parts),
                    PriorFingerprint(fingerprint),
                ],
            ),
            NameRetired {
                date,
                usage,
                end_date,
            } => {
                let mut details = vec![Date(date), NameUse(usage)];
                details.extend(end_date.map(EndDate));
                (RETIRED, details)
            }
            NameReactivated { date } => (REACTIVATED, vec![Date(date)]),
            NamePromoted { date, former } => (PROMOTED, vec![Date(date), FormerAlias(former)]),
            PreferredReplaced { date, former } => (REPLACED, vec![Date(date), FormerAlias(former)]),
            NameDeleted { date } => (DELETED, vec![Date(date)]),
            PronounSettingChanged { date, setting } => {
                (PRONOUN, vec![Date(date), PronounSetting(setting)])
            }
        };
        Event {
            kind: EventKind::new(kind),
            details,
        }
    }
}
