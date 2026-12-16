//! Review and approval workflow of a change analysis, and the four-eyes policy (ADR-0011,
//! FR-053, ADR-0021 D-12).
//!
//! Pure functions, no I/O, no clock: the server asks [`evaluate`] whether an actor may take an
//! action, and gets back every rule that fails as a stable code ([`Violation`]). The same codes
//! are shown in the web app (`error-<code>` Fluent messages) and written into the audit log, so
//! a refusal is explainable.
//!
//! States (first slice of ARCHITECTURE §14): `draft → in-review → approved | rejected |
//! needs-analysis`, and `needs-analysis → in-review` on resubmission. `approved` and
//! `rejected` are final in this slice: rework is a new change analysis.
//!
//! Default policy ([`Policy::default_policy`]):
//! - only the author submits;
//! - nobody decides on their own analysis (author ≠ reviewer, D-12; author ≠ approver);
//! - reject / needs-analysis need the Safety reviewer or Safety approver role;
//! - approve needs the Safety approver role, an approver who is not a reviewer of the same
//!   analysis (configurable), re-authentication, the statement confirmed and a reason;
//! - global admins never author, review or approve;
//! - submit and approve are refused while a blocking finding has no disposition
//!   ([`Violation::Dispositions`], FR-052, AN-10; ADR-0034). Dispositions and comments are in
//!   [`review`]; a disposition recorded or changed after approval returns the analysis to in
//!   review ([`review::after_disposition_change`], FR-054);
//! - four-eyes per disposition (ADR-0034 Q-34-2, ADR-0038): the approver may not approve an
//!   analysis in which they recorded or last changed the disposition of a blocking finding
//!   ([`Violation::DispositionedByApprover`]), unless the site policy allows it
//!   ([`Policy::approver_may_disposition`], printed with the policy id);
//! - approve is refused when the analysis ran another rule set than the server's
//!   ([`Violation::RuleSetChanged`], FR-054).
//!
//! Decisions: `DESIGN_NOTES.md` (WF-xx).
#![forbid(unsafe_code)]

pub mod review;

use lp_api_types::{Action, PolicyInfo, Role, Status};

/// The four-eyes policy (configurable by Admin in later milestones; printed with every
/// approval).
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent policy switches, each printed in the signed approval"
)]
pub struct Policy {
    /// Policy id.
    pub id: String,
    /// Version; any change of the policy bumps it.
    pub version: u32,
    /// Role needed to approve.
    pub approver_role: Role,
    /// Roles that may reject or ask for more analysis.
    pub reviewer_roles: Vec<Role>,
    /// The author may decide on their own analysis (default false, D-12).
    pub author_may_decide: bool,
    /// A reviewer of the analysis may also approve it (default false, FR-053).
    pub reviewer_may_approve: bool,
    /// Approval needs re-authentication (default true).
    pub reauthentication: bool,
    /// Minimum characters of a reason (default 15, design system §7.6).
    pub min_reason_chars: u32,
    /// The approver may approve an analysis in which they recorded or last changed the
    /// disposition of a blocking finding (default false: four-eyes per disposition, ADR-0034
    /// Q-34-2). Switched on by the site configuration only; the policy id says so.
    pub approver_may_disposition: bool,
}

/// Id of the default policy.
pub const DEFAULT_POLICY_ID: &str = "lp.four-eyes.default";
/// Id of the default policy with the approver allowed to approve their own dispositions
/// (ADR-0038): a different id, so the signed approval statement shows which rule applied.
pub const APPROVER_DISPOSITIONS_POLICY_ID: &str = "lp.four-eyes.approver-dispositions";
/// Version of both policies (2: four-eyes per disposition, ADR-0038; 1 had no such rule).
pub const POLICY_VERSION: u32 = 2;

/// Maximum characters of a reason (as `lp-evidence` accepts in a record).
pub const MAX_REASON_CHARS: usize = 4000;

impl Policy {
    /// The default policy `lp.four-eyes.default` version 2.
    pub fn default_policy() -> Self {
        Self {
            id: DEFAULT_POLICY_ID.to_owned(),
            version: POLICY_VERSION,
            approver_role: Role::SafetyApprover,
            reviewer_roles: vec![Role::SafetyReviewer, Role::SafetyApprover],
            author_may_decide: false,
            reviewer_may_approve: false,
            reauthentication: true,
            min_reason_chars: 15,
            approver_may_disposition: false,
        }
    }

