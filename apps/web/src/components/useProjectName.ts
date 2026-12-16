import { useEffect, useState } from "react";
import { api } from "../api/client";

/**
 * The project's name for breadcrumbs on pages whose own data does not carry it. Falls back to
 * the project id while loading or when the project cannot be read; never blocks the page.
 */
export function useProjectName(pid: string): string {
  const [name, setName] = useState(pid);
  useEffect(() => {
    let live = true;
    setName(pid);
    api
      .project(pid)
      .then((p) => {
        if (live) setName(p.name);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [pid]);
  return name;
}
