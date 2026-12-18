//! `CardDAV` and `CalDAV`: discovery (RFC 6764, then the principal's homes and
//! their collections) and sync-collection pulls (RFC 6578) into the address
//! book and the event store.

use std::io::BufReader;

use crate::accounts::Account;
use crate::contacts::Contact;
use crate::events::{Change, Event, Resource};
use crate::webdav::{self, multistatus};

/// Finds the account's principal, its homes and their collections.
pub fn discover(agent: &ureq::Agent, account: &mut Account, secret: &str) -> Result<(), String> {
    let auth = webdav::authorization(&account.auth_kind, &account.username, secret);
    let propfind = |url: &str, depth: &str, xml: &str| {
        webdav::request(agent, &auth, "PROPFIND", url, Some(depth), Some(xml))
            .map(|body| multistatus(&body))
    };
    let mut well_known = account.base_url.clone();
    if !well_known.contains("/.well-known") {
        if !well_known.ends_with('/') {
            well_known.push('/');
        }
        well_known.push_str(".well-known/carddav");
    }
    let principal = [well_known.as_str(), account.base_url.as_str()]
        .into_iter()
        .find_map(|url| {
            propfind(url, "0", webdav::PRINCIPAL)
                .ok()
                .map(|m| m.principal)
                .filter(|p| !p.is_empty())
        })
        .ok_or("principal not found")?;
    let principal = webdav::resolve(&account.base_url, &principal);
    let homes = propfind(&principal, "0", webdav::HOMES)?;
    let home = |href: &str| {
        if href.is_empty() {
            String::new()
        } else {
            webdav::resolve(&principal, href)
        }
    };
    account.home_url_contacts = home(&homes.addressbook_home);
    account.home_url_calendar = home(&homes.calendar_home);
    let collections = |home: &str, kind: &str| -> Result<Vec<String>, String> {
        if home.is_empty() {
            return Ok(Vec::new());
        }
        let listed = propfind(home, "1", webdav::COLLECTIONS)?;
        Ok(listed
            .responses
            .iter()
            .filter(|r| r.resource_type.iter().any(|t| t == kind))
            .map(|r| webdav::resolve(home, &r.href))
            .collect())
    };
    account.collections_contacts = collections(&account.home_url_contacts, "addressbook")?;
    account.collections_calendar = collections(&account.home_url_calendar, "calendar")?;
    Ok(())
}

#[derive(Default)]
pub struct Pulled {
    pub contacts: Vec<Contact>,
    pub events: Change,
    pub token: String,
}

impl Pulled {
    /// The token to sync from next time: none while a resource could not be
    /// read, so the next sync asks for it again.
    pub fn next_token(&self) -> Option<&str> {
        self.events.kept.is_empty().then_some(self.token.as_str())
    }
}

/// What changed in a collection since `token`: each new or changed
/// resource, fetched, and each one deleted.
pub fn pull(
    agent: &ureq::Agent,
    account: &Account,
    secret: &str,
    collection: &str,
    token: &str,
) -> Result<Pulled, String> {
    let auth = webdav::authorization(&account.auth_kind, &account.username, secret);
    let report = webdav::request(
        agent,
        &auth,
        "REPORT",
        collection,
        Some("1"),
        Some(&webdav::sync_collection(token)),
    )?;
    let calendar = account.collections_calendar.iter().any(|c| c == collection);
    changes(collection, &report, calendar, token.is_empty(), |url| {
        webdav::request(agent, &auth, "GET", url, None, None)
    })
}

fn changes(
    collection: &str,
    report: &str,
    calendar: bool,
    full: bool,
    mut fetch: impl FnMut(&str) -> Result<String, String>,
) -> Result<Pulled, String> {
    let changes = multistatus(report);
    let mut pulled = Pulled {
        token: changes.sync_token,
        events: Change {
            full,
            ..Change::default()
        },
        ..Pulled::default()
    };
    for change in changes.responses.iter().filter(|r| !r.href.is_empty()) {
        let url = webdav::resolve(collection, &change.href);
        if url.trim_end_matches('/') == collection.trim_end_matches('/') {
            continue;
        }
        if change.gone {
            if calendar {
                pulled.events.deleted.push(url);
            }
            continue;
        }
        let body = fetch(&url)?;
        let reader = || BufReader::new(body.as_bytes());
        if !calendar {
            pulled.contacts.extend(
                ical::VcardParser::new(reader())
                    .flatten()
                    .map(|card| Contact::from_vcard(&card))
                    .filter(|c| !c.name.is_empty()),
            );
            continue;
        }
        let read: Option<Vec<Event>> = ical::IcalParser::new(reader())
            .map(|calendar| {
                calendar
                    .ok()?
                    .events
                    .iter()
                    .filter(|e| {
                        !e.properties.iter().any(|p| {
                            p.name.eq_ignore_ascii_case("STATUS")
                                && p.value
                                    .as_deref()
                                    .is_some_and(|v| v.eq_ignore_ascii_case("CANCELLED"))
                        })
                    })
                    .map(Event::from_ical)
                    .collect::<Option<Vec<_>>>()
            })
            .collect::<Option<Vec<_>>>()
            .map(|calendars| calendars.into_iter().flatten().collect());
        match read {
            Some(events) => pulled.events.resources.push(Resource { href: url, events }),
            None => pulled.events.kept.push(url),
        }
    }
    Ok(pulled)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    const REPORT: &str = r#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:">
  <d:response><d:href>/cal/good.ics</d:href><d:propstat><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
  <d:response><d:href>/cal/bad.ics</d:href><d:propstat><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>
  <d:response><d:href>/cal/gone.ics</d:href><d:status>HTTP/1.1 404 Not Found</d:status></d:response>
  <d:sync-token>tok-2</d:sync-token>
</d:multistatus>"#;

    fn body(url: &str) -> String {
        if url.ends_with("good.ics") {
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:g\r\nDTSTART:20261020T100000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:c\r\nSTATUS:CANCELLED\r\nDTSTART:20261020T100000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n".to_owned()
        } else {
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:b\r\nDTSTART:soon\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n".to_owned()
        }
    }

    #[test]
    fn a_calendar_pull_keeps_deletions_and_holds_the_token_on_a_bad_resource() {
        let base = "https://dav.example/cal/";
        let pulled = changes(base, REPORT, true, false, |u| Ok(body(u))).unwrap();
        let hrefs = |r: &[Resource]| r.iter().map(|r| r.href.clone()).collect::<Vec<_>>();
        assert_eq!(
            hrefs(&pulled.events.resources),
            ["https://dav.example/cal/good.ics"]
        );
        assert_eq!(pulled.events.resources[0].events.len(), 1);
        assert_eq!(pulled.events.deleted, ["https://dav.example/cal/gone.ics"]);
        assert_eq!(pulled.events.kept, ["https://dav.example/cal/bad.ics"]);
        assert_eq!(pulled.next_token(), None);

        let clean = changes(
            base,
            &REPORT.replace("/cal/bad.ics", "/cal/good.ics"),
            true,
            false,
            |u| Ok(body(u)),
        )
        .unwrap();
        assert_eq!(clean.next_token(), Some("tok-2"));
    }

    #[test]
    fn a_failed_fetch_fails_the_pull() {
        assert!(
            changes("https://dav.example/cal/", REPORT, true, true, |_| Err(
                "503".into()
            ))
            .is_err()
        );
    }
}
