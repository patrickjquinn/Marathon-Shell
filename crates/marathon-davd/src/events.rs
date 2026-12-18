//! Synced `CalDAV` events in `dav-events.db`, kept per account, collection
//! and resource, and served read-only as the Calendar app's event rows.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{params, Connection};
use zbus::Variant as Value;

use crate::accounts::Account;

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Event {
    pub uid: String,
    pub recurrence_id: String,
    pub summary: String,
    pub description: String,
    pub location: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub all_day: bool,
    /// `daily`, `weekly` or `monthly` when the `RRULE` is no more than that;
    /// otherwise only the first occurrence shows.
    pub recurring: String,
}

/// A calendar resource, the unit a server adds, changes and deletes.
#[derive(Debug, PartialEq, Eq)]
pub struct Resource {
    pub href: String,
    pub events: Vec<Event>,
}

/// What one sync of a collection found.
#[derive(Default)]
pub struct Change {
    pub resources: Vec<Resource>,
    /// Resources the server says are gone.
    pub deleted: Vec<String>,
    /// Resources that could not be read: their last copy stays.
    pub kept: Vec<String>,
    /// A sync from no token: the server listed every resource, so any other
    /// stored resource is gone.
    pub full: bool,
}

fn zone(tzid: Option<&str>) -> Option<tz::TimeZone> {
    tzid.and_then(|id| tz::TimeZone::from_posix_tz(id).ok())
        .or_else(|| tz::TimeZone::local().ok())
}

/// `YYYYMMDD` (`VALUE=DATE`, midnight UTC) or `YYYYMMDDTHHMMSS`, UTC with
/// `Z`, else in `tzid` or local time.
fn ical_ms(value: &str, date_only: bool, tzid: Option<&str>) -> Option<i64> {
    let n = |range: std::ops::Range<usize>| value.get(range)?.parse::<u8>().ok();
    let year: i32 = value.get(0..4)?.parse().ok()?;
    let (month, day) = (n(4..6)?, n(6..8)?);
    let (hour, minute, second) = if date_only {
        (0, 0, 0)
    } else {
        if value.get(8..9) != Some("T") {
            return None;
        }
        (n(9..11)?, n(11..13)?, n(13..15)?)
    };
    let unix = tz::UtcDateTime::new(year, month, day, hour, minute, second, 0)
        .ok()?
        .unix_time();
    let offset = if date_only || value.ends_with('Z') {
        0
    } else {
        i64::from(zone(tzid)?.find_local_time_type(unix).ok()?.ut_offset())
    };
    Some((unix - offset) * 1000)
}

/// The `daily`, `weekly` or `monthly` the Calendar app repeats on its own,
/// when the rule says no more than that.
fn simple_rule(rule: &str) -> Option<&'static str> {
    let mut freq = None;
    for part in rule.split(';').filter(|p| !p.is_empty()) {
        let (key, value) = part.split_once('=')?;
        match key.to_ascii_uppercase().as_str() {
            "FREQ" => {
                freq = match value.to_ascii_uppercase().as_str() {
                    "DAILY" => Some("daily"),
                    "WEEKLY" => Some("weekly"),
                    "MONTHLY" => Some("monthly"),
                    _ => return None,
                };
            }
            "INTERVAL" if value == "1" => {}
            "WKST" => {}
            _ => return None,
        }
    }
    freq
}

