//! Per-finding dispositions and comments (ADR-0034; PRD FR-040, FR-052, FR-054, FR-056;
//! `ANALYSIS_SPEC.md` AN-10). Pure functions like the rest of the crate: the server derives the
//! findings from the stored result ([`lp_evidence::findings_of_result`]), asks these functions
//! what is allowed, and records what happened in the audit log.
//!
//! Rules (design notes `DESIGN_NOTES.md` WF-01..WF-08):
//!
//! - **Kinds** ([`DispositionKind`]): `confirmed` ("Change confirmed"), `not-relevant`
//!   ("Not relevant"), `product-defect` ("Product defect"). An R1 finding (the vendor lists a
//!   change LogicProof does not see) cannot be `confirmed`: if the vendor's change is real,
//!   LogicProof missed it, which is a product defect (FR-040); otherwise it is not relevant.
//! - **Justification**: `not-relevant` needs at least one sentence ([`is_sentence`], FR-052);
//!   `product-defect` and every disposition of a reconciliation finding need a non-empty
//!   justification (FR-040 "dispositioned with a reason"); `confirmed` on a verdict may have
//!   none.
//! - **Rule findings** (FR-041, ADR-0038): every kind is offered; `confirmed` means *accepted
//!   deviation* (the flag is right and the pattern is intended) and, like `not-relevant`,
//!   needs at least one sentence; `product-defect` (the rule flagged wrongly) needs a
//!   justification.
//! - **Who**: the analysis's author (holding the Author role) or a holder of a reviewer role;
//!   never a global admin; never on a rejected analysis (final).
//! - **Effect**: a disposition recorded or changed on an approved analysis invalidates the
//!   approval and returns it to in review ([`after_disposition_change`], FR-054).
//! - **Comments**: plain text, 1 to [`MAX_COMMENT_CHARS`] characters, no control characters
//!   except line breaks; `@username` mentions ([`mentions`]).

use lp_api_types::{DispositionKind, Role, Status};
use lp_evidence::{Finding, FindingSource};

use crate::{Actor, Policy, Subject, Violation};

/// Maximum characters of a justification (as a reason).
pub const MAX_JUSTIFICATION_CHARS: usize = crate::MAX_REASON_CHARS;
/// Maximum characters of a comment.
pub const MAX_COMMENT_CHARS: usize = 2000;
/// Minimum number of words of "at least one sentence" (FR-052).
pub const MIN_SENTENCE_WORDS: usize = 3;
/// Maximum characters of a user name in a mention (as lp-server accepts user names).
const MAX_MENTION_CHARS: usize = 64;

/// The dispositions a finding accepts.
pub fn allowed_kinds(f: &Finding) -> &'static [DispositionKind] {
    if f.source == FindingSource::Reconciliation && f.kind == "R1" {
        &[DispositionKind::NotRelevant, DispositionKind::ProductDefect]
    } else {
        &DispositionKind::ALL
    }
}

/// `true` when `kind` on `f` needs a justification: every kind but `confirmed`, and every
/// kind on reconciliation (FR-040) and rule findings (FR-041: accepted deviations).
pub fn justification_required(f: &Finding, kind: DispositionKind) -> bool {
    kind != DispositionKind::Confirmed
        || matches!(
            f.source,
            FindingSource::Reconciliation | FindingSource::Rule
        )
}

/// `true` when `kind` on `f` needs at least one sentence ([`is_sentence`]): `not-relevant`
/// (FR-052) and an accepted deviation of a rule finding (`confirmed` on a rule, FR-041).
pub fn sentence_required(f: &Finding, kind: DispositionKind) -> bool {
    kind == DispositionKind::NotRelevant
        || (f.source == FindingSource::Rule && kind == DispositionKind::Confirmed)
}

/// The dispositions of `f` that need a justification.
pub fn kinds_needing_justification(f: &Finding) -> Vec<DispositionKind> {
    allowed_kinds(f)
        .iter()
        .copied()
        .filter(|k| justification_required(f, *k))
        .collect()
}

