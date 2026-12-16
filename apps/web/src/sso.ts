// Single sign-on state shared by the pages (ADR-0041): how this session signed in and the
// identity provider's name (null when single sign-on is not configured on the server).
import { createContext, useContext } from "react";
import type { AuthMethod } from "./api/types";

export interface SsoState {
  authMethod: AuthMethod;
  /** Display name of the identity provider; null: single sign-on is not configured. */
  provider: string | null;
}

export const SsoContext = createContext<SsoState>({ authMethod: "password", provider: null });

export function useSso(): SsoState {
  return useContext(SsoContext);
}

/** The result of a round trip to the identity provider, as the server put it in the URL. */
export type SsoNotice =
  | { kind: "success"; code: "linked" | "reauth-ok" }
  | { kind: "danger"; code: string; reauth: boolean };

const CODE = /^[a-z][a-z.-]{0,63}$/;

/**
 * Reads `?sso=…` or `?sso_error=…[&sso_purpose=reauth]` from the address and removes the query
 * (keeping the hash route), so a reload or a shared link does not show the notice again.
 * Only known shapes are accepted; anything else is ignored.
 */
export function takeSsoNotice(
  loc: Pick<Location, "search" | "pathname" | "hash"> = window.location,
  hist: Pick<History, "replaceState"> = window.history,
): SsoNotice | null {
  if (loc.search === "") return null;
  const q = new URLSearchParams(loc.search);
  const ok = q.get("sso");
  const err = q.get("sso_error");
  let notice: SsoNotice | null = null;
  if (ok === "linked" || ok === "reauth-ok") {
    notice = { kind: "success", code: ok };
  } else if (err !== null && CODE.test(err) && err.startsWith("sso.")) {
    notice = { kind: "danger", code: err, reauth: q.get("sso_purpose") === "reauth" };
  }
  if (q.has("sso") || q.has("sso_error")) {
    hist.replaceState(null, "", `${loc.pathname}${loc.hash}`);
  }
  return notice;
}