    /// The site's policy: the default, or with `approver_may_disposition` the default with
    /// that one rule relaxed, under its own id `lp.four-eyes.approver-dispositions`.
    pub fn site(approver_may_disposition: bool) -> Self {
        if approver_may_disposition {
            Self {
                id: APPROVER_DISPOSITIONS_POLICY_ID.to_owned(),
                approver_may_disposition: true,
                ..Self::default_policy()
            }
        } else {
            Self::default_policy()
        }
    }

    /// `id@version`, as printed with approvals.
    pub fn label(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }

    /// The API form.
    pub fn info(&self) -> PolicyInfo {
        PolicyInfo {
            id: self.id.clone(),
            version: self.version,
            approver_role: self.approver_role,
            reviewer_roles: self.reviewer_roles.clone(),
            author_may_decide: self.author_may_decide,
            reauthentication: self.reauthentication,
            min_reason_chars: self.min_reason_chars,
            approver_may_disposition: self.approver_may_disposition,
        }
    }
}

/// A rule that blocks an action. [`Violation::code`] is stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Violation {
    /// The action is not possible in the current status.
    Status,
    /// The actor lacks the role the action needs.
    Role,
    /// Global admins do not author, review or approve.
    Admin,
    /// Only the author submits their analysis.
    NotAuthor,
    /// The author cannot decide on their own analysis (D-12).
    Author,
    /// A reviewer of the analysis cannot also approve it.
    Reviewer,
    /// One administrator controls both the author's and the approver's account (set the
    /// password of both, or, under the two-admin rule, created them or granted their roles),
    /// or is one of them and controls the other (M8 review F-05). Checked by the server, which
    /// holds the account history.
    SameAdmin,
    /// No reason given.
    ReasonMissing,
    /// The reason is shorter than the policy minimum.
    ReasonTooShort,
    /// The reason is too long or contains control characters.
    ReasonInvalid,
    /// Re-authentication is missing or failed.
    Reauthentication,
    /// The approval statement was not confirmed.
    Statement,
    /// A blocking finding has no disposition (FR-052, AN-10).
    Dispositions,
    /// The disposition is not one this finding accepts (an R1 finding cannot be confirmed).
    DispositionKind,
    /// The disposition needs a justification and none was given (FR-040, FR-052).
    JustificationMissing,
    /// "Not relevant" needs a justification of at least one sentence (FR-052).
    JustificationSentence,
    /// The justification is too long or contains control characters.
    JustificationInvalid,
    /// The comment is empty.
    CommentEmpty,
    /// The comment is too long or contains control characters.
    CommentInvalid,
    /// The approver recorded or last changed the disposition of a blocking finding of this
    /// analysis (four-eyes per disposition, ADR-0034 Q-34-2; ADR-0038).
    DispositionedByApprover,
    /// The analysis ran with another rule set than the server now has (FR-054): it cannot
    /// be approved; a new change analysis is needed.
    RuleSetChanged,
}

impl Violation {
    /// Stable code (API `Problem.violations`, Fluent id suffix, audit details).
    pub const fn code(self) -> &'static str {
        match self {
            Self::Status => "workflow.status",
            Self::Role => "rbac.role",
            Self::Admin => "rbac.admin",
            Self::NotAuthor => "workflow.not-author",
            Self::Author => "four-eyes.author",
            Self::Reviewer => "four-eyes.reviewer",
            Self::SameAdmin => "four-eyes.same-admin",
            Self::ReasonMissing => "reason.missing",
            Self::ReasonTooShort => "reason.too-short",
            Self::ReasonInvalid => "reason.invalid",
            Self::Reauthentication => "reauth.failed",
            Self::Statement => "statement.unconfirmed",
            Self::Dispositions => "disposition.missing",
            Self::DispositionKind => "disposition.kind",
            Self::JustificationMissing => "justification.missing",
            Self::JustificationSentence => "justification.sentence",
            Self::JustificationInvalid => "justification.invalid",
            Self::CommentEmpty => "comment.empty",
            Self::CommentInvalid => "comment.invalid",
            Self::DispositionedByApprover => "four-eyes.disposition",
            Self::RuleSetChanged => "rule-set.changed",
        }
    }

    /// `true` for violations of who may act (403); the others are input errors (422) or
    /// state conflicts (409).
    pub const fn is_authorisation(self) -> bool {
        matches!(
            self,
            Self::Role
                | Self::Admin
                | Self::NotAuthor
                | Self::Author
                | Self::Reviewer
                | Self::SameAdmin
                | Self::DispositionedByApprover
        )
    }
}