/// "At least one sentence" (FR-052): after trimming, at least the policy's minimum number of
/// characters for a reason and at least [`MIN_SENTENCE_WORDS`] words that contain a letter or
/// digit. A deliberately simple, language-neutral test: it refuses "ok", "n/a" and "-", not
/// poor reasons.
pub fn is_sentence(policy: &Policy, text: &str) -> bool {
    let t = text.trim();
    let words = t
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count();
    t.chars().count() >= usize::try_from(policy.min_reason_chars).unwrap_or(usize::MAX)
        && words >= MIN_SENTENCE_WORDS
}

/// Every rule a disposition of `f` as `kind` with `justification` breaks (input rules only;
/// who may record it is [`disposition_availability`]). Empty = acceptable.
pub fn check_disposition(
    policy: &Policy,
    f: &Finding,
    kind: DispositionKind,
    justification: Option<&str>,
) -> Vec<Violation> {
    let mut v = Vec::new();
    if !allowed_kinds(f).contains(&kind) {
        v.push(Violation::DispositionKind);
    }
    let text = justification.map(str::trim).unwrap_or_default();
    if text.is_empty() {
        if justification_required(f, kind) {
            v.push(Violation::JustificationMissing);
        }
    } else {
        if sentence_required(f, kind) && !is_sentence(policy, text) {
            v.push(Violation::JustificationSentence);
        }
        if text.chars().count() > MAX_JUSTIFICATION_CHARS
            || text.chars().any(|c| c.is_control() && c != '\n')
        {
            v.push(Violation::JustificationInvalid);
        }
    }
    v.sort();
    v.dedup();
    v
}

/// The role a person records a disposition in: Author for the analysis's author, else the
/// first reviewer role of the policy they hold.
pub fn disposition_role(policy: &Policy, actor: Actor<'_>, subject: Subject<'_>) -> Option<Role> {
    if actor.actor_id == subject.author_id {
        actor.roles.contains(&Role::Author).then_some(Role::Author)
    } else {
        policy
            .reviewer_roles
            .iter()
            .find(|r| actor.roles.contains(r))
            .copied()
    }
}

/// Every rule that blocks `actor` from recording or changing a disposition on `subject`.
/// Empty = allowed.
pub fn disposition_availability(
    policy: &Policy,
    actor: Actor<'_>,
    subject: Subject<'_>,
) -> Vec<Violation> {
    let mut v = Vec::new();
    if subject.status == Status::Rejected {
        v.push(Violation::Status);
    }
    if actor.admin {
        v.push(Violation::Admin);
    }
    if disposition_role(policy, actor, subject).is_none() {
        v.push(Violation::Role);
    }
    v.sort();
    v
}

/// The role a person comments in: Author, or a reviewer role, or the approver role (the
/// first held, in that order). Viewers, auditors and release managers read only.
pub fn comment_role(policy: &Policy, roles: &[Role]) -> Option<Role> {
    std::iter::once(Role::Author)
        .chain(policy.reviewer_roles.iter().copied())
        .chain(std::iter::once(policy.approver_role))
        .find(|r| roles.contains(r))
}

/// Every rule that blocks `actor` from commenting. Empty = allowed. Comments are history and
/// stay possible in every status.
pub fn comment_availability(policy: &Policy, actor: Actor<'_>) -> Vec<Violation> {
    let mut v = Vec::new();
    if actor.admin {
        v.push(Violation::Admin);
    }
    if comment_role(policy, actor.roles).is_none() {
        v.push(Violation::Role);
    }
    v.sort();
    v
}

/// Every rule a comment text breaks. Empty = acceptable.
pub fn check_comment(text: &str) -> Vec<Violation> {
    let t = text.trim();
    if t.is_empty() {
        return vec![Violation::CommentEmpty];
    }
    if t.chars().count() > MAX_COMMENT_CHARS || t.chars().any(|c| c.is_control() && c != '\n') {
        return vec![Violation::CommentInvalid];
    }
    Vec::new()
}

