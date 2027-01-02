//! Spec 001 T013, T014, LOG-01, R8. No name or pronoun text in any event.
#![allow(clippy::unwrap_used)]
#[path = "support/names.rs"]
mod names;

use meep_core::{
    alias::Alias,
    detail::{DetailKey, DetailValue, NameStatus, NameUse, PartRole, PronounSetting},
    errors::Error,
    events::{NameEvent::*, register_kinds},
    ports::{ChangeLog, Event, Provenance, RecordStore},
};
use names::{ADDRESS, names, store};
use time::macros::date;

#[test]
fn t009_only_the_five_synthetic_fixtures() {
    assert_eq!(
        names().map(|n| n["text"].as_str().unwrap().to_owned()),
        [
            "Jordan Lee Rivera Okafor",
            "Jordan Rivera",
            "Jordan L. Rivera",
            "Jordan Lee Pak",
            "María José García López"
        ]
    );
}

#[test]
fn t021_account_is_a_random_v4_shared_across_names() {
    let s = store();
    for n in names() {
        let e = s
            .save(
                ADDRESS,
                n.to_string().into_bytes(),
                Provenance::Entered,
                vec![],
            )
            .unwrap();
        assert_eq!(e.account_id, s.account_id());
        assert_eq!(e.account_id.as_uuid().get_version_num(), 4);
    }
    assert_ne!(s.account_id(), store().account_id());
}

#[test]
fn t013_all_kinds_round_trip_through_the_registered_fake_without_text() {
    use DetailKey::*;
    let s = store();
    register_kinds(&s).unwrap();
    let prior = names()[0]["text"].as_str().unwrap().to_owned();
    let first = s
        .save(
            ADDRESS,
            prior.as_bytes().to_vec(),
            Provenance::Entered,
            vec![],
        )
        .unwrap();
    let old = Alias::from_stored(s.read_log(1..2)[0].record_alias.as_deref().unwrap()).unwrap();
    let fingerprint =
        meep_core::events::PriorFingerprint::for_edit(&s, first.id, prior.as_bytes()).unwrap();
    let date = date!(2026 - 11 - 22);
    let cases: [(_, _, &[DetailKey]); 9] = [
        (
            NameAdded {
                date,
                usage: meep_core::detail::NameUse::Legal,
                status: meep_core::detail::NameStatus::Active,
            },
            "name_added",
            &[Date, NameUse, NameStatus],
        ),
        (
            NameEdited {
                date,
                usage: meep_core::detail::NameUse::Legal,
                changed_parts: vec![(PartRole::Family, 2)],
                fingerprint,
            },
            "name_edited",
            &[Date, NameUse, ChangedParts, PriorFingerprint],
        ),
        (
            NameRetired {
                date,
                usage: meep_core::detail::NameUse::Legal,
                end_date: Some(date),
            },
            "name_retired",
            &[Date, NameUse, EndDate],
        ),
        (
            NameRetired {
                date,
                usage: meep_core::detail::NameUse::Legal,
                end_date: None,
            },
            "name_retired",
            &[Date, NameUse],
        ),
        (NameReactivated { date }, "name_reactivated", &[Date]),
        (
            NamePromoted {
                date,
                former: old.clone(),
            },
            "name_promoted",
            &[Date, FormerAlias],
        ),
        (
            PreferredReplaced { date, former: old },
            "preferred_replaced",
            &[Date, FormerAlias],
        ),
        (NameDeleted { date }, "name_deleted", &[Date]),
        (
            PronounSettingChanged {
                date,
                setting: meep_core::detail::PronounSetting::Choice,
            },
            "pronoun_setting_changed",
            &[Date, PronounSetting],
        ),
    ];
    for (event, kind, keys) in cases {
        let payload = Event::from(event);
        assert_eq!(payload.kind.as_str(), kind);
        assert_eq!(
            payload
                .details
                .iter()
                .map(DetailValue::key)
                .collect::<Vec<_>>(),
            keys
        );
        let saved = s
            .save(
                ADDRESS,
                prior.as_bytes().to_vec(),
                Provenance::Entered,
                vec![payload.clone()],
            )
            .unwrap();
        let entries = s.read_log(0..u64::MAX);
        let entry = entries.last().unwrap();
        assert_eq!(entry.details, payload.details);
        assert_eq!(entry.record_alias, entries[entries.len() - 2].record_alias);
        let mut forbidden = vec!["Jordan R.", "she/her", "he/him", "they/them"];
        let fixtures = names();
        for n in &fixtures {
            forbidden.extend(n["text"].as_str().unwrap().split_whitespace());
        }
        for d in &entry.details {
            let stored = d.to_stored();
            assert_eq!(DetailValue::from_stored(d.key(), &stored).unwrap(), *d);
            assert!(!stored.contains(&saved.id.to_string()));
            for word in &forbidden {
                assert!(!stored.contains(word));
                assert!(!d.key().accepts(word));
            }
        }
        let mut bad = payload;
        bad.details.push(DetailValue::RecordCount(1));
        assert_eq!(
            s.save(ADDRESS, vec![], Provenance::Entered, vec![bad]),
            Err(Error::DetailRefused { key: RecordCount })
        );
        assert_eq!(entries, s.read_log(0..u64::MAX));
    }
}