/// The acting user.
#[derive(Debug, Clone, Copy)]
pub struct Actor<'a> {
    /// Pseudonymous person id.
    pub actor_id: &'a str,
    /// Global admin.
    pub admin: bool,
    /// Roles on the analysis's project.
    pub roles: &'a [Role],
}

/// The analysis as far as the rules need it.
#[derive(Debug, Clone, Copy)]
pub struct Subject<'a> {
    /// Current status.
    pub status: Status,
    /// Author's person id.
    pub author_id: &'a str,
    /// Person ids of everyone who took a review action (reject / needs-analysis) on it.
    pub reviewer_ids: &'a [String],
    /// Number of blocking findings without a disposition ([`review::undispositioned`]).
    pub undispositioned: usize,
    /// Person ids of everyone who recorded or last changed the disposition in force of a
    /// blocking finding ([`review::dispositioned_by`]).
    pub dispositioned_by: &'a [String],
    /// The analysis ran with another rule set than the server's (or without the rule checks).
    pub rule_set_changed: bool,
}

/// What the actor supplies with the action.
#[derive(Debug, Clone, Copy, Default)]
pub struct Attempt<'a> {
    /// Reason text.
    pub reason: Option<&'a str>,
    /// The server verified the actor's password within this request.
    pub reauthenticated: bool,
    /// The approval statement checkbox was ticked.
    pub statement_confirmed: bool,
}

/// The status after `action`, if the action is possible from `status`.
pub const fn next_status(status: Status, action: Action) -> Option<Status> {
    match (status, action) {
        (Status::Draft | Status::NeedsAnalysis, Action::Submit) => Some(Status::InReview),
        (Status::InReview, Action::Approve) => Some(Status::Approved),
        (Status::InReview, Action::Reject) => Some(Status::Rejected),
        (Status::InReview, Action::NeedsAnalysis) => Some(Status::NeedsAnalysis),
        _ => None,
    }
}

/// The role an actor acts in for `action`: the most specific role that grants it.
pub fn acting_role(policy: &Policy, roles: &[Role], action: Action) -> Option<Role> {
    match action {
        Action::Submit => roles.contains(&Role::Author).then_some(Role::Author),
        Action::Approve => roles
            .contains(&policy.approver_role)
            .then_some(policy.approver_role),
        Action::Reject | Action::NeedsAnalysis => policy
            .reviewer_roles
            .iter()
            .find(|r| roles.contains(r))
            .copied(),
    }
}

/// Every rule that blocks `actor` from taking `action` on `subject` **now**, without the
/// per-request inputs (reason, re-authentication, statement). Empty = available.
pub fn availability(
    policy: &Policy,
    actor: Actor<'_>,
    subject: Subject<'_>,
    action: Action,
) -> Vec<Violation> {
    let mut v = Vec::new();
    if next_status(subject.status, action).is_none() {
        v.push(Violation::Status);
    }
    if actor.admin {
        v.push(Violation::Admin);
    }
    if acting_role(policy, actor.roles, action).is_none() {
        v.push(Violation::Role);
    }
    let is_author = actor.actor_id == subject.author_id;
    if matches!(action, Action::Submit | Action::Approve) && subject.undispositioned > 0 {
        v.push(Violation::Dispositions);
    }
    match action {
        Action::Submit => {
            if !is_author {
                v.push(Violation::NotAuthor);
            }
        }
        Action::Approve | Action::Reject | Action::NeedsAnalysis => {
            if is_author && !policy.author_may_decide {
                v.push(Violation::Author);
            }
            if action == Action::Approve
                && !policy.reviewer_may_approve
                && subject.reviewer_ids.iter().any(|r| r == actor.actor_id)
            {
                v.push(Violation::Reviewer);
            }
            if action == Action::Approve
                && !policy.approver_may_disposition
                && subject.dispositioned_by.iter().any(|r| r == actor.actor_id)
            {
                v.push(Violation::DispositionedByApprover);
            }
            if action == Action::Approve && subject.rule_set_changed {
                v.push(Violation::RuleSetChanged);
            }
        }
    }
    v.sort();
    v.dedup();
    v
}

