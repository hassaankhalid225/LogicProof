//! Serial numbers (FR-064, J5 step 3, J6): parsing a list or range as entered, the
//! re-assignment rule and the per-serial timeline. Pure functions over recorded
//! [`SerialEvent`]s, used by the server and the pack (EP-12) alike.

use std::collections::BTreeMap;

use crate::model::{MAX_TEXT, SerialEvent};

/// Most serials one assignment may name.
pub const MAX_SERIALS_PER_EVENT: usize = 10_000;
/// Longest serial number.
pub const MAX_SERIAL_LEN: usize = 64;

/// `true` for a serial number: 1 to 64 of `A-Z a-z 0-9 . _ / -`.
pub fn serial_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SERIAL_LEN
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-'))
}

/// Splits a serial into its prefix and trailing decimal digits.
fn split_number(s: &str) -> Option<(&str, &str)> {
    let digits = s.bytes().rev().take_while(u8::is_ascii_digit).count();
    (digits > 0).then(|| s.split_at(s.len() - digits))
}

/// Expands what a person entered: serials separated by commas, semicolons, spaces or new lines,
/// and ranges `FIRST..LAST` whose ends share a prefix and a number width (`SN-0098..SN-0102`).
/// Returns the serials sorted and unique.
///
/// # Errors
/// A message naming the first problem.
pub fn parse_serials(spec: &str) -> Result<Vec<String>, String> {
    if spec.chars().count() > MAX_TEXT * 50 {
        return Err("the list is too long".to_owned());
    }
    let mut out = std::collections::BTreeSet::new();
    for item in spec
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
    {
        if let Some((a, b)) = item.split_once("..") {
            let (Some((pa, na)), Some((pb, nb))) = (split_number(a), split_number(b)) else {
                return Err(format!(
                    "range {item:?}: both ends must end in a number, e.g. SN-0098..SN-0102"
                ));
            };
            if pa != pb || na.len() != nb.len() {
                return Err(format!(
                    "range {item:?}: both ends need the same prefix and number width"
                ));
            }
            let (Ok(x), Ok(y)) = (na.parse::<u64>(), nb.parse::<u64>()) else {
                return Err(format!("range {item:?}: number too large"));
            };
            if x > y {
                return Err(format!(
                    "range {item:?}: the first number is larger than the last"
                ));
            }
            if y - x >= MAX_SERIALS_PER_EVENT as u64 {
                return Err(format!(
                    "range {item:?}: more than {MAX_SERIALS_PER_EVENT} serials"
                ));
            }
            let w = na.len();
            for n in x..=y {
                let s = format!("{pa}{n:0w$}");
                if !serial_ok(&s) {
                    return Err(format!("{s:?} is not a valid serial number"));
                }
                out.insert(s);
            }
        } else {
            if !serial_ok(item) {
                return Err(format!(
                    "{item:?} is not a valid serial number (1 to {MAX_SERIAL_LEN} of A-Z a-z 0-9 . _ / -)"
                ));
            }
            out.insert(item.to_owned());
        }
        if out.len() > MAX_SERIALS_PER_EVENT {
            return Err(format!("more than {MAX_SERIALS_PER_EVENT} serials"));
        }
    }
    if out.is_empty() {
        return Err("no serial number given".to_owned());
    }
    Ok(out.into_iter().collect())
}

/// The release each serial is currently assigned to, after `events` in `seq` order.
pub fn current_assignment(events: &[SerialEvent]) -> BTreeMap<String, String> {
    let mut sorted: Vec<&SerialEvent> = events.iter().collect();
    sorted.sort_by_key(|e| e.seq);
    let mut cur = BTreeMap::new();
    for e in sorted {
        for s in &e.serials {
            cur.insert(s.clone(), e.release_id.clone());
        }
    }
    cur
}

/// Serials of `serials` that are currently assigned to a release other than `release_id`:
/// assigning them to `release_id` is a re-assignment and needs a reason (FR-064). Sorted.
pub fn reassigned(
    events: &[SerialEvent],
    serials: &[String],
    release_id: &str,
) -> Vec<(String, String)> {
    let cur = current_assignment(events);
    serials
        .iter()
        .filter_map(|s| {
            cur.get(s)
                .filter(|r| r.as_str() != release_id)
                .map(|r| (s.clone(), r.clone()))
        })
        .collect()
}

