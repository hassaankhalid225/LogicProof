// Same-origin JSON client for /api/v1. No third-party hosts, no telemetry (NFR-030).
import type {
  AnalysisDetail,
  AnalysisJob,
  ChangePassword,
  CreateAnalysis,
  CreateSsoAccount,
  CreateUser,
  Dashboard,
  DecisionRequest,
  DispositionRequest,
  KeyInfo,
  LinkedIdentities,
  LogoutInfo,
  NotificationList,
  ProjectDetail,
  ProjectSummary,
  ReauthStatus,
  Role,
  SessionInfo,
  SsoInfo,
  SsoRequestInfo,
  UpdateUser,
  UserInfo,
} from "./types";

/** An API error: the stable `code` selects the Fluent message `error-<code>`. */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly violations: readonly string[];
  /** For `disposition.missing`: ids of the blocking findings without a disposition. */
  readonly findings: readonly string[];

  constructor(
    status: number,
    code: string,
    violations: readonly string[],
    detail: string,
    findings: readonly string[] = [],
  ) {
    super(detail || code);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.violations = violations;
    this.findings = findings;
  }
}

let csrfToken = "";
let lastRequestAt = Date.now();

/**
 * Time (ms since the epoch) of the last request the server answered without 401. The server
 * resets a session's idle timer on every request (lp-auth `IDLE_TIMEOUT_SECS`), so this is
 * when the idle period started as far as the page can tell.
 */
export function lastActivity(): number {
  return lastRequestAt;
}

/** Window event fired when the server answers 401 (no or expired session). */
export const UNAUTHORIZED_EVENT = "lp:unauthorized";

/** Sets the CSRF token sent with every state-changing request (from the session). */
export function setCsrfToken(token: string): void {
  csrfToken = token;
}

type Method = "GET" | "POST" | "PUT" | "DELETE";

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null;
}

/** One same-origin JSON request (also used by `releases.ts`). */
export async function request<T>(method: Method, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = { Accept: "application/json" };
  if (body !== undefined) headers["Content-Type"] = "application/json";
  if (method !== "GET") headers["X-CSRF-Token"] = csrfToken;
  let res: Response;
  try {
    res = await fetch(path, {
      method,
      headers,
      credentials: "same-origin",
      body: body === undefined ? null : JSON.stringify(body),
    });
  } catch {
    throw new ApiError(0, "network.unreachable", [], "");
  }
  if (res.status !== 401) lastRequestAt = Date.now();
  if (res.status === 204) return undefined as T;
  const text = await res.text();
  let data: unknown = null;
  if (text !== "") {
    try {
      data = JSON.parse(text);
    } catch {
      data = null;
    }
  }
  if (!res.ok) {
    const code = isRecord(data) && typeof data.code === "string" ? data.code : "server.internal";
    const violations =
      isRecord(data) && Array.isArray(data.violations)
        ? data.violations.filter((v): v is string => typeof v === "string")
        : [];
    const detail = isRecord(data) && typeof data.detail === "string" ? data.detail : "";
    const findings =
      isRecord(data) && Array.isArray(data.findings)
        ? data.findings.filter((v): v is string => typeof v === "string")
        : [];
    // An expired or missing session sends the user back to the login screen.
    if (res.status === 401) window.dispatchEvent(new Event(UNAUTHORIZED_EVENT));
    throw new ApiError(res.status, code, violations, detail, findings);
  }
  return data as T;
}

const base = "/api/v1";
const enc = encodeURIComponent;

/**
 * Where a single sign-on starts (a top-level navigation, not a fetch: the browser goes to the
 * identity provider and comes back to `/api/v1/sso/callback`).
 */
export function ssoStartUrl(purpose: "login" | "link" | "reauth"): string {
  return purpose === "login" ? `${base}/sso/login` : `${base}/sso/login?purpose=${purpose}`;
}