/// Every rule that blocks the attempt: [`availability`] plus the reason, re-authentication and
/// statement rules. Empty = the action may be taken.
pub fn evaluate(
    policy: &Policy,
    actor: Actor<'_>,
    subject: Subject<'_>,
    action: Action,
    attempt: Attempt<'_>,
) -> Vec<Violation> {
    let mut v = availability(policy, actor, subject, action);
    if action != Action::Submit {
        match attempt.reason.map(str::trim) {
            None | Some("") => v.push(Violation::ReasonMissing),
            Some(r) => {
                let n = r.chars().count();
                if n < usize::try_from(policy.min_reason_chars).unwrap_or(usize::MAX) {
                    v.push(Violation::ReasonTooShort);
                }
                if n > MAX_REASON_CHARS || r.chars().any(|c| c.is_control() && c != '\n') {
                    v.push(Violation::ReasonInvalid);
                }
            }
        }
    }
    if action == Action::Approve {
        if policy.reauthentication && !attempt.reauthenticated {
            v.push(Violation::Reauthentication);
        }
        if !attempt.statement_confirmed {
            v.push(Violation::Statement);
        }
    }
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const AUTHOR: &str = "person-a";
    const REVIEWER: &str = "person-r";
    const APPROVER: &str = "person-p";

    fn subject(status: Status, reviewers: &[String]) -> Subject<'_> {
        Subject {
            status,
            author_id: AUTHOR,
            reviewer_ids: reviewers,
            undispositioned: 0,
            dispositioned_by: &[],
            rule_set_changed: false,
        }
    }

    fn actor<'a>(id: &'a str, roles: &'a [Role]) -> Actor<'a> {
        Actor {
            actor_id: id,
            admin: false,
            roles,
        }
    }

    fn ok_attempt() -> Attempt<'static> {
        Attempt {
            reason: Some("Reviewed the path to SF-03; re-test VT-03."),
            reauthenticated: true,
            statement_confirmed: true,
        }
    }

    #[test]
    fn transitions() {
        use Action::{Approve, Reject, Submit};
        use Status::{Approved, Draft, InReview, Rejected};
        assert_eq!(next_status(Draft, Submit), Some(InReview));
        assert_eq!(next_status(Status::NeedsAnalysis, Submit), Some(InReview));
        assert_eq!(next_status(InReview, Approve), Some(Approved));
        assert_eq!(next_status(InReview, Reject), Some(Rejected));
        assert_eq!(
            next_status(InReview, Action::NeedsAnalysis),
            Some(Status::NeedsAnalysis)
        );
        for s in [Draft, Approved, Rejected, Status::NeedsAnalysis] {
            assert_eq!(next_status(s, Approve), None, "{s:?}");
        }
        for s in [InReview, Approved, Rejected] {
            assert_eq!(next_status(s, Submit), None, "{s:?}");
        }
    }

    #[test]
    fn author_cannot_approve_own_analysis_even_with_the_role() {
        let p = Policy::default_policy();
        let roles = [Role::Author, Role::SafetyApprover];
        let v = evaluate(
            &p,
            actor(AUTHOR, &roles),
            subject(Status::InReview, &[]),
            Action::Approve,
            ok_attempt(),
        );
        assert_eq!(v, vec![Violation::Author]);
        for a in [Action::Reject, Action::NeedsAnalysis] {
            let v = evaluate(
                &p,
                actor(AUTHOR, &roles),
                subject(Status::InReview, &[]),
                a,
                ok_attempt(),
            );
            assert_eq!(v, vec![Violation::Author], "{a:?}");
        }
        // Relaxed policy (configurable; printed).
        let relaxed = Policy {
            author_may_decide: true,
            ..Policy::default_policy()
        };
        assert!(
            evaluate(
                &relaxed,
                actor(AUTHOR, &roles),
                subject(Status::InReview, &[]),
                Action::Approve,
                ok_attempt()
            )
            .is_empty()
        );
    }

    #[test]
    fn approver_needs_role_and_independence_from_reviewers() {
        let p = Policy::default_policy();
        let reviewers = vec![REVIEWER.to_owned()];
        let ok = evaluate(
            &p,
            actor(APPROVER, &[Role::SafetyApprover]),
            subject(Status::InReview, &reviewers),
            Action::Approve,
            ok_attempt(),
        );
        assert!(ok.is_empty(), "{ok:?}");
        let v = evaluate(
            &p,
            actor(REVIEWER, &[Role::SafetyReviewer]),
            subject(Status::InReview, &reviewers),
            Action::Approve,
            ok_attempt(),
        );
        assert_eq!(v, vec![Violation::Role, Violation::Reviewer]);
        let v = evaluate(
            &p,
            actor(REVIEWER, &[Role::SafetyApprover]),
            subject(Status::InReview, &reviewers),
            Action::Approve,
            ok_attempt(),
        );
        assert_eq!(v, vec![Violation::Reviewer]);
        let v = evaluate(
            &p,
            actor(APPROVER, &[Role::Viewer, Role::Auditor]),
            subject(Status::InReview, &[]),
            Action::Reject,
            ok_attempt(),
        );
        assert_eq!(v, vec![Violation::Role]);
    }

    #[test]
    fn admin_never_decides() {
        let p = Policy::default_policy();
        let a = Actor {
            actor_id: APPROVER,
            admin: true,
            roles: &[Role::SafetyApprover],
        };
        let v = evaluate(
            &p,
            a,
            subject(Status::InReview, &[]),
            Action::Approve,
            ok_attempt(),
        );
        assert_eq!(v, vec![Violation::Admin]);
    }

    #[test]
    fn approval_needs_reason_reauth_and_statement() {
        let p = Policy::default_policy();
        let a = actor(APPROVER, &[Role::SafetyApprover]);
        let s = subject(Status::InReview, &[]);
        let v = evaluate(&p, a, s, Action::Approve, Attempt::default());
        assert_eq!(
            v,
            vec![
                Violation::ReasonMissing,
                Violation::Reauthentication,
                Violation::Statement
            ]
        );
        let short = Attempt {
            reason: Some("ok"),
            ..ok_attempt()
        };
        assert_eq!(
            evaluate(&p, a, s, Action::Approve, short),
            vec![Violation::ReasonTooShort]
        );
        let ctrl = Attempt {
            reason: Some("fifteen chars long\u{0}"),
            ..ok_attempt()
        };
        assert_eq!(
            evaluate(&p, a, s, Action::Approve, ctrl),
            vec![Violation::ReasonInvalid]
        );
        let ws = Attempt {
            reason: Some("     "),
            ..ok_attempt()
        };
        assert_eq!(
            evaluate(&p, a, s, Action::Reject, ws),
            vec![Violation::ReasonMissing]
        );
    }

    #[test]
    fn submit_only_by_author_from_draft_or_needs_analysis() {
        let p = Policy::default_policy();
        let author = actor(AUTHOR, &[Role::Author]);
        assert!(availability(&p, author, subject(Status::Draft, &[]), Action::Submit).is_empty());
        assert!(
            availability(
                &p,
                author,
                subject(Status::NeedsAnalysis, &[]),
                Action::Submit
            )
            .is_empty()
        );
        assert_eq!(
            availability(&p, author, subject(Status::InReview, &[]), Action::Submit),
            vec![Violation::Status]
        );
        let other = actor("person-x", &[Role::Author]);
        assert_eq!(
            availability(&p, other, subject(Status::Draft, &[]), Action::Submit),
            vec![Violation::NotAuthor]
        );
    }

    #[test]
    fn undispositioned_findings_block_submit_and_approve_only() {
        let p = Policy::default_policy();
        let open = Subject {
            undispositioned: 2,
            ..subject(Status::Draft, &[])
        };
        assert_eq!(
            availability(&p, actor(AUTHOR, &[Role::Author]), open, Action::Submit),
            vec![Violation::Dispositions]
        );
        let review = Subject {
            undispositioned: 1,
            ..subject(Status::InReview, &[])
        };
        let approver = actor(APPROVER, &[Role::SafetyApprover]);
        assert_eq!(
            evaluate(&p, approver, review, Action::Approve, ok_attempt()),
            vec![Violation::Dispositions]
        );
        // Sending back stays possible: that is how a reviewer asks for the missing ones.
        for a in [Action::Reject, Action::NeedsAnalysis] {
            assert!(evaluate(&p, approver, review, a, ok_attempt()).is_empty());
        }
        assert!(!Violation::Dispositions.is_authorisation());
    }

    #[test]
    fn approver_who_dispositioned_cannot_approve_unless_the_site_allows_it() {
        let p = Policy::default_policy();
        let by = vec![AUTHOR.to_owned(), APPROVER.to_owned()];
        let s = Subject {
            dispositioned_by: &by,
            ..subject(Status::InReview, &[])
        };
        let approver = actor(APPROVER, &[Role::SafetyApprover]);
        assert_eq!(
            evaluate(&p, approver, s, Action::Approve, ok_attempt()),
            vec![Violation::DispositionedByApprover]
        );
        assert_eq!(
            Violation::DispositionedByApprover.code(),
            "four-eyes.disposition"
        );
        assert!(Violation::DispositionedByApprover.is_authorisation());
        // Sending back stays possible.
        for a in [Action::Reject, Action::NeedsAnalysis] {
            assert!(evaluate(&p, approver, s, a, ok_attempt()).is_empty());
        }
        // Another approver is not affected.
        let other = actor("person-q", &[Role::SafetyApprover]);
        assert!(evaluate(&p, other, s, Action::Approve, ok_attempt()).is_empty());
        // The site switch allows it.
        assert!(
            evaluate(
                &Policy::site(true),
                approver,
                s,
                Action::Approve,
                ok_attempt()
            )
            .is_empty()
        );
    }

    #[test]
    fn another_rule_set_blocks_approval_only() {
        let p = Policy::default_policy();
        let s = Subject {
            rule_set_changed: true,
            ..subject(Status::InReview, &[])
        };
        let approver = actor(APPROVER, &[Role::SafetyApprover]);
        assert_eq!(
            evaluate(&p, approver, s, Action::Approve, ok_attempt()),
            vec![Violation::RuleSetChanged]
        );
        assert!(!Violation::RuleSetChanged.is_authorisation());
        for a in [Action::Reject, Action::NeedsAnalysis] {
            assert!(evaluate(&p, approver, s, a, ok_attempt()).is_empty());
        }
    }

    #[test]
    fn codes_are_unique_and_policy_label() {
        let all = [
            Violation::Status,
            Violation::Role,
            Violation::Admin,
            Violation::NotAuthor,
            Violation::Author,
            Violation::Reviewer,
            Violation::SameAdmin,
            Violation::ReasonMissing,
            Violation::ReasonTooShort,
            Violation::ReasonInvalid,
            Violation::Reauthentication,
            Violation::Statement,
            Violation::Dispositions,
            Violation::DispositionKind,
            Violation::JustificationMissing,
            Violation::JustificationSentence,
            Violation::JustificationInvalid,
            Violation::CommentEmpty,
            Violation::CommentInvalid,
            Violation::DispositionedByApprover,
            Violation::RuleSetChanged,
        ];
        let mut codes: Vec<&str> = all.iter().map(|v| v.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), all.len());
        assert_eq!(Policy::default_policy().label(), "lp.four-eyes.default@2");
        assert_eq!(Policy::site(false), Policy::default_policy());
        assert_eq!(
            Policy::site(true).label(),
            "lp.four-eyes.approver-dispositions@2"
        );
        assert!(Policy::site(true).info().approver_may_disposition);
        assert_eq!(
            acting_role(
                &Policy::default_policy(),
                &[Role::SafetyApprover],
                Action::Reject
            ),
            Some(Role::SafetyApprover)
        );
    }
}