impl Event {
    /// `None` without a `UID` or a readable `DTSTART`.
    pub fn from_ical(event: &ical::parser::ical::component::IcalEvent) -> Option<Self> {
        let mut e = Self {
            recurring: "none".to_owned(),
            ..Self::default()
        };
        let (mut start, mut end, mut rule) = (None, None, None);
        let mut exceptions = false;
        for p in &event.properties {
            let value = p.value.as_deref().unwrap_or_default().trim();
            let param = |name: &str| {
                p.params
                    .iter()
                    .flatten()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .and_then(|(_, v)| v.first())
                    .map(String::as_str)
            };
            let date_only = param("VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE"));
            match p.name.to_ascii_uppercase().as_str() {
                "UID" => value.clone_into(&mut e.uid),
                "RECURRENCE-ID" => value.clone_into(&mut e.recurrence_id),
                "SUMMARY" => value.clone_into(&mut e.summary),
                "DESCRIPTION" => value.clone_into(&mut e.description),
                "LOCATION" => value.clone_into(&mut e.location),
                "DTSTART" => {
                    start = Some(ical_ms(value, date_only, param("TZID"))?);
                    e.all_day = date_only;
                }
                "DTEND" => end = ical_ms(value, date_only, param("TZID")),
                "RRULE" => rule = Some(value.to_owned()),
                "EXDATE" | "RDATE" => exceptions = true,
                _ => {}
            }
        }
        e.start_ms = start?;
        e.end_ms = end
            .filter(|end| *end >= e.start_ms)
            .unwrap_or(e.start_ms + if e.all_day { 86_400_000 } else { 0 });
        if let Some(repeat) = rule.as_deref().and_then(simple_rule) {
            if !exceptions && e.recurrence_id.is_empty() {
                repeat.clone_into(&mut e.recurring);
            }
        }
        (!e.uid.is_empty()).then_some(e)
    }

    /// The row the Calendar app shows, its date and times in `zone`.
    fn row(&self, account: &Account, collection: &str, zone: &tz::TimeZone) -> Value<'static> {
        let at = |ms: i64| {
            let zone = if self.all_day {
                tz::TimeZone::utc()
            } else {
                zone.clone()
            };
            tz::DateTime::from_timespec(ms.div_euclid(1000), 0, zone.as_ref())
                .map(|t| {
                    (
                        format!("{:04}-{:02}-{:02}", t.year(), t.month(), t.month_day()),
                        format!("{:02}:{:02}", t.hour(), t.minute()),
                    )
                })
                .unwrap_or_default()
        };
        let (date, time) = at(self.start_ms);
        let (end_date, end_time) = at(self.end_ms);
        let id = format!(
            "dav:{}",
            serde_json::json!([account.id, collection, self.uid, self.recurrence_id])
        );
        Value::from(HashMap::from([
            ("id", Value::from(id)),
            ("source", Value::from("caldav")),
            ("accountId", Value::from(account.id.clone())),
            ("accountLabel", Value::from(account.display_name.clone())),
            ("title", Value::from(self.summary.clone())),
            ("description", Value::from(self.description.clone())),
            ("location", Value::from(self.location.clone())),
            ("date", Value::from(date)),
            ("time", Value::from(time)),
            ("endDate", Value::from(end_date)),
            ("endTime", Value::from(end_time)),
            ("allDay", Value::from(self.all_day)),
            ("recurring", Value::from(self.recurring.clone())),
            ("reminder", Value::from(-1i32)),
            ("readOnly", Value::from(true)),
        ]))
    }
}

/// `dav-events.db`.
pub struct Events(Connection);

