// LogicProof static demo: serves the captured lp-server responses (demo-data.js) in place of
// the server. Loaded as a classic script before the app bundle. No network access: every
// `/api/` request is answered here from memory; nothing is stored between page loads.
// The demo state: the signed-in demo user and the workflow status of each analysis. Send to
// review and approval move an analysis along the transitions captured from the real server;
// the lists (project, projects, dashboard) are patched to match. Anything else that would
// change data answers `demo.not-simulated` and shows a note.
(() => {
  "use strict";
  const D = window.__LP_DEMO__;
  if (D === undefined) return;

  const API = "/api/v1";
  const key = (pid, aid) => `${pid}/${aid}`;
  const state = { user: D.start.user, status: {} };
  for (const a of D.analyses) state.status[key(a.pid, a.aid)] = a.status;

  // Start on a sensible page: a reload begins at index.html without a route.
  if (location.hash === "" || location.hash === "#" || location.hash === "#/") {
    history.replaceState(null, "", D.start.hash);
  }

  // ---------------------------------------------------------------- texts (EN, DE)

  const TEXT = {
    en: {
      banner:
        "Demo with synthetic data. No server: actions are simulated in your browser. " +
        "LogicProof flags and explains; a person reviews the evidence.",
      accounts:
        "Demo accounts: reviewer (Demo Reviewer), author (Demo Author), admin (Demo Admin); " +
        "any password.",
      region: "Demo notice",
      download: "Downloads are disabled in the demo.",
      "not-simulated":
        "This action is not simulated in the demo. It needs the on-premises LogicProof server.",
      approve:
        "Simulated approval: the signed record shown was created when the demo was built, " +
        "with a prepared reason.",
      submit: "Simulated: the analysis is now in review. Sign in as reviewer to approve it.",
      password: "Simulated: the demo stores no password.",
    },
    de: {
      banner:
        "Demo mit synthetischen Daten. Kein Server: Aktionen werden in Ihrem Browser simuliert. " +
        "LogicProof markiert und erklärt; ein Mensch prüft die Nachweise.",
      accounts:
        "Demo-Konten: reviewer (Demo Reviewer), author (Demo Author), admin (Demo Admin); " +
        "beliebiges Passwort.",
      region: "Hinweis zur Demo",
      download: "Downloads sind in der Demo deaktiviert.",
      "not-simulated":
        "Diese Aktion wird in der Demo nicht simuliert. Sie braucht den LogicProof-Server vor Ort.",
      approve:
        "Simulierte Freigabe: Der angezeigte signierte Nachweis wurde beim Erstellen der Demo " +
        "mit einer vorbereiteten Begründung erzeugt.",
      submit:
        "Simuliert: Die Analyse ist jetzt in Prüfung. Melden Sie sich als reviewer an, um sie " +
        "freizugeben.",
      password: "Simuliert: Die Demo speichert kein Passwort.",
    },
  };
  const lang = () => (document.documentElement.lang === "de" ? "de" : "en");
  const text = (id) => TEXT[lang()][id];

  // ---------------------------------------------------------------- banner and notes

  let bar = null;
  // Transient notes show in a fixed toast, so they are seen wherever the page is scrolled.
  let toast = null;
  let noteId = null;
  let noteTimer = 0;

  function render() {
    if (bar === null) return;
    bar.setAttribute("aria-label", text("region"));
    bar.querySelector(".lpdemo-bar__text").textContent = text("banner");
    bar.querySelector(".lpdemo-bar__accounts").textContent = text("accounts");
    toast.textContent = noteId === null ? "" : text(noteId);
  }

  function note(id) {
    noteId = id;
    render();
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => {
      noteId = null;
      render();
    }, 12000);
  }

  function mount() {
    bar = document.createElement("div");
    bar.className = "lpdemo-bar";
    bar.setAttribute("role", "region");
    for (const cls of ["lpdemo-bar__text", "lpdemo-bar__accounts"]) {
      const p = document.createElement("p");
      p.className = cls;
      bar.appendChild(p);
    }
    toast = document.createElement("p");
    toast.className = "lpdemo-toast";
    toast.setAttribute("role", "status");
    document.body.insertBefore(bar, document.body.firstChild);
    document.body.appendChild(toast);
    render();
    // Follow the app's language switch (it sets <html lang>).
    new MutationObserver(render).observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["lang"],
    });
  }
  if (document.body !== null) mount();
  else document.addEventListener("DOMContentLoaded", mount);

  // Downloads (record, approval statement, result, public key) are plain links to the API.
  document.addEventListener(
    "click",
    (e) => {
      const a = e.target instanceof Element ? e.target.closest("a") : null;
      if (a === null) return;
      const href = a.getAttribute("href") ?? "";
      if (a.hasAttribute("download") || href.includes("/api/")) {
        e.preventDefault();
        note("download");
      }
    },
    true,
  );

  // ---------------------------------------------------------------- responses

  const clone = (v) => (v === null || v === undefined ? v : JSON.parse(JSON.stringify(v)));

  function respond(status, body) {
    if (status === 204 || body === null || body === undefined) {
      return new Response(null, { status });
    }
    const type = status >= 400 ? "application/problem+json" : "application/json";
    return new Response(JSON.stringify(body), { status, headers: { "Content-Type": type } });
  }

  function problem(status, code, detail, violations) {
    return respond(status, {
      type: `https://logicproof.invalid/problems/${code}`,
      title: status === 401 ? "Unauthorized" : status === 403 ? "Forbidden" : "Error",
      status,
      code,
      detail,
      violations: violations ?? [],
    });
  }

  const captured = (r) => respond(r.status, clone(r.body));

  function notSimulated() {
    note("not-simulated");
    return problem(501, "demo.not-simulated", "not simulated in the static demo");
  }

  // ---------------------------------------------------------------- state-dependent views

  function detailRecord(user, pid, aid) {
    const k = key(pid, aid);
    return D.details[user]?.[k]?.[state.status[k]] ?? null;
  }

  function freshSummary(user, s) {
    const k = key(s.project_id, s.id);
    const now = state.status[k];
    if (now === undefined || now === s.status) return s;
    const r = detailRecord(user, s.project_id, s.id);
    return r !== null && r.status === 200 ? r.body.summary : { ...s, status: now };
  }

  function projectAnalyses(pid) {
    return D.analyses.filter((a) => a.pid === pid).sort((x, y) => (x.aid < y.aid ? -1 : 1));
  }

  function patchProject(user, body) {
    if (Array.isArray(body.analyses)) body.analyses = body.analyses.map((s) => freshSummary(user, s));
    return body;
  }

  function patchProjects(body) {
    for (const p of body) {
      p.in_review = projectAnalyses(p.id).filter(
        (a) => state.status[key(a.pid, a.aid)] === "in-review",
      ).length;
    }
    return body;
  }

  function patchDashboard(user, body) {
    for (const p of body.projects) {
      const list = projectAnalyses(p.id);
      const counts = { draft: 0, in_review: 0, approved: 0, rejected: 0, needs_analysis: 0 };
      for (const a of list) counts[state.status[key(a.pid, a.aid)].replace("-", "_")] += 1;
      p.status_counts = counts;
      if (!p.can_read) continue;
      p.waiting_for_me = list
        .filter((a) => state.status[key(a.pid, a.aid)] === "in-review")
        .map((a) => detailRecord(user, a.pid, a.aid))
        .filter((r) => {
          const act = r?.status === 200 ? r.body.actions : null;
          return act !== null && (act.approve.allowed || act.reject.allowed);
        })
        .map((r) => r.body.summary);
      p.recent_flags = p.recent_flags.map((f) => ({ ...f, analysis: freshSummary(user, f.analysis) }));
    }
    return body;
  }

  // ---------------------------------------------------------------- state changes

  function refusalStatus(code) {
    if (code === "workflow.status") return 409;
    if (code.startsWith("four-eyes") || code.startsWith("rbac") || code.startsWith("reauth")) {
      return 403;
    }
    return 422;
  }

  function decide(user, pid, aid, body) {
    const action = body.action;
    const r = detailRecord(user, pid, aid);
    if (r === null || r.status !== 200) return r === null ? problem(404, "analysis.not-found", "") : captured(r);
    const allowed = r.body.actions[String(action).replace("-", "_")];
    if (allowed === undefined) return problem(422, "input.missing", "unknown action");
    if (!allowed.allowed) {
      const code = allowed.reason ?? "workflow.status";
      return problem(refusalStatus(code), code, "refused by the workflow rules", [code]);
    }
    if (action === "approve") {
      const missing = [];
      if (String(body.reason ?? "").trim().length < r.body.policy.min_reason_chars) {
        missing.push("reason.too-short");
      }
      if (body.statement_confirmed !== true) missing.push("statement.unconfirmed");
      if (String(body.password ?? "") === "") missing.push("reauth.missing");
      if (missing.length > 0) return problem(422, missing[0], "", missing);
    }
    const k = key(pid, aid);
    const t = D.transitions.find(
      (x) =>
        x.user === user && x.pid === pid && x.aid === aid && x.action === action &&
        x.from === state.status[k],
    );
    if (t === undefined) return notSimulated();
    state.status[k] = t.to;
    if (action === "approve" || action === "submit") note(action);
    return captured(t.response);
  }

  // ---------------------------------------------------------------- router

  async function handle(method, path, body) {
    const user = state.user;
    if (path === `${API}/session`) {
      if (method === "GET") return user === null ? captured(D.anonymous_session) : respond(200, clone(D.users[user]));
      if (method === "POST") {
        const name = String(body?.username ?? "").trim().toLowerCase();
        if (name === "" || String(body?.password ?? "") === "") {
          return problem(422, "login.missing", "");
        }
        if (D.users[name] === undefined) return problem(401, "auth.invalid", "");
        state.user = name;
        return respond(200, clone(D.users[name]));
      }
      if (method === "DELETE") {
        state.user = null;
        return respond(204, null);
      }
    }
    if (user === null) return problem(401, "auth.required", "");

    const decision = path.match(/^\/api\/v1\/projects\/([^/]+)\/analyses\/([^/]+)\/decisions$/);
    if (decision !== null && method === "POST") {
      return decide(user, decodeURIComponent(decision[1]), decodeURIComponent(decision[2]), body ?? {});
    }
    if (path === `${API}/session/password` && method === "PUT") {
      if (String(body?.current_password ?? "") === "") return problem(422, "input.missing", "");
      if (String(body?.new_password ?? "").length < 12) return problem(422, "input.password", "");
      note("password");
      return respond(204, null);
    }
    if (method !== "GET") return notSimulated();

    if (/\/(record|approval|result)$|\/keys\/server\.pem$/.test(path)) {
      note("download");
      return problem(501, "demo.not-simulated", "downloads are disabled in the demo");
    }
    const analysis = path.match(/^\/api\/v1\/projects\/([^/]+)\/analyses\/([^/]+)$/);
    if (analysis !== null) {
      const r = detailRecord(user, decodeURIComponent(analysis[1]), decodeURIComponent(analysis[2]));
      return r === null ? problem(404, "analysis.not-found", "") : captured(r);
    }
    const r = D.get[user]?.[path];
    if (r === undefined) {
      if (/^\/api\/v1\/projects\/[^/]+$/.test(path)) return problem(404, "project.not-found", "");
      return problem(404, "api.not-found", "no such API resource in the demo");
    }
    if (r.status !== 200) return captured(r);
    const b = clone(r.body);
    if (/^\/api\/v1\/projects\/[^/]+$/.test(path)) return respond(200, patchProject(user, b));
    if (path === `${API}/projects`) return respond(200, patchProjects(b));
    if (path === `${API}/dashboard`) return respond(200, patchDashboard(user, b));
    return respond(200, b);
  }

  const realFetch = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const raw = typeof input === "string" ? input : input instanceof Request ? input.url : String(input);
    const at = raw.indexOf("/api/");
    if (at === -1) return realFetch(input, init);
    const path = new URL(raw.slice(at), "https://demo.invalid").pathname;
    const method = String(init?.method ?? "GET").toUpperCase();
    let body = null;
    if (typeof init?.body === "string" && init.body !== "") {
      try {
        body = JSON.parse(init.body);
      } catch {
        return problem(400, "input.missing", "");
      }
    }
    // A short pause so loading states and focus moves behave as with a server.
    await new Promise((r) => setTimeout(r, 60));
    return handle(method, path, body);
  };
})();
