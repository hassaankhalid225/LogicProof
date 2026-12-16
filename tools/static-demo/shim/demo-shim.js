// LogicProof static demo: serves the captured lp-server responses (demo-data.js) in place of
// the server. Loaded as a classic script before the app bundle. No network access: every
// `/api/` request is answered here from memory; nothing is stored between page loads.
//
// The demo state: the signed-in demo user, the captured state ("variant") of each analysis
// and which notifications were marked read. A write the capture recorded (send to review,
// approve, a comment, a disposition change) moves an analysis to the variant captured after
// that write on the real server, and the shim answers with the captured response; the lists
// (project, projects, dashboard, releases) are patched to match. The shim computes no hash and
// signs nothing: every hash and signature shown comes from the capture. Anything else that
// would change data answers `demo.not-simulated` and shows a note.
//
// Download links open the file the server produced during the capture in a viewer dialog
// (a same-origin static file in `files/`, in a sandboxed frame) instead of downloading it.
(() => {
  "use strict";
  const D = window.__LP_DEMO__;
  if (D === undefined) return;

  const API = "/api/v1";
  const key = (pid, aid) => `${pid}/${aid}`;
  const state = { user: D.start.user, variant: {}, read: {} };
  const startVariant = {};
  for (const a of D.analyses) {
    state.variant[key(a.pid, a.aid)] = a.variant;
    startVariant[key(a.pid, a.aid)] = a.variant;
  }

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
        "Demo accounts: reviewer (Demo Reviewer), author (Demo Author), release (Demo Release " +
        "Manager), admin (Demo Admin); any password.",
      region: "Demo notice",
      download: "Downloads are disabled in the demo.",
      "download-state": "This file is not part of the demo for this simulated step.",
      "not-simulated":
        "This action is not simulated in the demo. It needs the on-premises LogicProof server.",
      approve:
        "Simulated approval: the signed record shown was created when the demo was built, " +
        "with a prepared reason.",
      submit: "Simulated: the analysis is now in review. Sign in as reviewer to approve it.",
      comment:
        "Simulated comment: the comment shown was recorded when the demo was built, with a " +
        "prepared text.",
      disposition:
        "Simulated: the disposition shown was recorded when the demo was built, with a " +
        "prepared justification.",
      password: "Simulated: the demo stores no password.",
      pack:
        "The evidence pack is not part of the demo. When the demo was built, pack {pack} was " +
        "downloaded right after the release was created and checked offline with logicproof " +
        "verify-pack: {result}.",
      "viewer-note":
        "Shown here instead of a download: the file the server produced when the demo was " +
        "built (synthetic data).",
      "viewer-sha": "SHA-256 of the file: {sha}",
      "viewer-close": "Close",
    },
    de: {
      banner:
        "Demo mit synthetischen Daten. Kein Server: Aktionen werden in Ihrem Browser simuliert. " +
        "LogicProof markiert und erklärt; ein Mensch prüft die Nachweise.",
      accounts:
        "Demo-Konten: reviewer (Demo Reviewer), author (Demo Author), release (Demo Release " +
        "Manager), admin (Demo Admin); beliebiges Passwort.",
      region: "Hinweis zur Demo",
      download: "Downloads sind in der Demo deaktiviert.",
      "download-state": "Diese Datei ist für diesen simulierten Schritt nicht Teil der Demo.",
      "not-simulated":
        "Diese Aktion wird in der Demo nicht simuliert. Sie braucht den LogicProof-Server vor Ort.",
      approve:
        "Simulierte Freigabe: Der angezeigte signierte Nachweis wurde beim Erstellen der Demo " +
        "mit einer vorbereiteten Begründung erzeugt.",
      submit:
        "Simuliert: Die Analyse ist jetzt in Prüfung. Melden Sie sich als reviewer an, um sie " +
        "freizugeben.",
      comment:
        "Simulierter Kommentar: Der angezeigte Kommentar wurde beim Erstellen der Demo mit " +
        "einem vorbereiteten Text erfasst.",
      disposition:
        "Simuliert: Die angezeigte Bewertung wurde beim Erstellen der Demo mit einer " +
        "vorbereiteten Begründung erfasst.",
      password: "Simuliert: Die Demo speichert kein Passwort.",
      pack:
        "Das Nachweispaket ist nicht Teil der Demo. Beim Erstellen der Demo wurde das Paket " +
        "{pack} direkt nach dem Anlegen des Releases heruntergeladen und offline mit " +
        "logicproof verify-pack geprüft: {result}.",
      "viewer-note":
        "Hier angezeigt statt heruntergeladen: die Datei, die der Server beim Erstellen der " +
        "Demo erzeugt hat (synthetische Daten).",
      "viewer-sha": "SHA-256 der Datei: {sha}",
      "viewer-close": "Schließen",
    },
  };
  const lang = () => (document.documentElement.lang === "de" ? "de" : "en");
  const text = (id, args) =>
    TEXT[lang()][id].replace(/\{(\w+)\}/g, (_, k) => String(args?.[k] ?? ""));

  // ---------------------------------------------------------------- banner and notes

  let bar = null;
  // Transient notes show in a fixed toast, so they are seen wherever the page is scrolled.
  let toast = null;
  let noteState = null;
  let noteTimer = 0;
  let viewer = null;

  function render() {
    if (bar === null) return;
    bar.setAttribute("aria-label", text("region"));
    bar.querySelector(".lpdemo-bar__text").textContent = text("banner");
    bar.querySelector(".lpdemo-bar__accounts").textContent = text("accounts");
    toast.textContent = noteState === null ? "" : text(noteState.id, noteState.args);
    if (viewer !== null) renderViewer();
  }

  function note(id, args) {
    noteState = { id, args };
    render();
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => {
      noteState = null;
      render();
    }, 12000);
  }

  function el(tag, cls, parent) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (parent) parent.appendChild(e);
    return e;
  }

  function mount() {
    bar = el("div", "lpdemo-bar");
    bar.setAttribute("role", "region");
    el("p", "lpdemo-bar__text", bar);
    el("p", "lpdemo-bar__accounts", bar);
    toast = el("p", "lpdemo-toast");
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

  // ---------------------------------------------------------------- file viewer

  // A modal dialog with the captured file in a sandboxed same-origin frame (no scripts in
  // it). Escape and the close button close it; focus returns to the link.
  let viewerFile = null;

  function renderViewer() {
    if (viewerFile === null) return;
    viewer.querySelector(".lpdemo-viewer__title").textContent = viewerFile.name;
    viewer.querySelector(".lpdemo-viewer__note").textContent = text("viewer-note");
    viewer.querySelector(".lpdemo-viewer__sha").textContent = text("viewer-sha", {
      sha: viewerFile.sha256,
    });
    viewer.querySelector(".lpdemo-viewer__close").textContent = text("viewer-close");
  }

  function openViewer(file, opener) {
    if (viewer === null) {
      viewer = el("dialog", "lpdemo-viewer", document.body);
      viewer.setAttribute("aria-labelledby", "lpdemo-viewer-title");
      const head = el("div", "lpdemo-viewer__head", viewer);
      const title = el("h2", "lpdemo-viewer__title", head);
      title.id = "lpdemo-viewer-title";
      const close = el("button", "lpdemo-viewer__close lp-button", head);
      close.type = "button";
      close.addEventListener("click", () => viewer.close());
      el("p", "lpdemo-viewer__note", viewer);
      el("p", "lpdemo-viewer__sha", viewer);
      const frame = el("iframe", "lpdemo-viewer__frame", viewer);
      frame.setAttribute("sandbox", "");
      viewer.addEventListener("close", () => {
        viewer.querySelector("iframe").src = "about:blank";
        viewerFile?.opener?.focus();
        viewerFile = null;
      });
    }
    viewerFile = { ...file, opener };
    renderViewer();
    const frame = viewer.querySelector("iframe");
    frame.title = file.name;
    frame.src = `./${file.file}`;
    viewer.showModal();
    viewer.querySelector(".lpdemo-viewer__close").focus();
  }

  // ---------------------------------------------------------------- captured data

  const clone = (v) => (v === null || v === undefined ? v : JSON.parse(JSON.stringify(v)));

  /** A stored body: large members are stored once in `blobs` and referenced. */
  function body(ref) {
    if (ref === null || ref === undefined) return null;
    const v = clone(D.blobs[ref]);
    if (v !== null && typeof v === "object" && !Array.isArray(v)) {
      for (const [k, x] of Object.entries(v)) {
        if (x !== null && typeof x === "object" && typeof x.$blob === "string") {
          v[k] = clone(D.blobs[x.$blob]);
        }
      }
    }
    return v;
  }

  function respond(status, b) {
    if (status === 204 || b === null || b === undefined) {
      return new Response(null, { status });
    }
    const type = status >= 400 ? "application/problem+json" : "application/json";
    return new Response(JSON.stringify(b), { status, headers: { "Content-Type": type } });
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

  const captured = (r) => respond(r.s, body(r.b));

  function notSimulated() {
    note("not-simulated");
    return problem(501, "demo.not-simulated", "not simulated in the static demo");
  }

  // ---------------------------------------------------------------- state-dependent views

  const statusOf = (k) => D.status[k]?.[state.variant[k]];

  /** The captured record of `sub` (`""`: the detail) of an analysis in its current state. */
  function viewRecord(user, k, sub) {
    const views = D.views[user]?.[k];
    if (views === undefined) return null;
    const r = views[state.variant[k]]?.[sub];
    if (r !== undefined) return r;
    // The traceability graph depends on the analysis result only, not on the workflow.
    if (sub.startsWith("/trace/")) return views[startVariant[k]]?.[sub] ?? null;
    return null;
  }

  function detailBody(user, k) {
    const r = viewRecord(user, k, "");
    return r !== null && r.s === 200 ? body(r.b) : null;
  }

  function freshSummary(user, s) {
    const k = key(s.project_id, s.id);
    if (state.variant[k] === undefined || state.variant[k] === startVariant[k]) return s;
    const d = detailBody(user, k);
    return d !== null ? d.summary : { ...s, status: statusOf(k) };
  }

  function projectAnalyses(pid) {
    return D.analyses.filter((a) => a.pid === pid).sort((x, y) => (x.aid < y.aid ? -1 : 1));
  }

  function patchProject(user, b) {
    if (Array.isArray(b.analyses)) b.analyses = b.analyses.map((s) => freshSummary(user, s));
    return b;
  }

  function patchProjects(b) {
    for (const p of b) {
      p.in_review = projectAnalyses(p.id).filter(
        (a) => statusOf(key(a.pid, a.aid)) === "in-review",
      ).length;
    }
    return b;
  }

  function patchDashboard(user, b) {
    for (const p of b.projects) {
      const list = projectAnalyses(p.id);
      const counts = { draft: 0, in_review: 0, approved: 0, rejected: 0, needs_analysis: 0 };
      for (const a of list) counts[statusOf(key(a.pid, a.aid)).replace("-", "_")] += 1;
      p.status_counts = counts;
      if (!p.can_read) continue;
      p.waiting_for_me = list
        .filter((a) => statusOf(key(a.pid, a.aid)) === "in-review")
        .map((a) => detailBody(user, key(a.pid, a.aid)))
        .filter((d) => d !== null && (d.actions.approve.allowed || d.actions.reject.allowed))
        .map((d) => d.summary);
      p.recent_flags = p.recent_flags.map((f) => ({ ...f, analysis: freshSummary(user, f.analysis) }));
    }
    return b;
  }

  /** Release candidates: a change the visitor approved gets its captured candidate row. */
  function patchReleases(user, pid, b) {
    const fin = D.releases_final[user]?.[pid];
    if (fin === undefined || fin.s !== 200) return b;
    const have = new Set(b.candidates.map((c) => c.analysis_id));
    for (const c of body(fin.b).candidates) {
      if (!have.has(c.analysis_id) && statusOf(key(pid, c.analysis_id)) === "approved") {
        b.candidates.push(c);
      }
    }
    b.candidates.sort((x, y) => (x.analysis_id < y.analysis_id ? -1 : 1));
    return b;
  }

  function patchNotifications(user, b) {
    const read = state.read[user] ?? new Set();
    for (const n of b.items) if (read.has(n.id)) n.read = true;
    b.unread = b.items.filter((n) => !n.read).length;
    return b;
  }

  // ---------------------------------------------------------------- state changes

  function refusalStatus(code) {
    if (code === "workflow.status" || code === "dispositions.changed") return 409;
    if (code.startsWith("four-eyes") || code.startsWith("rbac") || code.startsWith("reauth")) {
      return 403;
    }
    return 422;
  }

  function refuse(code) {
    return problem(refusalStatus(code), code, "refused by the workflow rules", [code]);
  }

  /** Replays the captured write `match` from the current state, if there is one. */
  function replay(user, k, match, noteId) {
    const t = D.transitions.find(
      (x) =>
        x.user === user &&
        x.k === k &&
        x.from === state.variant[k] &&
        Object.entries(match).every(([f, v]) => x[f] === v),
    );
    if (t === undefined) return notSimulated();
    state.variant[k] = t.to;
    note(noteId);
    return captured(t.r);
  }

  function decide(user, k, b) {
    const action = String(b.action ?? "");
    const r = viewRecord(user, k, "");
    if (r === null) return problem(404, "analysis.not-found", "");
    if (r.s !== 200) return captured(r);
    const d = body(r.b);
    const allowed = d.actions[action.replace("-", "_")];
    if (allowed === undefined) return problem(422, "input.missing", "unknown action");
    if (!allowed.allowed) return refuse(allowed.reason ?? "workflow.status");
    if (action === "approve") {
      const missing = [];
      if (String(b.reason ?? "").trim().length < d.policy.min_reason_chars) {
        missing.push("reason.too-short");
      }
      if (b.statement_confirmed !== true) missing.push("statement.unconfirmed");
      if (String(b.password ?? "") === "") missing.push("reauth.missing");
      if (missing.length > 0) return problem(422, missing[0], "", missing);
      const seen = b.dispositions_sha256;
      if (typeof seen === "string" && seen !== d.findings_status?.dispositions_sha256) {
        return refuse("dispositions.changed");
      }
    }
    return replay(user, k, { op: "decision", action }, action === "approve" ? "approve" : "submit");
  }

  function findingOf(user, k, fid) {
    const d = detailBody(user, k);
    if (d === null) return { d: null, f: null };
    return { d, f: (d.findings ?? []).find((f) => f.id === fid) ?? null };
  }

  function dispose(user, k, fid, b) {
    const { d, f } = findingOf(user, k, fid);
    if (f === null) return problem(404, "finding.not-found", "");
    const act = d.actions.disposition;
    if (act !== undefined && !act.allowed) return refuse(act.reason ?? "workflow.status");
    const kind = String(b.kind ?? "");
    const just = String(b.justification ?? "").trim();
    if (!f.allowed.includes(kind)) return refuse("disposition.kind");
    if (just === "" && f.justification_required.includes(kind)) {
      return refuse("justification.missing");
    }
    // The same disposition again: the server changes nothing.
    if (f.disposition?.kind === kind && f.disposition.justification === just) {
      return respond(200, d);
    }
    return replay(user, k, { op: "disposition", finding: fid, kind }, "disposition");
  }

  function comment(user, k, fid, b) {
    const { d, f } = findingOf(user, k, fid);
    if (f === null) return problem(404, "finding.not-found", "");
    const act = d.actions.comment;
    if (act !== undefined && !act.allowed) return refuse(act.reason ?? "rbac.role");
    const t = String(b.text ?? "").trim();
    if (t === "") return refuse("comment.empty");
    if (t.length > 2000) return refuse("comment.invalid");
    return replay(user, k, { op: "comment", finding: fid }, "comment");
  }

  // ---------------------------------------------------------------- downloads

  const ANALYSIS = /^\/api\/v1\/projects\/([^/]+)\/analyses\/([^/]+)(\/.*)?$/;
  const PACK = /^\/api\/v1\/projects\/([^/]+)\/releases\/([^/]+)\/pack$/;

  /** What a download link shows: the viewer with the captured file, or a note. */
  function download(full, opener) {
    const user = state.user;
    if (user === null) return;
    const at = full.indexOf("?");
    const path = decodeURIComponent(at === -1 ? full : full.slice(0, at));
    const query = at === -1 ? "" : full.slice(at);
    const pack = path.match(PACK);
    if (pack !== null) {
      const p = D.packs[key(pack[1], pack[2])];
      if (p === undefined) note("download");
      else note("pack", { pack: p.pack_id, result: p.result });
      return;
    }
    const a = path.match(ANALYSIS);
    let rec;
    if (a !== null) {
      rec = viewRecord(user, key(a[1], a[2]), `${a[3] ?? ""}${query}`);
      if (rec === null) {
        note("download-state");
        return;
      }
    } else {
      rec = D.downloads[user]?.[path + query] ?? null;
    }
    if (rec !== null && typeof rec.file === "string") openViewer(rec, opener);
    else note("download");
  }

  // Downloads (reports, record, approval, result, pack, audit export, public key) are plain
  // links to the API.
  document.addEventListener(
    "click",
    (e) => {
      const a = e.target instanceof Element ? e.target.closest("a") : null;
      if (a === null) return;
      const href = a.getAttribute("href") ?? "";
      if (!href.includes("/api/") && !a.hasAttribute("download")) return;
      e.preventDefault();
      const at = href.indexOf("/api/");
      if (at === -1) note("download");
      else download(href.slice(at), a);
    },
    true,
  );

  // ---------------------------------------------------------------- router

  async function handle(method, path, search, b) {
    const user = state.user;
    if (path === `${API}/session`) {
      if (method === "GET") {
        return user === null ? captured(D.anonymous_session) : captured(D.get[user][path]);
      }
      if (method === "POST") {
        const name = String(b?.username ?? "").trim().toLowerCase();
        if (name === "" || String(b?.password ?? "") === "") {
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
    // Single sign-on info needs no session (the demo server has none configured).
    if (path === `${API}/sso` && method === "GET") return captured(D.sso);
    if (user === null) return problem(401, "auth.required", "");

    const a = path.match(ANALYSIS);
    const k = a === null ? null : key(decodeURIComponent(a[1]), decodeURIComponent(a[2]));
    const sub = a === null ? null : a[3] ?? "";
    if (a !== null && method === "POST" && sub === "/decisions") return decide(user, k, b ?? {});
    const finding = sub?.match(/^\/findings\/([^/]+)\/(disposition|comments)$/) ?? null;
    if (finding !== null && method === "PUT" && finding[2] === "disposition") {
      return dispose(user, k, decodeURIComponent(finding[1]), b ?? {});
    }
    if (finding !== null && method === "POST" && finding[2] === "comments") {
      return comment(user, k, decodeURIComponent(finding[1]), b ?? {});
    }
    if (path === `${API}/notifications/read` && method === "POST") {
      const list = body(D.get[user]?.[`${API}/notifications`]?.b);
      if (list === null) return problem(404, "api.not-found", "");
      const read = state.read[user] ?? new Set();
      for (const n of list.items) if (b?.all === true || (b?.ids ?? []).includes(n.id)) read.add(n.id);
      state.read[user] = read;
      return respond(200, patchNotifications(user, list));
    }
    if (path === `${API}/session/password` && method === "PUT") {
      if (String(b?.current_password ?? "") === "") return problem(422, "input.missing", "");
      if (String(b?.new_password ?? "").length < 12) return problem(422, "input.password", "");
      note("password");
      return respond(204, null);
    }
    if (method !== "GET") return notSimulated();

    if (a !== null) {
      if (!D.analyses.some((x) => key(x.pid, x.aid) === k)) {
        return problem(404, "analysis.not-found", "");
      }
      const r = viewRecord(user, k, sub + search);
      if (r === null) {
        if (sub.startsWith("/trace/")) {
          return problem(404, "trace.function-not-found", "no such safety function");
        }
        misses.push(`${method} ${path}${search}`);
        return notSimulated();
      }
      if (typeof r.file === "string") return problem(501, "demo.not-simulated", "a download");
      return captured(r);
    }
    const r = D.get[user]?.[path + search];
    if (r === undefined) {
      if (/^\/api\/v1\/projects\/[^/]+$/.test(path)) return problem(404, "project.not-found", "");
      // The app called an API the capture did not record (tools/static-demo/test-demo.cjs
      // fails on any): the page would say "not available on the server".
      misses.push(`${method} ${path}${search}`);
      return problem(404, "api.not-found", "no such API resource in the demo");
    }
    if (r.s !== 200) return captured(r);
    const v = body(r.b);
    const rel = path.match(/^\/api\/v1\/projects\/([^/]+)\/releases$/);
    if (rel !== null) return respond(200, patchReleases(user, decodeURIComponent(rel[1]), v));
    if (/^\/api\/v1\/projects\/[^/]+$/.test(path)) return respond(200, patchProject(user, v));
    if (path === `${API}/projects`) return respond(200, patchProjects(v));
    if (path === `${API}/dashboard`) return respond(200, patchDashboard(user, v));
    if (path === `${API}/notifications`) return respond(200, patchNotifications(user, v));
    return respond(200, v);
  }

  const misses = [];
  Object.defineProperty(window, "__LP_DEMO_MISSES__", { value: misses });

  const realFetch = window.fetch.bind(window);
  window.fetch = async (input, init) => {
    const raw = typeof input === "string" ? input : input instanceof Request ? input.url : String(input);
    const at = raw.indexOf("/api/");
    if (at === -1) return realFetch(input, init);
    const url = new URL(raw.slice(at), "https://demo.invalid");
    const method = String(init?.method ?? "GET").toUpperCase();
    let b = null;
    if (typeof init?.body === "string" && init.body !== "") {
      try {
        b = JSON.parse(init.body);
      } catch {
        return problem(400, "input.missing", "");
      }
    }
    // A short pause so loading states and focus moves behave as with a server.
    await new Promise((r) => setTimeout(r, 60));
    return handle(method, url.pathname, url.search, b);
  };
})();