export const api = {
  session: () => request<SessionInfo>("GET", `${base}/session`),
  login: (username: string, password: string) =>
    request<SessionInfo>("POST", `${base}/session`, { username, password }),
  /** `undefined` (204), or the identity provider's logout URL for a single sign-on session. */
  logout: () => request<LogoutInfo | undefined>("DELETE", `${base}/session`),
  /** Whether single sign-on is configured, and the provider's name (no session needed). */
  ssoInfo: () => request<SsoInfo>("GET", `${base}/sso`),
  /** Whether this single sign-on session holds a fresh sign-in at the provider. */
  reauthStatus: () => request<ReauthStatus>("GET", `${base}/session/reauth`),
  ssoRequests: () => request<SsoRequestInfo[]>("GET", `${base}/sso/requests`),
  createSsoAccount: (id: string, body: CreateSsoAccount) =>
    request<UserInfo>("POST", `${base}/sso/requests/${enc(id)}/account`, body),
  dismissSsoRequest: (id: string) => request<void>("DELETE", `${base}/sso/requests/${enc(id)}`),
  unlinkSso: (username: string) => request<void>("DELETE", `${base}/users/${enc(username)}/sso`),
  /** The identities linked to the signed-in account (ADR-0056). */
  ownSsoLinks: () => request<LinkedIdentities>("GET", `${base}/session/sso`),
  /** The password as proof before a link starts; then navigate to `ssoStartUrl("link")`. */
  proveForSsoLink: (password: string) =>
    request<void>("POST", `${base}/session/sso/link`, { password }),
  /** Removes the signed-in account's own link. */
  unlinkOwnSso: () => request<void>("DELETE", `${base}/session/sso`),
  projects: () => request<ProjectSummary[]>("GET", `${base}/projects`),
  /** `input_folder`: the folder under the input root the project reads from (empty: the root). */
  createProject: (name: string, input_folder = "") =>
    request<ProjectSummary>(
      "POST",
      `${base}/projects`,
      input_folder.trim() === "" ? { name } : { name, input_folder: input_folder.trim() },
    ),
  project: (pid: string) => request<ProjectDetail>("GET", `${base}/projects/${enc(pid)}`),
  /** Starts an analysis job (202); poll it with `job`. */
  createAnalysis: (pid: string, body: CreateAnalysis) =>
    request<AnalysisJob>("POST", `${base}/projects/${enc(pid)}/analyses`, body),
  job: (pid: string, jid: string) =>
    request<AnalysisJob>("GET", `${base}/projects/${enc(pid)}/jobs/${enc(jid)}`),
  analysis: (pid: string, aid: string) =>
    request<AnalysisDetail>("GET", `${base}/projects/${enc(pid)}/analyses/${enc(aid)}`),
  decide: (pid: string, aid: string, body: DecisionRequest) =>
    request<AnalysisDetail>(
      "POST",
      `${base}/projects/${enc(pid)}/analyses/${enc(aid)}/decisions`,
      body,
    ),
  /** Records or changes a finding's disposition (ADR-0034); answers the updated analysis. */
  dispose: (pid: string, aid: string, fid: string, body: DispositionRequest) =>
    request<AnalysisDetail>(
      "PUT",
      `${base}/projects/${enc(pid)}/analyses/${enc(aid)}/findings/${enc(fid)}/disposition`,
      body,
    ),
  /** Adds a plain-text comment to a finding (FR-056); answers the updated analysis. */
  comment: (pid: string, aid: string, fid: string, text: string) =>
    request<AnalysisDetail>(
      "POST",
      `${base}/projects/${enc(pid)}/analyses/${enc(aid)}/findings/${enc(fid)}/comments`,
      { text },
    ),
  notifications: () => request<NotificationList>("GET", `${base}/notifications`),
  markNotificationsRead: (body: { ids?: number[]; all?: boolean }) =>
    request<NotificationList>("POST", `${base}/notifications/read`, body),
  dashboard: () => request<Dashboard>("GET", `${base}/dashboard`),
  users: () => request<UserInfo[]>("GET", `${base}/users`),
  createUser: (body: CreateUser) => request<UserInfo>("POST", `${base}/users`, body),
  /** Disable or enable an account, grant or revoke the admin flag (not your own account). */
  updateUser: (username: string, body: UpdateUser) =>
    request<UserInfo>("PUT", `${base}/users/${enc(username)}`, body),
  /** Admin password reset for another account. */
  resetPassword: (username: string, password: string) =>
    request<void>("PUT", `${base}/users/${enc(username)}/password`, { password }),
  /** The signed-in user changes their own password. */
  changePassword: (body: ChangePassword) => request<void>("PUT", `${base}/session/password`, body),
  setMemberRoles: (pid: string, username: string, roles: Role[]) =>
    request<void>("PUT", `${base}/projects/${enc(pid)}/members/${enc(username)}`, { roles }),
  serverKey: () => request<KeyInfo>("GET", `${base}/keys/server`),
};

/** Download URLs (plain links: the browser sends the session cookie; GET needs no CSRF). */
export const downloads = {
  record: (pid: string, aid: string) => `${base}/projects/${enc(pid)}/analyses/${enc(aid)}/record`,
  approval: (pid: string, aid: string) =>
    `${base}/projects/${enc(pid)}/analyses/${enc(aid)}/approval`,
  result: (pid: string, aid: string) => `${base}/projects/${enc(pid)}/analyses/${enc(aid)}/result`,
  publicKey: () => `${base}/keys/server.pem`,
  /** The audit log as JSON Lines, optionally one action only (Q-34-4: `product-defect`). */
  auditExport: (action?: string) =>
    `${base}/audit/export${action === undefined ? "" : `?action=${encodeURIComponent(action)}`}`,
};
