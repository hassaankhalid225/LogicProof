// Small hand-written API payloads for component tests (shapes as in src/api/types.ts).
import type { AnalysisDetail, FunctionResult, SessionInfo } from "../api/types";

export const ENGINEER: SessionInfo = {
  user: {
    actor_id: "person-0000000000000001",
    username: "eng",
    display_name: "Erik Engineer",
    admin: false,
  },
  csrf_token: "csrf-test-token",
  idle_timeout_secs: 1800,
};

function fn(id: string, verdict: string, rule: string): FunctionResult {
  return {
    id,
    name: `Function ${id}`,
    verdict: verdict as FunctionResult["verdict"],
    qualifiers: [],
    rule,
    reason: `reason for ${id}`,
    changes: [],
    modes: {},
    inputs_added: [],
    inputs_removed: [],
    notes: [],
  };
}

export function analysisDetail(over: Partial<AnalysisDetail> = {}): AnalysisDetail {
  const functions = [
    fn("SF-01", "not affected", "V5"),
    fn("SF-03", "affected", "V2"),
    fn("SF-05", "unknown", "V3 incomplete-project"),
    // An unexpected verdict string must never be shown as "not affected".
    fn("SF-09", "maybe", "V9"),
  ];
  const sf03 = functions[1];
  if (sf03 !== undefined) {
    sf03.qualifiers = ["timing"];
    sf03.path = { version: "new", hops: ["Op SafetyMain n4/op0", "  --D--> Fo SafetyMain [out]"] };
  }
  return {
    summary: {
      id: "CA-0001",
      project_id: "P-0001",
      title: "Release AND to OR",
      status: "in-review",
      author: { actor_id: ENGINEER.user.actor_id, display_name: "Erik Engineer" },
      created_at: "2026-12-16T09:30:00Z",
      counts: { affected: 1, not_affected: 1, unknown: 2 },
      unresolved_calls: 0,
    },
    inputs: {
      old_path: "press/old",
      new_path: "press/new",
      register_path: "press/register.json",
      hints_path: null,
      old_snapshot: "a".repeat(64),
      new_snapshot: "b".repeat(64),
      old_files: 7,
      new_files: 7,
      old_blocking: false,
      new_blocking: false,
    },
    result: {
      impact: {
        schema: "logicproof.impact/1",
        analysis_version: "impact-1",
        mode: "ci-refine",
        diff: {
          changes: [],
          summary: { changes: 1, informational: 0, units_changed: 1, units_unchanged: 3 },
        },
        diff_hash: "c".repeat(64),
        functions,
        not_analysed: ["SF-02"],
        unchanged_affected: [],
        reached_no_output: [],
        incomplete: { unresolved_calls: 0, calls: [] },
        unmapped_seeds: [],
        not_called: [],
        summary: {},
      },
      impact_hash: "d".repeat(64),
      revalidation: {
        schema: "logicproof.revalidation/1",
        tests: [
          {
            id: "VT-03",
            title: "Release test",
            functions: ["SF-03"],
            suggested: true,
            rule: "S1",
            reasons: [{ rule: "S1", text: "SF-03 is affected" }],
          },
        ],
        items: [],
        flags: [],
        summary: { suggested: 1, not_suggested: 0, items: 0, flags: 0 },
      },
      revalidation_hash: "e".repeat(64),
      register_hash: "f".repeat(64),
      old_project_sem: "1".repeat(64),
      new_project_sem: "2".repeat(64),
    },
    result_sha256: "3".repeat(64),
    record_hash: "4".repeat(64),
    history: [],
    actions: {
      submit: { allowed: false, reason: "workflow.status" },
      approve: { allowed: false, reason: "four-eyes.author" },
      reject: { allowed: false, reason: "four-eyes.author" },
      needs_analysis: { allowed: false, reason: "four-eyes.author" },
    },
    policy: {
      id: "lp.four-eyes.default",
      version: 1,
      approver_role: "safety-approver",
      reviewer_roles: ["safety-reviewer", "safety-approver"],
      author_may_decide: false,
      reauthentication: true,
      min_reason_chars: 15,
    },
    approval: null,
    ...over,
  };
}

/** A `fetch` stub answering by method + path; unknown routes get a 404 problem. */
export function fetchStub(routes: Record<string, { status: number; body?: unknown }>) {
  const calls: { method: string; url: string; body: unknown; headers: Record<string, string> }[] =
    [];
  const impl = async (url: string, init?: RequestInit) => {
    const method = init?.method ?? "GET";
    const body = typeof init?.body === "string" ? JSON.parse(init.body) : null;
    calls.push({ method, url, body, headers: (init?.headers ?? {}) as Record<string, string> });
    const r = routes[`${method} ${url}`] ?? {
      status: 404,
      body: {
        type: "about:blank",
        title: "Not found",
        status: 404,
        code: "api.not-found",
        detail: "",
      },
    };
    return new Response(r.body === undefined ? null : JSON.stringify(r.body), {
      status: r.status,
      headers: { "Content-Type": "application/json" },
    });
  };
  return { impl, calls };
}