impl Events {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open(path)?;
        // `events` was keyed by UID alone and had no resource to delete by.
        // Sync tokens live in memory, so the first sync refills the new table.
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             DROP TABLE IF EXISTS events;
             CREATE TABLE IF NOT EXISTS calendar_events (account_id TEXT NOT NULL,
                 collection TEXT NOT NULL, href TEXT NOT NULL, uid TEXT NOT NULL,
                 recurrence_id TEXT NOT NULL, summary TEXT NOT NULL, description TEXT NOT NULL,
                 location TEXT NOT NULL, start_ms INTEGER NOT NULL, end_ms INTEGER NOT NULL,
                 all_day INTEGER NOT NULL, recurring TEXT NOT NULL,
                 PRIMARY KEY (account_id, collection, href, uid, recurrence_id));
             CREATE INDEX IF NOT EXISTS idx_calendar_events_start ON calendar_events(start_ms);",
        )?;
        Ok(Self(db))
    }

    /// Stores one sync of `collection`, in one transaction.
    pub fn apply(
        &mut self,
        account: &str,
        collection: &str,
        change: &Change,
    ) -> rusqlite::Result<()> {
        let tx = self.0.transaction()?;
        let drop_href = |href: &str| {
            tx.execute(
                "DELETE FROM calendar_events WHERE account_id = ?1 AND collection = ?2 AND href = ?3",
                params![account, collection, href],
            )
        };
        if change.full {
            let stored: Vec<String> = tx
                .prepare("SELECT DISTINCT href FROM calendar_events WHERE account_id = ?1 AND collection = ?2")?
                .query_map(params![account, collection], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for href in stored.iter().filter(|h| !change.kept.contains(h)) {
                drop_href(href)?;
            }
        }
        for href in change
            .deleted
            .iter()
            .chain(change.resources.iter().map(|r| &r.href))
        {
            drop_href(href)?;
        }
        for resource in &change.resources {
            for e in &resource.events {
                tx.execute(
                    "INSERT OR REPLACE INTO calendar_events VALUES
                     (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                    params![
                        account,
                        collection,
                        resource.href,
                        e.uid,
                        e.recurrence_id,
                        e.summary,
                        e.description,
                        e.location,
                        e.start_ms,
                        e.end_ms,
                        e.all_day,
                        e.recurring
                    ],
                )?;
            }
        }
        tx.commit()
    }

    /// Drops a removed account's events.
    pub fn forget(&self, account: &str) -> rusqlite::Result<usize> {
        self.0.execute(
            "DELETE FROM calendar_events WHERE account_id = ?1",
            params![account],
        )
    }

    /// The events of `accounts`' enabled calendars, by start.
    pub fn list(&self, accounts: &[Account]) -> rusqlite::Result<Vec<Value<'static>>> {
        let zone = tz::TimeZone::local().unwrap_or_else(|_| tz::TimeZone::utc());
        let mut query = self.0.prepare(
            "SELECT account_id, collection, uid, recurrence_id, summary, description, location,
                 start_ms, end_ms, all_day, recurring
             FROM calendar_events ORDER BY start_ms",
        )?;
        let rows = query.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                Event {
                    uid: row.get(2)?,
                    recurrence_id: row.get(3)?,
                    summary: row.get(4)?,
                    description: row.get(5)?,
                    location: row.get(6)?,
                    start_ms: row.get(7)?,
                    end_ms: row.get(8)?,
                    all_day: row.get(9)?,
                    recurring: row.get(10)?,
                },
            ))
        })?;
        let mut events = Vec::new();
        for row in rows {
            let (id, collection, event) = row?;
            if let Some(account) = accounts
                .iter()
                .find(|a| a.enabled && a.id == id && a.collections_calendar.contains(&collection))
            {
                events.push(event.row(account, &collection, &zone));
            }
        }
        Ok(events)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use std::io::BufReader;

    use super::*;

    fn parse(ics: &str) -> Vec<Option<Event>> {
        let calendar = ical::IcalParser::new(BufReader::new(ics.as_bytes()))
            .next()
            .unwrap()
            .unwrap();
        calendar.events.iter().map(Event::from_ical).collect()
    }

    fn vevent(body: &str) -> String {
        format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{body}END:VEVENT\r\nEND:VCALENDAR\r\n")
    }

    fn event(uid: &str, start_ms: i64) -> Event {
        Event {
            uid: uid.to_owned(),
            start_ms,
            end_ms: start_ms,
            recurring: "none".to_owned(),
            ..Event::default()
        }
    }

    fn account(id: &str, collection: &str) -> Account {
        Account {
            id: id.to_owned(),
            display_name: "Work".to_owned(),
            enabled: true,
            collections_calendar: vec![collection.to_owned()],
            ..Account::default()
        }
    }

    fn field(row: &Value<'_>, key: &str) -> String {
        let Value::Dict(dict) = row else {
            unreachable!("a row is a dict")
        };
        let value: Value<'_> = dict.get(&key).unwrap().unwrap();
        match value {
            Value::Str(s) => s.to_string(),
            Value::Bool(b) => b.to_string(),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn an_event_is_read() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:e1\r\nSUMMARY:Standup\r\nDTSTART:20261020T100000Z\r\nDTEND:20261020T101500Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:e2\r\nDTSTART;VALUE=DATE:20261021\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let events = parse(ics);
        let first = events[0].as_ref().unwrap();
        assert_eq!(
            (first.summary.as_str(), first.start_ms, first.end_ms),
            ("Standup", 1_792_490_400_000, 1_792_491_300_000)
        );
        let second = events[1].as_ref().unwrap();
        assert_eq!(
            (second.start_ms, second.end_ms, second.all_day),
            (1_792_540_800_000, 1_792_627_200_000, true)
        );
    }

    #[test]
    fn a_tzid_start_is_in_its_zone() {
        let e = parse(&vevent(
            "UID:t\r\nDTSTART;TZID=America/New_York:20261020T090000\r\n",
        ));
        assert_eq!(e[0].as_ref().unwrap().start_ms, 1_792_501_200_000);
    }

    #[test]
    fn an_event_without_uid_or_start_is_not_read() {
        assert_eq!(parse(&vevent("DTSTART:20261020T100000Z\r\n"))[0], None);
        assert_eq!(parse(&vevent("UID:x\r\nDTSTART:garbage\r\n"))[0], None);
        assert_eq!(parse(&vevent("UID:x\r\n"))[0], None);
    }

    #[test]
    fn only_a_plain_rule_repeats() {
        let repeat = |rule: &str| {
            parse(&vevent(&format!(
                "UID:r\r\nDTSTART:20261020T100000Z\r\n{rule}"
            )))[0]
                .as_ref()
                .unwrap()
                .recurring
                .clone()
        };
        assert_eq!(repeat("RRULE:FREQ=WEEKLY\r\n"), "weekly");
        assert_eq!(repeat("RRULE:FREQ=DAILY;INTERVAL=1\r\n"), "daily");
        assert_eq!(repeat("RRULE:FREQ=WEEKLY;COUNT=3\r\n"), "none");
        assert_eq!(repeat("RRULE:FREQ=WEEKLY;BYDAY=MO,WE\r\n"), "none");
        assert_eq!(repeat("RRULE:FREQ=YEARLY\r\n"), "none");
        assert_eq!(
            repeat("RRULE:FREQ=WEEKLY\r\nEXDATE:20261027T100000Z\r\n"),
            "none"
        );
    }

    #[test]
    fn a_sync_replaces_deletes_and_keeps_by_resource() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Events::open(&dir.path().join("dav-events.db")).unwrap();
        let accounts = [account("a", "cal")];
        let resource = |href: &str, uid: &str| Resource {
            href: href.to_owned(),
            events: vec![event(uid, 1_792_490_400_000)],
        };
        let titles = |store: &Events| {
            store
                .list(&accounts)
                .unwrap()
                .iter()
                .map(|r| field(r, "id"))
                .collect::<Vec<_>>()
        };
        let first = Change {
            resources: vec![
                resource("/1.ics", "one"),
                resource("/2.ics", "two"),
                resource("/3.ics", "three"),
            ],
            full: true,
            ..Change::default()
        };
        store.apply("a", "cal", &first).unwrap();
        assert_eq!(titles(&store).len(), 3);

        // The server deleted /1.ics.
        let gone = Change {
            deleted: vec!["/1.ics".to_owned()],
            ..Change::default()
        };
        store.apply("a", "cal", &gone).unwrap();
        assert!(!titles(&store).iter().any(|id| id.contains("\"one\"")));

        // An empty calendar, synced from scratch, empties the store.
        store
            .apply(
                "a",
                "cal",
                &Change {
                    full: true,
                    ..Change::default()
                },
            )
            .unwrap();
        assert_eq!(titles(&store), Vec::<String>::new());

        // A full resync lists /3.ics and cannot read /2.ics: /2.ics keeps its
        // last copy, and /1.ics, unlisted, goes.
        store.apply("a", "cal", &first).unwrap();
        let partial = Change {
            resources: vec![resource("/3.ics", "three")],
            kept: vec!["/2.ics".to_owned()],
            full: true,
            ..Change::default()
        };
        store.apply("a", "cal", &partial).unwrap();
        let ids = titles(&store);
        assert_eq!(ids.len(), 2);
        assert!(ids.iter().any(|id| id.contains("\"two\"")));
        assert!(ids.iter().any(|id| id.contains("\"three\"")));

        store.forget("a").unwrap();
        assert_eq!(titles(&store), Vec::<String>::new());
    }

    #[test]
    fn only_enabled_accounts_current_calendars_list() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = Events::open(&dir.path().join("dav-events.db")).unwrap();
        let change = Change {
            resources: vec![Resource {
                href: "/1.ics".to_owned(),
                events: vec![Event {
                    summary: "Standup".to_owned(),
                    ..event("one", 1_792_490_400_000)
                }],
            }],
            full: true,
            ..Change::default()
        };
        store.apply("a", "cal", &change).unwrap();
        let rows = store.list(&[account("a", "cal")]).unwrap();
        assert_eq!(field(&rows[0], "title"), "Standup");
        assert_eq!(field(&rows[0], "source"), "caldav");
        assert_eq!(field(&rows[0], "readOnly"), "true");
        assert_eq!(field(&rows[0], "accountLabel"), "Work");
        assert_eq!(store.list(&[account("a", "other")]).unwrap().len(), 0);
        let disabled = Account {
            enabled: false,
            ..account("a", "cal")
        };
        assert_eq!(store.list(&[disabled]).unwrap().len(), 0);
    }
}