/// The user names a comment mentions: `@` at the start or after a character that is not a
/// letter, digit, `.`, `_` or `-`, followed by 1 to 64 of those characters (the user-name
/// alphabet). A trailing `.` (end of a sentence) is dropped. Lower-cased, sorted, unique; the
/// server keeps only project members.
pub fn mentions(text: &str) -> Vec<String> {
    let name_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let at_start = i == 0 || (!name_char(chars[i - 1]) && chars[i - 1] != '@');
        if chars[i] == '@' && at_start {
            let mut j = i + 1;
            while j < chars.len() && name_char(chars[j]) {
                j += 1;
            }
            let mut name: String = chars[i + 1..j].iter().collect();
            while name.ends_with('.') {
                name.pop();
            }
            if !name.is_empty() && name.chars().count() <= MAX_MENTION_CHARS {
                out.push(name.to_ascii_lowercase());
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The status after a disposition was recorded or changed, and whether approvals are
/// invalidated (FR-054): an approved analysis returns to in review; every other status stays.
pub const fn after_disposition_change(status: Status) -> (Status, bool) {
    match status {
        Status::Approved => (Status::InReview, true),
        s => (s, false),
    }
}

/// Everyone who recorded or last changed the disposition in force of a blocking finding
/// (four-eyes per disposition, ADR-0034 Q-34-2): `who(id)` answers the person who first
/// recorded and the person who last changed the disposition of finding `id`, if it has one.
/// Sorted, unique.
pub fn dispositioned_by<'a>(
    findings: &[Finding],
    who: impl Fn(&str) -> Option<(&'a str, &'a str)>,
) -> Vec<String> {
    let mut out: Vec<String> = findings
        .iter()
        .filter(|f| f.blocking)
        .filter_map(|f| who(&f.id))
        .flat_map(|(first, last)| [first.to_owned(), last.to_owned()])
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The blocking findings for which `has_disposition` answers `false`, in order.
pub fn undispositioned(
    findings: &[Finding],
    has_disposition: impl Fn(&str) -> bool,
) -> Vec<&Finding> {
    findings
        .iter()
        .filter(|f| f.blocking && !has_disposition(&f.id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(source: FindingSource, kind: &str) -> Finding {
        Finding {
            id: format!("f-{source:?}-{kind}"),
            source,
            kind: kind.to_owned(),
            subject: "FB_Safe".to_owned(),
            text: "text".to_owned(),
            candidates: Vec::new(),
            blocking: true,
            rule_finding_id: (source == FindingSource::Rule)
                .then(|| "RF-0123456789abcdef".to_owned()),
        }
    }

    #[test]
    fn kinds_per_finding() {
        let r1 = finding(FindingSource::Reconciliation, "R1");
        let r2 = finding(FindingSource::Reconciliation, "R2");
        let v = finding(FindingSource::Verdict, "affected");
        assert!(!allowed_kinds(&r1).contains(&DispositionKind::Confirmed));
        assert_eq!(allowed_kinds(&r2), &DispositionKind::ALL);
        assert_eq!(allowed_kinds(&v), &DispositionKind::ALL);
        assert_eq!(
            kinds_needing_justification(&r2),
            DispositionKind::ALL.to_vec()
        );
        assert_eq!(
            kinds_needing_justification(&v),
            vec![DispositionKind::NotRelevant, DispositionKind::ProductDefect]
        );
    }

    #[test]
    fn rule_findings_need_a_sentence_for_an_accepted_deviation() {
        let p = Policy::default_policy();
        let r = finding(FindingSource::Rule, "RC-01");
        assert_eq!(allowed_kinds(&r), &DispositionKind::ALL);
        assert_eq!(
            kinds_needing_justification(&r),
            DispositionKind::ALL.to_vec()
        );
        assert_eq!(
            check_disposition(&p, &r, DispositionKind::Confirmed, None),
            vec![Violation::JustificationMissing]
        );
        assert_eq!(
            check_disposition(&p, &r, DispositionKind::Confirmed, Some("ok")),
            vec![Violation::JustificationSentence]
        );
        assert!(
            check_disposition(
                &p,
                &r,
                DispositionKind::Confirmed,
                Some("Accepted: the HMI button is guarded by key switch S7.")
            )
            .is_empty()
        );
        assert_eq!(
            check_disposition(&p, &r, DispositionKind::NotRelevant, Some("n/a")),
            vec![Violation::JustificationSentence]
        );
        // A rule that flagged wrongly: any non-empty reason, as for every product defect.
        assert!(
            check_disposition(
                &p,
                &r,
                DispositionKind::ProductDefect,
                Some("Not a bypass.")
            )
            .is_empty()
        );
        assert!(sentence_required(&r, DispositionKind::Confirmed));
        assert!(!sentence_required(
            &finding(FindingSource::Verdict, "affected"),
            DispositionKind::Confirmed
        ));
    }

    #[test]
    fn dispositioned_by_lists_first_and_last_of_blocking_findings() {
        let mut a = finding(FindingSource::Rule, "RC-01");
        a.id = "f-a".to_owned();
        let mut b = finding(FindingSource::Verdict, "affected");
        b.id = "f-b".to_owned();
        let mut c = finding(FindingSource::Rule, "RC-04");
        c.id = "f-c".to_owned();
        c.blocking = false;
        let fs = [a, b, c];
        let who = |id: &str| match id {
            "f-a" => Some(("p-1", "p-2")),
            "f-b" => Some(("p-3", "p-3")),
            "f-c" => Some(("p-9", "p-9")),
            _ => None,
        };
        assert_eq!(dispositioned_by(&fs, who), vec!["p-1", "p-2", "p-3"]);
        assert!(dispositioned_by(&fs, |_| None).is_empty());
    }

    #[test]
    fn justification_rules() {
        let p = Policy::default_policy();
        let v = finding(FindingSource::Verdict, "affected");
        let r1 = finding(FindingSource::Reconciliation, "R1");
        let r2 = finding(FindingSource::Reconciliation, "R2");
        // Confirmed verdict: no justification needed.
        assert!(check_disposition(&p, &v, DispositionKind::Confirmed, None).is_empty());
        assert!(check_disposition(&p, &v, DispositionKind::Confirmed, Some("  ")).is_empty());
        // Confirmed reconciliation finding: a reason is needed (FR-040).
        assert_eq!(
            check_disposition(&p, &r2, DispositionKind::Confirmed, None),
            vec![Violation::JustificationMissing]
        );
        // R1 cannot be confirmed.
        assert_eq!(
            check_disposition(&p, &r1, DispositionKind::Confirmed, Some("It is real.")),
            vec![Violation::DispositionKind]
        );
        // Not relevant: at least one sentence.
        for short in ["ok", "n/a", "-", "not relevant", "   x  y   "] {
            assert_eq!(
                check_disposition(&p, &v, DispositionKind::NotRelevant, Some(short)),
                vec![Violation::JustificationSentence],
                "{short}"
            );
        }
        assert_eq!(
            check_disposition(&p, &v, DispositionKind::NotRelevant, None),
            vec![Violation::JustificationMissing]
        );
        assert!(
            check_disposition(
                &p,
                &v,
                DispositionKind::NotRelevant,
                Some("The changed timer only drives the indicator lamp.")
            )
            .is_empty()
        );
        // German text counts the same way.
        assert!(
            check_disposition(
                &p,
                &r1,
                DispositionKind::NotRelevant,
                Some("Der Baustein ist in beiden Exporten bytegleich.")
            )
            .is_empty()
        );
        // Product defect: any non-empty reason.
        assert!(
            check_disposition(
                &p,
                &r1,
                DispositionKind::ProductDefect,
                Some("Missed FB_X.")
            )
            .is_empty()
        );
        assert_eq!(
            check_disposition(&p, &r1, DispositionKind::ProductDefect, Some("a\u{0}b")),
            vec![Violation::JustificationInvalid]
        );
        let long = "word ".repeat(MAX_JUSTIFICATION_CHARS);
        assert_eq!(
            check_disposition(&p, &v, DispositionKind::NotRelevant, Some(&long)),
            vec![Violation::JustificationInvalid]
        );
        // Line breaks are allowed.
        assert!(
            check_disposition(
                &p,
                &v,
                DispositionKind::NotRelevant,
                Some("First line of the reason.\nSecond line.")
            )
            .is_empty()
        );
    }

    #[test]
    fn who_may_disposition_and_comment() {
        let p = Policy::default_policy();
        let subject = |status| Subject {
            status,
            author_id: "a",
            reviewer_ids: &[],
            undispositioned: 0,
            dispositioned_by: &[],
            rule_set_changed: false,
        };
        let actor = |id, admin, roles| Actor {
            actor_id: id,
            admin,
            roles,
        };
        let author = actor("a", false, &[Role::Author]);
        let other_author = actor("x", false, &[Role::Author]);
        let reviewer = actor("r", false, &[Role::SafetyReviewer]);
        let viewer = actor("v", false, &[Role::Viewer, Role::Auditor]);
        let admin = actor("z", true, &[Role::SafetyReviewer]);
        for s in [
            Status::Draft,
            Status::InReview,
            Status::Approved,
            Status::NeedsAnalysis,
        ] {
            assert!(disposition_availability(&p, author, subject(s)).is_empty());
            assert!(disposition_availability(&p, reviewer, subject(s)).is_empty());
            assert_eq!(
                disposition_availability(&p, other_author, subject(s)),
                vec![Violation::Role]
            );
            assert_eq!(
                disposition_availability(&p, viewer, subject(s)),
                vec![Violation::Role]
            );
            assert_eq!(
                disposition_availability(&p, admin, subject(s)),
                vec![Violation::Admin]
            );
        }
        assert_eq!(
            disposition_availability(&p, author, subject(Status::Rejected)),
            vec![Violation::Status]
        );
        assert_eq!(
            disposition_role(&p, author, subject(Status::Draft)),
            Some(Role::Author)
        );
        assert_eq!(
            disposition_role(&p, reviewer, subject(Status::Draft)),
            Some(Role::SafetyReviewer)
        );
        // The author without the Author role (it was removed) records nothing.
        assert_eq!(
            disposition_availability(
                &p,
                actor("a", false, &[Role::SafetyReviewer]),
                subject(Status::Draft)
            ),
            vec![Violation::Role]
        );
        assert!(comment_availability(&p, author).is_empty());
        assert!(comment_availability(&p, other_author).is_empty());
        assert!(comment_availability(&p, reviewer).is_empty());
        assert_eq!(comment_availability(&p, viewer), vec![Violation::Role]);
        assert_eq!(comment_availability(&p, admin), vec![Violation::Admin]);
        assert_eq!(
            comment_role(&p, &[Role::SafetyApprover]),
            Some(Role::SafetyApprover)
        );
    }

    #[test]
    fn comments_and_mentions() {
        assert_eq!(check_comment("  "), vec![Violation::CommentEmpty]);
        assert_eq!(
            check_comment("a\u{1b}[31m"),
            vec![Violation::CommentInvalid]
        );
        assert_eq!(
            check_comment(&"x".repeat(MAX_COMMENT_CHARS + 1)),
            vec![Violation::CommentInvalid]
        );
        assert!(check_comment("<script>alert(1)</script> is just text\nsecond line").is_empty());
        assert_eq!(
            mentions("@Rita please check. cc @bob.smith, @bob.smith and @alice."),
            vec!["alice", "bob.smith", "rita"]
        );
        assert_eq!(
            mentions("mail a@b.example or @@x or @ alone"),
            Vec::<String>::new()
        );
        assert_eq!(
            mentions(&format!("@{}", "a".repeat(65))),
            Vec::<String>::new()
        );
        assert_eq!(mentions("(@vera)"), vec!["vera"]);
    }

    #[test]
    fn disposition_change_invalidates_only_approvals() {
        assert_eq!(
            after_disposition_change(Status::Approved),
            (Status::InReview, true)
        );
        for s in [
            Status::Draft,
            Status::InReview,
            Status::NeedsAnalysis,
            Status::Rejected,
        ] {
            assert_eq!(after_disposition_change(s), (s, false));
        }
    }
}
