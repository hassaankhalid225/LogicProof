// Hash-based routes: the server needs no per-route configuration and no history fallback.
import { useEffect, useState } from "react";

export type Route =
  | { name: "projects" }
  | { name: "project"; pid: string }
  | { name: "analysis"; pid: string; aid: string }
  | { name: "not-found" };

const ID = /^[A-Za-z0-9-]{1,32}$/;

/** Parses `#/projects/P-0001/analyses/CA-0001` and friends. */
export function parseHash(hash: string): Route {
  const parts = hash.replace(/^#\/?/, "").split("/").filter(Boolean);
  if (parts.length === 0) return { name: "projects" };
  const [a, pid, b, aid] = parts;
  if (a !== "projects") return { name: "not-found" };
  if (pid === undefined) return { name: "projects" };
  if (!ID.test(pid)) return { name: "not-found" };
  if (b === undefined && parts.length === 2) return { name: "project", pid };
  if (b === "analyses" && aid !== undefined && ID.test(aid) && parts.length === 4) {
    return { name: "analysis", pid, aid };
  }
  return { name: "not-found" };
}

/** The hash link of a route. */
export function href(route: Route): string {
  switch (route.name) {
    case "projects":
      return "#/projects";
    case "project":
      return `#/projects/${route.pid}`;
    case "analysis":
      return `#/projects/${route.pid}/analyses/${route.aid}`;
    default:
      return "#/projects";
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
