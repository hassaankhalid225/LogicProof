// Hash-based routes: the server needs no per-route configuration and no history fallback.
import { useEffect, useState } from "react";

export type Route =
  | { name: "dashboard" }
  | { name: "projects" }
  | { name: "users" }
  | { name: "account" }
  | { name: "settings" }
  | { name: "help" }
  | { name: "project"; pid: string }
  | { name: "analysis"; pid: string; aid: string }
  | { name: "changes"; pid: string; aid: string }
  | { name: "trace"; pid: string; aid: string; sf: string }
  | { name: "releases"; pid: string }
  | { name: "serial"; pid: string; serial: string }
  | { name: "not-found" };

const ID = /^[A-Za-z0-9-]{1,32}$/;
/** Safety-function ids of the register (lp-safety). */
const SF_ID = /^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/;
/** A serial number as lp-pack accepts it (`serials::serial_ok`). */
const SERIAL = /^[A-Za-z0-9._/-]{1,64}$/;

function decodeSerial(raw: string): string | null {
  try {
    const s = decodeURIComponent(raw);
    return SERIAL.test(s) ? s : null;
  } catch {
    return null;
  }
}

/** Parses `#/projects/P-0001/analyses/CA-0001` and friends; the home page is the dashboard. */
export function parseHash(hash: string): Route {
  const parts = hash.replace(/^#\/?/, "").split("/").filter(Boolean);
  if (parts.length === 0) return { name: "dashboard" };
  const [a, pid, b, aid, c, sf] = parts;
  if (a === "dashboard" && parts.length === 1) return { name: "dashboard" };
  if (a === "admin" && pid === "users" && parts.length === 2) return { name: "users" };
  if (a === "account" && parts.length === 1) return { name: "account" };
  if (a === "settings" && parts.length === 1) return { name: "settings" };
  if (a === "help" && parts.length === 1) return { name: "help" };
  if (a !== "projects") return { name: "not-found" };
  if (pid === undefined) return { name: "projects" };
  if (!ID.test(pid)) return { name: "not-found" };
  if (b === undefined && parts.length === 2) return { name: "project", pid };
  if (b === "releases" && parts.length === 3) return { name: "releases", pid };
  if (b === "serials" && aid !== undefined && parts.length === 4) {
    const serial = decodeSerial(aid);
    if (serial !== null) return { name: "serial", pid, serial };
  }
  if (b === "analyses" && aid !== undefined && ID.test(aid) && parts.length === 4) {
    return { name: "analysis", pid, aid };
  }
  if (b === "analyses" && aid !== undefined && ID.test(aid) && parts[4] === "changes") {
    if (parts.length === 5) return { name: "changes", pid, aid };
  }
  if (b === "analyses" && aid !== undefined && ID.test(aid) && c === "trace" && sf !== undefined) {
    if (SF_ID.test(sf) && parts.length === 6) return { name: "trace", pid, aid, sf };
  }
  return { name: "not-found" };
}

/** The hash link of a route. */
export function href(route: Route): string {
  switch (route.name) {
    case "dashboard":
      return "#/dashboard";
    case "projects":
      return "#/projects";
    case "users":
      return "#/admin/users";
    case "account":
      return "#/account";
    case "settings":
      return "#/settings";
    case "help":
      return "#/help";
    case "project":
      return `#/projects/${route.pid}`;
    case "analysis":
      return `#/projects/${route.pid}/analyses/${route.aid}`;
    case "changes":
      return `#/projects/${route.pid}/analyses/${route.aid}/changes`;
    case "trace":
      return `#/projects/${route.pid}/analyses/${route.aid}/trace/${route.sf}`;
    case "releases":
      return `#/projects/${route.pid}/releases`;
    case "serial":
      return `#/projects/${route.pid}/serials/${encodeURIComponent(route.serial)}`;
    default:
      return "#/dashboard";
  }
}

/** The current route; updates on `hashchange`. */
export function useRoute(): Route {
  const [route, setRoute] = useState<Route>(() => parseHash(window.location.hash));
  useEffect(() => {
    const onChange = () => setRoute(parseHash(window.location.hash));
    window.addEventListener("hashchange", onChange);
    return () => window.removeEventListener("hashchange", onChange);
  }, []);
  return route;
}

export function navigate(route: Route): void {
  window.location.hash = href(route);
}