/// One entry of a serial's timeline (J6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEntry<'a> {
    /// The assignment event.
    pub event: &'a SerialEvent,
    /// Release assigned.
    pub release_id: &'a str,
    /// `true` for the assignment in force now (the last one).
    pub current: bool,
    /// The release the serial moved from, if it was assigned elsewhere before.
    pub moved_from: Option<&'a str>,
}

/// The timeline of one serial: every assignment that names it, oldest first; the last is
/// current.
pub fn timeline<'a>(events: &'a [SerialEvent], serial: &str) -> Vec<TimelineEntry<'a>> {
    let mut hits: Vec<&SerialEvent> = events
        .iter()
        .filter(|e| {
            e.serials
                .binary_search_by(|s| s.as_str().cmp(serial))
                .is_ok()
        })
        .collect();
    hits.sort_by_key(|e| e.seq);
    let n = hits.len();
    let mut prev: Option<&str> = None;
    let mut out = Vec::new();
    for (i, e) in hits.into_iter().enumerate() {
        out.push(TimelineEntry {
            event: e,
            release_id: &e.release_id,
            current: i + 1 == n,
            moved_from: prev.filter(|p| *p != e.release_id),
        });
        prev = Some(&e.release_id);
    }
    out
}

/// The events relevant to one release's pack (EP-12): every event that assigns serials to
/// it, and every later event that moves one of those serials elsewhere, in `seq` order.
pub fn events_for_release<'a>(events: &'a [SerialEvent], release_id: &str) -> Vec<&'a SerialEvent> {
    let mut mine = std::collections::BTreeSet::new();
    let mut sorted: Vec<&SerialEvent> = events.iter().collect();
    sorted.sort_by_key(|e| e.seq);
    let mut out = Vec::new();
    for e in sorted {
        if e.release_id == release_id {
            mine.extend(e.serials.iter().cloned());
            out.push(e);
        } else if e.serials.iter().any(|s| mine.contains(s)) {
            out.push(e);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Person;

    fn ev(seq: u64, spec: &str, release: &str) -> SerialEvent {
        SerialEvent {
            seq,
            serials: parse_serials(spec).unwrap(),
            spec: spec.to_owned(),
            release_id: release.to_owned(),
            date: "2026-12-16".to_owned(),
            at: "2026-12-16T10:00:00Z".to_owned(),
            by: Person {
                id: "p-1".to_owned(),
                role: "release-manager".to_owned(),
                name: None,
            },
            reason: None,
        }
    }

    #[test]
    fn lists_and_ranges() {
        assert_eq!(
            parse_serials("SN-0098..SN-0101, X7;X7\nA").unwrap(),
            ["A", "SN-0098", "SN-0099", "SN-0100", "SN-0101", "X7"]
        );
        for bad in [
            "",
            "  ",
            "SN-1..SN-01",
            "A1..B2",
            "SN-5..SN-1",
            "a b?",
            "SN..SN",
            "X-000000..X-999999",
        ] {
            assert!(parse_serials(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn reassignment_and_timeline() {
        let events = vec![ev(3, "S1..S3", "R1"), ev(7, "S2", "R2"), ev(9, "S2", "R1")];
        assert_eq!(
            reassigned(&events[..1], &["S2".to_owned(), "S9".to_owned()], "R2"),
            vec![("S2".to_owned(), "R1".to_owned())]
        );
        assert!(reassigned(&events[..1], &["S2".to_owned()], "R1").is_empty());
        let t = timeline(&events, "S2");
        assert_eq!(t.len(), 3);
        assert_eq!(t[0].release_id, "R1");
        assert_eq!(t[1].moved_from, Some("R1"));
        assert!(t[2].current && t[2].moved_from == Some("R2"));
        assert_eq!(current_assignment(&events)["S2"], "R1");
        assert_eq!(events_for_release(&events, "R2").len(), 2);
        assert_eq!(events_for_release(&events, "R1").len(), 3);
        assert!(timeline(&events, "S9").is_empty());
    }
}