#[test]
fn t014_closed_codes_have_canonical_storage() {
    for v in NameUse::ALL
        .iter()
        .copied()
        .map(DetailValue::NameUse)
        .chain(NameStatus::ALL.iter().copied().map(DetailValue::NameStatus))
        .chain(
            PronounSetting::ALL
                .iter()
                .copied()
                .map(DetailValue::PronounSetting),
        )
    {
        assert_eq!(DetailValue::from_stored(v.key(), &v.to_stored()), Ok(v));
    }
}

#[test]
fn log01_detail_keys_refuse_text_and_untyped_identifiers() {
    for key in [
        DetailKey::FormerAlias,
        DetailKey::PriorFingerprint,
        DetailKey::NameUse,
        DetailKey::NameStatus,
        DetailKey::PronounSetting,
        DetailKey::EndDate,
    ] {
        for word in [
            "Jordan R.",
            "Jordan Rivera",
            "she/her",
            "he/him",
            "they/them",
            "use my name",
            "Rivera",
            "L.",
            "María",
        ] {
            assert!(!key.accepts(word));
        }
        assert!(!key.accepts(&meep_core::ids::RecordId::new().to_string()));
    }
}

#[test]
fn log01_debug_of_edit_fingerprint_and_refusal_omits_fixture_words() {
    let s = store();
    register_kinds(&s).unwrap();
    let fixtures = names();
    let prior = fixtures[0]["text"].as_str().unwrap().as_bytes();
    let record = s
        .save(ADDRESS, prior.to_vec(), Provenance::Entered, vec![])
        .unwrap();
    let fingerprint = meep_core::events::PriorFingerprint::for_edit(&s, record.id, prior).unwrap();
    let fingerprint_debug = format!("{fingerprint:?}");
    assert_eq!(fingerprint_debug, "PriorFingerprint");
    let mut event = Event::from(NameEdited {
        date: date!(2026 - 11 - 22),
        usage: NameUse::Legal,
        changed_parts: vec![(PartRole::Family, 2)],
        fingerprint,
    });
    let event_debug = format!("{event:?}");
    event.details.push(DetailValue::RecordCount(1));
    let refused = s
        .save(ADDRESS, prior.to_vec(), Provenance::Entered, vec![event])
        .unwrap_err();
    assert_eq!(
        refused,
        Error::DetailRefused {
            key: DetailKey::RecordCount
        }
    );
    for debug in [event_debug, fingerprint_debug, format!("{refused:?}")] {
        for n in &fixtures {
            for word in n["text"].as_str().unwrap().split_whitespace() {
                assert!(!debug.contains(word));
            }
        }
    }
}