/** An analysis with two findings (ADR-0034): an open R1 difference and a confirmed SF-03. */
export function analysisWithFindings(over: Partial<AnalysisDetail> = {}): AnalysisDetail {
  const base = analysisDetail();
  const erik = { actor_id: ENGINEER.user.actor_id, display_name: "Erik Engineer" };
  return analysisDetail({
    summary: { ...base.summary, status: "draft" },
    actions: {
      ...base.actions,
      submit: { allowed: false, reason: "disposition.missing" },
      disposition: { allowed: true, reason: null },
      comment: { allowed: true, reason: null },
    },
    findings: [
      {
        id: `f-${"a1".repeat(32)}`,
        source: "reconciliation",
        kind: "R1",
        subject: "FB_Ghost",
        text: "listed as changed by the vendor compare; LogicProof sees no change",
        candidates: ["The export is incomplete.", "The block is generated by the system."],
        blocking: true,
        allowed: ["not-relevant", "product-defect"],
        justification_required: ["not-relevant", "product-defect"],
        disposition: null,
        comments: [
          {
            by: erik,
            at: "2026-12-16T09:40:00Z",
            text: "Line one <b>not bold</b>\nline two @rita",
            mentions: [{ actor_id: "person-2", display_name: "Rita Reviewer" }],
            audit_seq: 12,
          },
        ],
      },
      {
        id: `f-${"b2".repeat(32)}`,
        source: "verdict",
        kind: "affected",
        subject: "SF-03",
        text: "Function SF-03: reason for SF-03",
        candidates: [],
        blocking: true,
        allowed: ["confirmed", "not-relevant", "product-defect"],
        justification_required: ["not-relevant", "product-defect"],
        disposition: {
          kind: "confirmed",
          justification: "",
          by: erik,
          role: "author",
          at: "2026-12-16T09:45:00Z",
          audit_seq: 13,
        },
        comments: [],
      },
    ],
    findings_status: {
      total: 2,
      blocking: 2,
      dispositioned: 1,
      open_blocking: [`f-${"a1".repeat(32)}`],
      dispositions_sha256: "5".repeat(64),
    },
    ...over,
  });
}

/** The press edit's RC-03 rule finding (`"SafeData".release`), as the server lists it. */
export const RC03 = `f-${"c3".repeat(32)}`;

/**
 * An analysis with the two findings above plus an open rule finding (ADR-0038), and the rule
 * report: RC-01 not checked, RC-02 and RC-03 checked, RC-04 partly checked.
 */
export function analysisWithRuleFinding(over: Partial<AnalysisDetail> = {}): AnalysisDetail {
  const base = analysisWithFindings();
  return analysisWithFindings({
    result: {
      ...base.result,
      impact: {
        ...base.result.impact,
        rules: {
          schema: "logicproof.rules/1",
          rule_set: {
            id: "logicproof.safety-rules",
            version: "2026.1",
            content_hash: "a9d3febc910547bcb573793fec6d969e9188b781b85bc6afa58bdafe7c70613a",
          },
          rules: [
            {
              id: "RC-01",
              version: 1,
              name: "external-write-on-safety-path",
              status: "not-checked",
              reason: "no writability facts: give external_access in the hints file",
              not_checked: ['"HMI".bypass'],
            },
            {
              id: "RC-02",
              version: 1,
              name: "bypass-written-in-standard-code",
              status: "checked",
              reason: "",
              not_checked: [],
            },
            {
              id: "RC-03",
              version: 1,
              name: "safety-data-written-by-standard-code",
              status: "checked",
              reason: "",
              not_checked: [],
            },
            {
              id: "RC-04",
              version: 1,
              name: "timer-preset-change-on-safety-path",
              status: "partial",
              reason: "a timer change has no node in the graph",
              not_checked: ["T_Guard.PT"],
            },
          ],
          findings: [
            {
              id: "RF-7c851d3e81238956",
              source: "rule",
              rule: "RC-03",
              rule_version: 1,
              severity: "high",
              blocking: true,
              location: '"SafeData".release',
              op: { unit: "dev:cpu0/unit:::Line", unit_name: "Line", network: 0, op: 3 },
              source_refs: ["blocks/Line.scl:11:2"],
              path: { hops: ['"SafeData".release', "--D--> Op F_Main n1/op0"], widened: false },
              evidence: { written: "F-DB member (ProgrammingLanguage F_DB)" },
              message:
                '"SafeData".release is written by standard code (Line), outside the safety program',
            },
          ],
          summary: { findings: 1, blocking: 1, rules_not_fully_checked: 2 },
        },
      },
    },
    findings: [
      ...(base.findings ?? []),
      {
        id: RC03,
        source: "rule",
        kind: "RC-03",
        subject: '"SafeData".release',
        text: '"SafeData".release is written by standard code (Line), outside the safety program',
        candidates: [],
        blocking: true,
        allowed: ["confirmed", "not-relevant", "product-defect"],
        justification_required: ["confirmed", "not-relevant", "product-defect"],
        disposition: null,
        comments: [],
        rule_finding_id: "RF-7c851d3e81238956",
      },
    ],
    findings_status: {
      total: 3,
      blocking: 3,
      dispositioned: 1,
      open_blocking: [`f-${"a1".repeat(32)}`, RC03],
      dispositions_sha256: "5".repeat(64),
    },
    rule_set: {
      id: "logicproof.safety-rules",
      version: "2026.1",
      content_hash: "a9d3febc910547bcb573793fec6d969e9188b781b85bc6afa58bdafe7c70613a",
      current: true,
    },
    policy: { ...base.policy, version: 2, approver_may_disposition: false },
    ...over,
  });
}
