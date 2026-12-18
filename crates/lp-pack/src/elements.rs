//! The pack elements (PK-03): one function per PRD §8.2 element, each adding its files.
//!
//! Every JSON element file is canonical JSON (RFC 8785) with `schema`
//! `logicproof.pack-element/1`, its element id and title, the pack and release ids, and the
//! element content. Human-readable files (HTML, text) are in the release language and carry
//! no data that the JSON files do not carry.

#![allow(
    clippy::many_single_char_names,
    reason = "short names for the canonical objects being built (o, x, y, z)"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::{Object, Value, sha256, to_canonical_bytes};
use lp_evidence::pack::{ELEMENTS, PACK_ELEMENT, PackFile, is_pack_path};
use lp_evidence::{Binding, DecisionKind, PublicKey, dispositions_value};
use lp_i18n::{Arg, Catalog, Lang};
use lp_report::{DISCLAIMER, Format, LIMITATIONS};

use crate::html::{Page, code, esc};
use crate::model::{SerialEvent, uint};
use crate::{LogicKind, PDF_REASON, PackError, PackInput, Prepared, field, list, text};

/// Path of the EP-01 header (read back by [`crate::previous_of`]).
pub(crate) const HEADER_PATH: &str = "elements/EP-01-header.json";
/// `schema` of the JSON element files.
pub const ELEMENT_SCHEMA: &str = "logicproof.pack-element/1";

/// The files of a pack being assembled.
pub(crate) struct Files {
    pub(crate) bytes: BTreeMap<String, Vec<u8>>,
    pub(crate) list: Vec<PackFile>,
}

fn media(kind: &str) -> &'static str {
    match kind {
        "json" | "report-json" | "change-record" | "approval" => "application/json",
        "html" => "text/html; charset=utf-8",
        "text" | "source" => "text/plain; charset=utf-8",
        "cyclonedx" => "application/vnd.cyclonedx+json",
        "svg" => "image/svg+xml",
        "public-key" => "application/x-pem-file",
        "guide" => "text/markdown; charset=utf-8",
        _ => "application/octet-stream",
    }
}

impl Files {
    fn add(
        &mut self,
        path: &str,
        element: &str,
        kind: &str,
        change: Option<&str>,
        bytes: Vec<u8>,
    ) -> Result<(), PackError> {
        self.add_media(path, element, kind, media(kind), change, bytes)
    }

    fn add_media(
        &mut self,
        path: &str,
        element: &str,
        kind: &str,
        media_type: &str,
        change: Option<&str>,
        bytes: Vec<u8>,
    ) -> Result<(), PackError> {
        if !is_pack_path(path) || self.bytes.contains_key(path) {
            return Err(PackError::Internal(format!(
                "pack path {path:?} is invalid or used twice"
            )));
        }
        self.list.push(PackFile {
            path: path.to_owned(),
            element: element.to_owned(),
            kind: kind.to_owned(),
            media_type: media_type.to_owned(),
            change: change.map(str::to_owned),
            size: bytes.len() as u64,
            sha256: sha256(&bytes),
        });
        self.bytes.insert(path.to_owned(), bytes);
        Ok(())
    }
}

struct Ctx<'a> {
    input: &'a PackInput,
    prepared: &'a [Prepared<'a>],
    events: &'a [&'a SerialEvent],
    pack_id: &'a str,
    pack_key: &'a PublicKey,
    cat: &'a Catalog,
    lang: Lang,
}

impl Ctx<'_> {
    fn element(&self, id: &str, content: Object) -> Vec<u8> {
        let title = ELEMENTS
            .iter()
            .find(|(e, _)| *e == id)
            .map_or("", |(_, t)| *t);
        let mut o = content;
        o.insert("schema", ELEMENT_SCHEMA);
        o.insert("element", id);
        o.insert("title", title);
        o.insert("pack_id", self.pack_id);
        o.insert("release_id", self.input.release.release_id.as_str());
        to_canonical_bytes(&Value::Object(o))
    }

    fn page(&self, title_id: &str) -> Page<'_> {
        Page::new(
            self.cat,
            self.lang,
            title_id,
            &[("release", Arg::from(self.input.release.label.as_str()))],
            &self.input.tool,
        )
    }

    fn html_name(&self, stem: &str) -> String {
        format!("elements/{stem}.{}.html", self.lang.as_str())
    }

    fn last_binding(&self) -> Option<&Binding> {
        self.prepared.last().map(|p| &p.record.binding)
    }
}

/// A short readable form of a JSON value for a table cell (escaped).
fn cell(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => esc(s),
        Value::Int(i) => i.get().to_string(),
        other => code(&String::from_utf8_lossy(&to_canonical_bytes(other))),
    }
}

fn texts(v: &[Value]) -> String {
    v.iter().map(cell).collect::<Vec<_>>().join(", ")
}

fn opt_cell(s: Option<&str>) -> String {
    s.map_or_else(String::new, esc)
}

/// Builds every element file.
pub(crate) fn build(
    input: &PackInput,
    prepared: &[Prepared<'_>],
    events: &[&SerialEvent],
    pack_id: &str,
    pack_key: &PublicKey,
) -> Result<Files, PackError> {
    let cat = lp_i18n::catalog().map_err(|e| PackError::Internal(e.to_string()))?;
    let lang = Lang::parse(&input.release.language).unwrap_or(Lang::En);
    let cx = Ctx {
        input,
        prepared,
        events,
        pack_id,
        pack_key,
        cat,
        lang,
    };
    let mut f = Files {
        bytes: BTreeMap::new(),
        list: Vec::new(),
    };
    ep01(&cx, &mut f)?;
    ep02(&cx, &mut f)?;
    ep03(&cx, &mut f)?;
    ep04(&cx, &mut f)?;
    ep05(&cx, &mut f)?;
    ep06(&cx, &mut f)?;
    ep07(&cx, &mut f)?;
    ep08(&cx, &mut f)?;
    ep09(&cx, &mut f)?;
    ep10(&cx, &mut f)?;
    ep11(&cx, &mut f)?;
    ep12(&cx, &mut f)?;
    ep13(&cx, &mut f)?;
    ep14(&cx, &mut f)?;
    ep15(&cx, &mut f)?;
    ep17(&cx, &mut f)?;
    reading_aids(&cx, &mut f)?;
    f.list.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(f)
}

// ------------------------------------------------------------------ EP-01

fn serials_of_release(cx: &Ctx<'_>) -> Vec<String> {
    let cur = crate::serials::current_assignment(
        &cx.events.iter().map(|e| (*e).clone()).collect::<Vec<_>>(),
    );
    cur.into_iter()
        .filter(|(_, r)| *r == cx.input.release.release_id)
        .map(|(s, _)| s)
        .collect()
}

fn final_snapshot(cx: &Ctx<'_>) -> String {
    cx.last_binding()
        .map_or_else(String::new, |b| b.new.snapshot_id.to_hex())
}

fn ep01(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let rel = &cx.input.release;
    let serials = serials_of_release(cx);
    let mut o = Object::new();
    o.insert("pack_schema", lp_evidence::pack::PACK_SCHEMA);
    o.insert("release", rel.to_value());
    o.insert(
        "serials",
        Value::Array(serials.iter().map(|s| Value::from(s.as_str())).collect()),
    );
    o.insert("final_snapshot", final_snapshot(cx));
    o.insert(
        "signatures",
        Value::Array(
            rel.signatures
                .iter()
                .map(crate::VendorSignature::to_value)
                .collect(),
        ),
    );
    o.insert(
        "changes",
        Value::Array(
            cx.prepared
                .iter()
                .map(|p| Value::from(p.input.id.as_str()))
                .collect(),
        ),
    );
    o.insert("language", cx.lang.as_str());
    let mut pdf = Object::new();
    pdf.insert("available", false);
    pdf.insert("reason", PDF_REASON);
    o.insert("pdf", Value::Object(pdf));
    o.insert(
        "not_produced",
        Value::Array(vec![
            Value::from("EP-16 field reconciliation records: not produced by v1"),
            Value::from("EP-18 manual text building blocks: not produced by v1"),
        ]),
    );
    o.insert("notice", DISCLAIMER);
    f.add(HEADER_PATH, "EP-01", "json", None, cx.element("EP-01", o))?;

    let mut pg = cx.page("pack-cover-title");
    pg.notice("pack-notice");
    pg.kv(
        "pack-cover-ids",
        &[
            ("pack-k-pack-id", code(cx.pack_id)),
            ("pack-k-schema", code(lp_evidence::pack::PACK_SCHEMA)),
            ("pack-k-release", esc(&rel.label)),
            ("pack-k-release-id", code(&rel.release_id)),
            ("pack-k-manufacturer", esc(&rel.manufacturer)),
            ("pack-k-machine-type", esc(&rel.machine_type)),
            ("pack-k-project", esc(&rel.project_name)),
            ("pack-k-released-at", esc(&rel.released_at)),
            ("pack-k-released-by", esc(&rel.released_by.label())),
            (
                "pack-k-serials",
                if serials.is_empty() {
                    pg.t("pack-none")
                } else {
                    esc(&serials.join(", "))
                },
            ),
            ("pack-k-language", esc(cx.lang.as_str())),
            ("pack-k-final-snapshot", code(&final_snapshot(cx))),
        ],
    );
    pg.h2("pack-cover-pdf");
    pg.p("pack-cover-pdf-text");
    pg.h2("pack-cover-elements");
    let rows: Vec<Vec<String>> = ELEMENTS
        .iter()
        .map(|(id, title)| vec![code(id), esc(title)])
        .collect();
    pg.table(
        "pack-cover-elements",
        &["pack-col-element", "pack-col-title"],
        &rows,
        "pack-none",
    );
    pg.p("pack-cover-not-produced");
    pg.h2("pack-cover-verify");
    pg.p("pack-cover-verify-text");
    f.add(
        &cx.html_name("EP-01-cover"),
        "EP-01",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-02

fn version_value(v: &lp_evidence::InputVersion) -> Value {
    let mut o = Object::new();
    o.insert("snapshot_id", v.snapshot_id.to_hex());
    o.insert("project_sem", v.project_sem.to_hex());
    o.insert(
        "files",
        Value::Array(
            v.files
                .iter()
                .map(|(p, d)| {
                    let mut x = Object::new();
                    x.insert("path", p.as_str());
                    x.insert("sha256", d.to_hex());
                    Value::Object(x)
                })
                .collect(),
        ),
    );
    Value::Object(o)
}

fn ep02(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let rel = &cx.input.release;
    let mut changes = Vec::new();
    let mut file_rows = Vec::new();
    for p in cx.prepared {
        let b = &p.record.binding;
        let mut x = Object::new();
        x.insert("change", p.input.id.as_str());
        x.insert("old", version_value(&b.old));
        x.insert("new", version_value(&b.new));
        x.insert("register_sha256", b.register_sha256.to_hex());
        x.insert("hints_sha256", b.hints_sha256.map(|h| h.to_hex()));
        x.insert("record_sha256", sha256(&p.input.record).to_hex());
        x.insert("result_sha256", sha256(&p.input.result).to_hex());
        x.insert(
            "approval_sha256",
            p.input.approval.as_ref().map(|a| sha256(a).to_hex()),
        );
        x.insert("tests_sha256", p.tests.sha256().to_hex());
        x.insert(
            "vendor_compare_sha256",
            b.vendor_compare.as_ref().map(|v| v.sha256.to_hex()),
        );
        changes.push(Value::Object(x));
        for (which, v) in [("old", &b.old), ("new", &b.new)] {
            for (path, d) in &v.files {
                file_rows.push(vec![
                    esc(&p.input.id),
                    esc(which),
                    code(path),
                    code(&d.to_hex()),
                ]);
            }
        }
    }
    let mut o = Object::new();
    o.insert("export_method", rel.export_method.as_str());
    o.insert("engineering_tool", rel.engineering_tool.as_deref());
    o.insert("tool", cx.input.tool.as_str());
    o.insert(
        "signatures",
        Value::Array(
            rel.signatures
                .iter()
                .map(crate::VendorSignature::to_value)
                .collect(),
        ),
    );
    o.insert("printout_sha256", rel.printout_sha256.as_deref());
    o.insert("changes", Value::Array(changes));
    f.add(
        "elements/EP-02-inputs.json",
        "EP-02",
        "json",
        None,
        cx.element("EP-02", o),
    )?;

    let mut pg = cx.page("pack-inputs-title");
    pg.kv(
        "pack-inputs-method",
        &[
            ("pack-k-export-method", esc(&rel.export_method)),
            (
                "pack-k-engineering-tool",
                opt_cell(rel.engineering_tool.as_deref()),
            ),
            (
                "pack-k-printout",
                rel.printout_sha256
                    .as_deref()
                    .map_or_else(|| pg.t("pack-none"), code),
            ),
        ],
    );
    let sig_rows: Vec<Vec<String>> = rel
        .signatures
        .iter()
        .map(|s| {
            vec![
                esc(&s.name),
                code(&s.value),
                esc(&s.source),
                esc(&s.confirmed_by),
                esc(&s.confirmed_at),
            ]
        })
        .collect();
    pg.p("pack-signatures-note");
    pg.table(
        "pack-signatures",
        &[
            "pack-col-signature",
            "pack-col-value",
            "pack-col-source",
            "pack-col-confirmed-by",
            "pack-col-confirmed-at",
        ],
        &sig_rows,
        "pack-none",
    );
    pg.table(
        "pack-inputs-files",
        &[
            "pack-col-change",
            "pack-col-version",
            "pack-col-path",
            "pack-col-sha256",
        ],
        &file_rows,
        "pack-none",
    );
    f.add(
        &cx.html_name("EP-02-inputs"),
        "EP-02",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-03

fn ep03(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut o = Object::new();
    if let Some(p) = &cx.input.release.previous {
        o.insert("first_release", false);
        o.insert("previous_release_id", p.release_id.as_str());
        o.insert("previous_pack_id", p.pack_id.as_str());
        o.insert("previous_manifest_sha256", p.manifest_sha256.as_str());
        o.insert("previous_final_snapshot", p.final_snapshot.as_str());
        o.insert(
            "previous_signatures",
            Value::Array(
                p.signatures
                    .iter()
                    .map(crate::VendorSignature::to_value)
                    .collect(),
            ),
        );
    } else {
        o.insert("first_release", true);
        o.insert(
                "note",
                "No previous release is recorded: this pack is the first of the project in LogicProof. The old version of the first change is the baseline.",
            );
        o.insert(
            "baseline_snapshot",
            cx.prepared
                .first()
                .map_or_else(String::new, |p| p.record.binding.old.snapshot_id.to_hex()),
        );
    }
    f.add(
        "elements/EP-03-baseline.json",
        "EP-03",
        "json",
        None,
        cx.element("EP-03", o),
    )
}

// ------------------------------------------------------------------ EP-04

fn ep04(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let reg = cx.input.register.clone().unwrap_or_default();
    let b = cx.last_binding();
    f.add_media(
        "elements/EP-04-register.source.json",
        "EP-04",
        "source",
        "application/json",
        None,
        reg.clone(),
    )?;
    let parsed: serde_json::Value = serde_json::from_slice(&reg).unwrap_or(serde_json::Value::Null);
    let functions = parsed["safety_functions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut o = Object::new();
    o.insert("register_file", "elements/EP-04-register.source.json");
    o.insert("register_sha256", sha256(&reg).to_hex());
    o.insert(
        "register_hash",
        b.map_or_else(String::new, |b| b.register_hash.to_hex()),
    );
    o.insert(
        "register_schema",
        parsed["schema"].as_str().unwrap_or_default(),
    );
    o.insert("functions", uint(functions.len() as u64));
    o.insert(
        "note",
        "The register is the customer's list as given to the last analysis of this release (verbatim copy). The customer owns the safety requirements specification and the risk assessment.",
    );
    f.add(
        "elements/EP-04-register.json",
        "EP-04",
        "json",
        None,
        cx.element("EP-04", o),
    )?;
    let s = |v: &serde_json::Value| esc(v.as_str().unwrap_or_default());
    let refs = |v: &serde_json::Value, k: &str| {
        v.as_array()
            .map(|a| {
                a.iter()
                    .map(|x| esc(x[k].as_str().unwrap_or_default()))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
    };
    let rows: Vec<Vec<String>> = functions
        .iter()
        .map(|sf| {
            let level = [sf["plr"].as_str(), sf["sil"].as_str()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" / ");
            vec![
                code(sf["id"].as_str().unwrap_or_default()),
                s(&sf["name"]),
                esc(&level),
                refs(&sf["inputs"], "ref"),
                refs(&sf["outputs"], "ref"),
                refs(&sf["tests"], "id"),
                s(&sf["status"]),
                s(&sf["confirmed_by"]),
                s(&sf["confirmed_at"]),
            ]
        })
        .collect();
    let mut pg = cx.page("pack-register-title");
    pg.kv(
        "pack-register-ids",
        &[
            ("pack-k-sha256", code(&sha256(&reg).to_hex())),
            (
                "pack-k-register-hash",
                code(&b.map_or_else(String::new, |b| b.register_hash.to_hex())),
            ),
        ],
    );
    pg.table(
        "pack-register-functions",
        &[
            "pack-col-id",
            "pack-col-name",
            "pack-col-level",
            "pack-col-inputs",
            "pack-col-outputs",
            "pack-col-tests",
            "pack-col-status",
            "pack-col-confirmed-by",
            "pack-col-confirmed-at",
        ],
        &rows,
        "pack-none",
    );
    f.add(
        &cx.html_name("EP-04-register"),
        "EP-04",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-05

fn ep05(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut changes = Vec::new();
    let mut rows = Vec::new();
    for p in cx.prepared {
        let id = p.input.id.as_str();
        let imp = p.result.impact();
        let diff = field(imp, "diff").cloned().unwrap_or(Value::Null);
        let edits = list(&diff, "changes");
        let mut cats = BTreeSet::new();
        for c in edits {
            for k in list(c, "categories") {
                if let Value::String(s) = k {
                    cats.insert(s.clone());
                }
            }
        }
        let path = format!("changes/{id}.record.dsse.json");
        f.add(
            &path,
            "EP-05",
            "change-record",
            Some(id),
            p.input.record.clone(),
        )?;
        let mut x = Object::new();
        x.insert("change", id);
        x.insert("title", p.input.title.as_str());
        x.insert("record_file", path.as_str());
        x.insert("record_hash", p.record.binding.record_hash().to_hex());
        x.insert("diff_hash", p.record.binding.diff_hash.to_hex());
        x.insert(
            "categories",
            Value::Array(cats.iter().map(|c| Value::from(c.as_str())).collect()),
        );
        x.insert("diff", diff.clone());
        x.insert(
            "vendor_compare",
            field(&p.result.doc, "vendor_compare").cloned(),
        );
        changes.push(Value::Object(x));
        for c in edits {
            let el = field(c, "element_new").or_else(|| field(c, "element_old"));
            rows.push(vec![
                esc(id),
                el.map_or_else(String::new, |e| esc(text(e, "name"))),
                texts(list(c, "categories")),
                cell(field(c, "semantic").unwrap_or(&Value::Null)),
                code(&text(c, "id").chars().take(16).collect::<String>()),
            ]);
        }
    }
    let mut o = Object::new();
    o.insert("changes", Value::Array(changes));
    f.add(
        "elements/EP-05-changes.json",
        "EP-05",
        "json",
        None,
        cx.element("EP-05", o),
    )?;
    let mut pg = cx.page("pack-changes-title");
    let crow: Vec<Vec<String>> = cx
        .prepared
        .iter()
        .map(|p| {
            vec![
                code(&p.input.id),
                esc(&p.input.title),
                code(&p.record.binding.record_hash().to_hex()),
                esc(p.record.decision.decision.as_str()),
            ]
        })
        .collect();
    pg.table(
        "pack-changes-list",
        &[
            "pack-col-change",
            "pack-col-title",
            "pack-col-record-hash",
            "pack-col-decision",
        ],
        &crow,
        "pack-none",
    );
    pg.table(
        "pack-changes-edits",
        &[
            "pack-col-change",
            "pack-col-element",
            "pack-col-categories",
            "pack-col-semantic",
            "pack-col-id",
        ],
        &rows,
        "pack-none",
    );
    pg.p("pack-changes-records");
    f.add(
        &cx.html_name("EP-05-changes"),
        "EP-05",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-06

fn ep06(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut changes = Vec::new();
    let mut rows = Vec::new();
    for p in cx.prepared {
        let id = p.input.id.as_str();
        let imp = p.result.impact();
        let mut x = Object::new();
        x.insert("change", id);
        x.insert("impact_hash", p.record.binding.impact_hash.to_hex());
        for k in ["functions", "unchanged_affected", "summary", "mode"] {
            x.insert(k, field(imp, k).cloned());
        }
        // Graph size settings other than the defaults (ADR-0060): only then in the pack.
        if let Some(l) = field(imp, "limits") {
            x.insert("limits", l.clone());
        }
        let report_path = format!("changes/{id}.report.json");
        x.insert("report_file", report_path.as_str());
        changes.push(Value::Object(x));
        for func in list(imp, "functions") {
            rows.push(vec![
                esc(id),
                code(text(func, "id")),
                esc(text(func, "name")),
                code(text(func, "verdict")),
                code(text(func, "rule")),
                esc(text(func, "reason")),
            ]);
        }
        // The full change impact record (lp-report, RP-xx) in JSON and HTML.
        f.add(
            &report_path,
            "EP-06",
            "report-json",
            None,
            p.report.json_bytes(),
        )?;
        let html = p
            .report
            .render(Format::Html, cx.lang)
            .map_err(|e| PackError::Internal(format!("report of change {id}: {e}")))?;
        f.add(
            &format!("changes/{id}.report.{}.html", cx.lang.as_str()),
            "EP-06",
            "html",
            None,
            html,
        )?;
    }
    let mut o = Object::new();
    o.insert("changes", Value::Array(changes));
    o.insert("notice", DISCLAIMER);
    f.add(
        "elements/EP-06-impact.json",
        "EP-06",
        "json",
        None,
        cx.element("EP-06", o),
    )?;
    let mut pg = cx.page("pack-impact-title");
    pg.notice("pack-notice");
    pg.table(
        "pack-impact-functions",
        &[
            "pack-col-change",
            "pack-col-id",
            "pack-col-name",
            "pack-col-verdict",
            "pack-col-rule",
            "pack-col-reason",
        ],
        &rows,
        "pack-none",
    );
    pg.p("pack-impact-records");
    f.add(
        &cx.html_name("EP-06-impact"),
        "EP-06",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-07

fn ep07(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut changes = Vec::new();
    let mut rows = Vec::new();
    for p in cx.prepared {
        let id = p.input.id.as_str();
        let reval = field(&p.result.doc, "revalidation").cloned();
        let mut x = Object::new();
        x.insert("change", id);
        x.insert("revalidation", reval.clone());
        x.insert("tests_recorded", p.tests.to_value());
        changes.push(Value::Object(x));
        let entered: BTreeMap<&str, &crate::TestEntry> = p
            .tests
            .tests
            .iter()
            .map(|t| (t.test_id.as_str(), t))
            .collect();
        let mut shown = BTreeSet::new();
        let yes = esc(&cx.cat.text(cx.lang, "pack-yes"));
        let no = esc(&cx.cat.text(cx.lang, "pack-no"));
        for t in reval.as_ref().map_or(&[][..], |r| list(r, "tests")) {
            let tid = text(t, "id");
            shown.insert(tid.to_owned());
            let suggested = matches!(field(t, "suggested"), Some(Value::Bool(true)));
            let reasons = list(t, "reasons")
                .iter()
                .map(|r| esc(text(r, "text")))
                .collect::<Vec<_>>()
                .join("; ");
            let e = entered.get(tid);
            rows.push(vec![
                esc(id),
                code(tid),
                esc(text(t, "title")),
                if suggested { yes.clone() } else { no.clone() },
                reasons,
                e.map_or_else(String::new, |e| code(e.outcome.as_str())),
                e.map_or_else(String::new, |e| esc(&e.reference)),
                e.map_or_else(String::new, |e| esc(&e.note)),
            ]);
        }
        for t in p.tests.tests.iter().filter(|t| !shown.contains(&t.test_id)) {
            rows.push(vec![
                esc(id),
                code(&t.test_id),
                String::new(),
                no.clone(),
                String::new(),
                code(t.outcome.as_str()),
                esc(&t.reference),
                esc(&t.note),
            ]);
        }
    }
    let mut o = Object::new();
    o.insert("changes", Value::Array(changes));
    o.insert("notice", crate::model::TESTS_NOTICE);
    f.add(
        "elements/EP-07-revalidation.json",
        "EP-07",
        "json",
        None,
        cx.element("EP-07", o),
    )?;
    let mut pg = cx.page("pack-reval-title");
    pg.notice("pack-tests-notice");
    pg.table(
        "pack-reval-tests",
        &[
            "pack-col-change",
            "pack-col-test",
            "pack-col-title",
            "pack-col-suggested",
            "pack-col-reasons",
            "pack-col-outcome",
            "pack-col-reference",
            "pack-col-note",
        ],
        &rows,
        "pack-none",
    );
    let who: Vec<Vec<String>> = cx
        .prepared
        .iter()
        .map(|p| {
            vec![
                esc(&p.input.id),
                esc(&p.tests.recorded_by.label()),
                esc(&p.tests.recorded_at),
                esc(&cx.cat.text(
                    cx.lang,
                    if p.tests.acceptance_confirmed {
                        "pack-yes"
                    } else {
                        "pack-no"
                    },
                )),
            ]
        })
        .collect();
    pg.table(
        "pack-reval-recorded",
        &[
            "pack-col-change",
            "pack-col-recorded-by",
            "pack-col-recorded-at",
            "pack-col-acceptance",
        ],
        &who,
        "pack-none",
    );
    f.add(
        &cx.html_name("EP-07-revalidation"),
        "EP-07",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-08

fn ep08(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut changes = Vec::new();
    let mut rule_rows = Vec::new();
    let mut finding_rows = Vec::new();
    let mut disp_rows = Vec::new();
    for p in cx.prepared {
        let id = p.input.id.as_str();
        let rules = field(p.result.impact(), "rules").cloned();
        let disp = p.approval.as_ref().and_then(|a| a.dispositions.as_deref());
        let mut x = Object::new();
        x.insert("change", id);
        x.insert("rules", rules.clone());
        x.insert("dispositions", disp.map_or(Value::Null, dispositions_value));
        x.insert(
            "findings",
            Value::Array(
                p.findings
                    .iter()
                    .map(|fi| {
                        let mut y = Object::new();
                        y.insert("id", fi.id.as_str());
                        y.insert("kind", fi.kind.as_str());
                        y.insert("subject", fi.subject.as_str());
                        y.insert("text", fi.text.as_str());
                        Value::Object(y)
                    })
                    .collect(),
            ),
        );
        changes.push(Value::Object(x));
        if let Some(r) = &rules {
            for rule in list(r, "rules") {
                rule_rows.push(vec![
                    esc(id),
                    code(text(rule, "id")),
                    esc(text(rule, "name")),
                    code(text(rule, "status")),
                    esc(text(rule, "reason")),
                ]);
            }
            for fi in list(r, "findings") {
                finding_rows.push(vec![
                    esc(id),
                    code(text(fi, "rule")),
                    code(text(fi, "severity")),
                    esc(text(fi, "function")),
                    esc(text(fi, "message")),
                ]);
            }
        }
        for d in disp.unwrap_or_default() {
            disp_rows.push(vec![
                esc(id),
                code(&d.finding_id),
                esc(&d.finding_kind),
                code(&d.disposition),
                esc(&d.justification),
                esc(&format!("{} ({})", d.by, d.role)),
            ]);
        }
    }
    let mut o = Object::new();
    o.insert("changes", Value::Array(changes));
    o.insert(
        "note",
        "Rule checks are present for changes analysed with a rule set (--rules); a change without a rule set has rules = null. Accepted deviations are the dispositions recorded in the signed approval (approval/v3).",
    );
    f.add(
        "elements/EP-08-rules.json",
        "EP-08",
        "json",
        None,
        cx.element("EP-08", o),
    )?;
    let mut pg = cx.page("pack-rules-title");
    pg.table(
        "pack-rules-rules",
        &[
            "pack-col-change",
            "pack-col-rule",
            "pack-col-name",
            "pack-col-status",
            "pack-col-reason",
        ],
        &rule_rows,
        "pack-rules-none",
    );
    pg.table(
        "pack-rules-findings",
        &[
            "pack-col-change",
            "pack-col-rule",
            "pack-col-severity",
            "pack-col-function",
            "pack-col-message",
        ],
        &finding_rows,
        "pack-none",
    );
    pg.table(
        "pack-rules-dispositions",
        &[
            "pack-col-change",
            "pack-col-finding",
            "pack-col-kind",
            "pack-col-disposition",
            "pack-col-justification",
            "pack-col-by",
        ],
        &disp_rows,
        "pack-none",
    );
    f.add(
        &cx.html_name("EP-08-rules"),
        "EP-08",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-09

fn ep09(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut changes = Vec::new();
    let mut txt = String::new();
    let t = |id: &str| cx.cat.text(cx.lang, id);
    let _ = writeln!(txt, "{}\n", t("pack-coverage-title-text"));
    let _ = writeln!(txt, "{}\n", t("pack-notice"));
    for p in cx.prepared {
        let id = p.input.id.as_str();
        let imp = p.result.impact();
        let mut x = Object::new();
        x.insert("change", id);
        for k in [
            "incomplete",
            "not_analysed",
            "not_called",
            "reached_no_output",
            "unmapped_seeds",
        ] {
            x.insert(k, field(imp, k).cloned());
        }
        x.insert("unresolved_calls", uint(p.record.binding.unresolved_calls));
        changes.push(Value::Object(x));
        let _ = writeln!(
            txt,
            "{}",
            cx.cat.fmt(
                cx.lang,
                "pack-coverage-change",
                &[
                    ("change", Arg::from(id)),
                    (
                        "calls",
                        Arg::from(
                            i64::try_from(p.record.binding.unresolved_calls).unwrap_or(i64::MAX)
                        ),
                    ),
                ],
            )
        );
        for k in [
            "not_analysed",
            "not_called",
            "reached_no_output",
            "unmapped_seeds",
        ] {
            for v in list(imp, k) {
                let s = match v {
                    Value::String(s) => s.clone(),
                    other => String::from_utf8_lossy(&to_canonical_bytes(other)).into_owned(),
                };
                let _ = writeln!(txt, "  - {k}: {s}");
            }
        }
        if let Some(inc) = field(imp, "incomplete") {
            for c in list(inc, "calls") {
                let _ = writeln!(txt, "  - unresolved call: {}", text(c, "call"));
            }
        }
        txt.push('\n');
    }
    let _ = writeln!(txt, "{}", t("pack-coverage-limitations"));
    for l in LIMITATIONS {
        let _ = writeln!(
            txt,
            "  - {l}: {}",
            cx.cat.text(cx.lang, &format!("report-lim-{l}"))
        );
    }
    let _ = writeln!(txt, "\n{}", t("pack-coverage-pack"));
    let _ = writeln!(txt, "  - {PDF_REASON}");
    let _ = writeln!(txt, "  - {}", t("pack-cover-not-produced"));
    let _ = writeln!(
        txt,
        "  - {}",
        t(match cx.input.logic_source {
            crate::LogicSource::CliRendered => "pack-logic-cli",
            crate::LogicSource::ServerExports => "pack-logic-server",
            crate::LogicSource::ServerRendered => "pack-logic-server-rendered",
        })
    );
    let mut o = Object::new();
    o.insert("changes", Value::Array(changes));
    o.insert(
        "limitations",
        Value::Array(LIMITATIONS.iter().map(|l| Value::from(*l)).collect()),
    );
    o.insert(
        "limitations_source",
        "lp-report LIMITATIONS (texts in locales/*/report.ftl, report-lim-*); the tool manual lists them in full",
    );
    o.insert("pdf", PDF_REASON);
    o.insert("logic_source", cx.input.logic_source.as_str());
    f.add(
        "elements/EP-09-coverage.json",
        "EP-09",
        "json",
        None,
        cx.element("EP-09", o),
    )?;
    f.add(
        &format!("elements/EP-09-coverage.{}.txt", cx.lang.as_str()),
        "EP-09",
        "text",
        None,
        txt.into_bytes(),
    )
}

// ------------------------------------------------------------------ EP-10

fn ep10(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut changes = Vec::new();
    let mut rows = Vec::new();
    for p in cx.prepared {
        let id = p.input.id.as_str();
        let d = &p.record.decision;
        let mut x = Object::new();
        x.insert("change", id);
        let mut dec = Object::new();
        dec.insert("reviewer", d.reviewer.as_str());
        dec.insert("decision", d.decision.as_str());
        dec.insert("reason", d.reason.as_str());
        dec.insert("at", d.at.as_str());
        dec.insert("record_key_id", p.record_key.key_id());
        x.insert("record_decision", Value::Object(dec));
        rows.push(vec![
            esc(id),
            esc(&cx.cat.text(cx.lang, "pack-step-record")),
            esc(&d.reviewer),
            String::new(),
            esc(&d.at),
            code(d.decision.as_str()),
            esc(&d.reason),
        ]);
        if let Some(a) = &p.approval {
            let path = format!("changes/{id}.approval.dsse.json");
            if let Some(bytes) = &p.input.approval {
                f.add(&path, "EP-10", "approval", Some(id), bytes.clone())?;
            }
            let mut y = Object::new();
            y.insert("file", path.as_str());
            y.insert("reviewer_id", a.reviewer.id.as_str());
            y.insert("reviewer_name", a.reviewer.display_name.as_deref());
            y.insert("role", a.reviewer.role.as_str());
            y.insert("policy", format!("{}@{}", a.policy_id, a.policy_version));
            y.insert("reason", a.reason.as_str());
            y.insert("at", a.at.as_str());
            y.insert("record_hash", a.record_hash.to_hex());
            y.insert(
                "audit_anchor",
                a.audit_anchor.map(|an| {
                    let mut z = Object::new();
                    z.insert("seq", uint(an.seq));
                    z.insert("entry_hash", an.entry_hash.to_hex());
                    Value::Object(z)
                }),
            );
            y.insert("key_id", p.approval_key.map(|k| k.key_id()));
            x.insert("approval", Value::Object(y));
            let name = a.reviewer.display_name.as_ref().map_or_else(
                || a.reviewer.id.clone(),
                |n| format!("{n} ({})", a.reviewer.id),
            );
            rows.push(vec![
                esc(id),
                esc(&cx.cat.text(cx.lang, "pack-step-approval")),
                esc(&name),
                esc(&a.reviewer.role),
                esc(&a.at),
                code(DecisionKind::Approved.as_str()),
                esc(&a.reason),
            ]);
        } else {
            x.insert("approval", Value::Null);
        }
        if let Some(w) = &p.input.workflow {
            let hist: Vec<Value> = w
                .history
                .iter()
                .map(|h| {
                    let mut z = Object::new();
                    z.insert("at", h.at.as_str());
                    z.insert("actor", h.actor.as_str());
                    z.insert("action", h.action.as_str());
                    z.insert("role", h.role.as_deref());
                    z.insert("status", h.status.as_str());
                    z.insert("reason", h.reason.as_deref());
                    Value::Object(z)
                })
                .collect();
            x.insert("history", Value::Array(hist));
            for h in &w.history {
                rows.push(vec![
                    esc(id),
                    esc(&cx.cat.text(cx.lang, "pack-step-history")),
                    esc(&h.actor),
                    opt_cell(h.role.as_deref()),
                    esc(&h.at),
                    code(&h.action),
                    opt_cell(h.reason.as_deref()),
                ]);
            }
        } else {
            x.insert("history", Value::Null);
        }
        let mut tr = Object::new();
        tr.insert("recorded_by", p.tests.recorded_by.to_value());
        tr.insert("recorded_at", p.tests.recorded_at.as_str());
        tr.insert("tests_sha256", p.tests.sha256().to_hex());
        x.insert("tests_recorded", Value::Object(tr));
        rows.push(vec![
            esc(id),
            esc(&cx.cat.text(cx.lang, "pack-step-tests")),
            esc(&p.tests.recorded_by.label()),
            esc(&p.tests.recorded_by.role),
            esc(&p.tests.recorded_at),
            code("tests-recorded"),
            String::new(),
        ]);
        changes.push(Value::Object(x));
    }
    let rel = &cx.input.release;
    rows.push(vec![
        esc(&rel.release_id),
        esc(&cx.cat.text(cx.lang, "pack-step-release")),
        esc(&rel.released_by.label()),
        esc(&rel.released_by.role),
        esc(&rel.released_at),
        code("released"),
        String::new(),
    ]);
    let mut o = Object::new();
    o.insert("changes", Value::Array(changes));
    o.insert("released_by", rel.released_by.to_value());
    o.insert("released_at", rel.released_at.as_str());
    f.add(
        "elements/EP-10-approvals.json",
        "EP-10",
        "json",
        None,
        cx.element("EP-10", o),
    )?;
    let mut pg = cx.page("pack-approvals-title");
    pg.table(
        "pack-approvals-steps",
        &[
            "pack-col-change",
            "pack-col-step",
            "pack-col-person",
            "pack-col-role",
            "pack-col-at",
            "pack-col-action",
            "pack-col-reason",
        ],
        &rows,
        "pack-none",
    );
    pg.p("pack-approvals-signed");
    f.add(
        &cx.html_name("EP-10-approvals"),
        "EP-10",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-11

fn ep11(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let rel = &cx.input.release;
    let files: BTreeMap<&str, String> = cx
        .last_binding()
        .map(|b| {
            b.new
                .files
                .iter()
                .map(|(p, d)| (p.as_str(), d.to_hex()))
                .collect()
        })
        .unwrap_or_default();
    let idents: Vec<crate::cyclonedx::IdentRow<'_>> = rel
        .identification
        .iter()
        .map(|i| crate::cyclonedx::IdentRow {
            item: i,
            sha256: i.file.as_deref().and_then(|p| files.get(p).cloned()),
        })
        .collect();
    let items: Vec<Value> = idents
        .iter()
        .map(|r| {
            let mut x = Object::new();
            x.insert("name", r.item.name.as_str());
            x.insert("kind", r.item.kind.as_str());
            x.insert("version", r.item.version.as_str());
            x.insert("signature", r.item.signature.as_deref());
            x.insert(
                "signature_confirmation",
                r.item.signature.as_ref().map(|_| "human-confirmed"),
            );
            x.insert("file", r.item.file.as_deref());
            x.insert("sha256", r.sha256.as_deref());
            Value::Object(x)
        })
        .collect();
    let mut o = Object::new();
    o.insert("manufacturer", rel.manufacturer.as_str());
    o.insert("machine_type", rel.machine_type.as_str());
    o.insert("release", rel.label.as_str());
    o.insert("released_at", rel.released_at.as_str());
    o.insert("final_snapshot", final_snapshot(cx));
    o.insert(
        "signatures",
        Value::Array(
            rel.signatures
                .iter()
                .map(crate::VendorSignature::to_value)
                .collect(),
        ),
    );
    o.insert("items", Value::Array(items));
    o.insert("sbom_file", "elements/EP-11-sbom.cdx.json");
    o.insert(
        "note",
        "Content for the machine's identification display or export (Annex III 1.1.9, fourth paragraph). The machine itself must show or export it without engineering tools; this file is the content, not the display.",
    );
    f.add(
        "elements/EP-11-identification.json",
        "EP-11",
        "json",
        None,
        cx.element("EP-11", o),
    )?;
    let bom = crate::cyclonedx::bom(rel, &idents, cx.pack_id, &cx.input.tool);
    let mut bom_bytes = to_canonical_bytes(&bom);
    bom_bytes.push(b'\n');
    f.add(
        "elements/EP-11-sbom.cdx.json",
        "EP-11",
        "cyclonedx",
        None,
        bom_bytes,
    )?;
    // Plain text for the identification display or export.
    let t = |id: &str| cx.cat.text(cx.lang, id);
    let mut txt = String::new();
    let _ = writeln!(txt, "{}", t("pack-ident-text-title"));
    let _ = writeln!(txt, "{}: {}", t("pack-k-manufacturer"), rel.manufacturer);
    let _ = writeln!(txt, "{}: {}", t("pack-k-machine-type"), rel.machine_type);
    let _ = writeln!(txt, "{}: {}", t("pack-k-release"), rel.label);
    let _ = writeln!(txt, "{}: {}", t("pack-k-released-at"), rel.released_at);
    for s in &rel.signatures {
        let _ = writeln!(
            txt,
            "{}: {} ({})",
            s.name,
            s.value,
            t("pack-human-confirmed")
        );
    }
    let _ = writeln!(txt);
    for r in &idents {
        let _ = writeln!(
            txt,
            "{} [{}] {} {}{}",
            r.item.name,
            r.item.kind,
            r.item.version,
            r.item
                .signature
                .as_deref()
                .map_or_else(String::new, |s| format!("{s} ")),
            r.sha256
                .as_deref()
                .map_or_else(String::new, |h| format!("SHA-256 {h}"))
        );
    }
    f.add(
        &format!("elements/EP-11-identification.{}.txt", cx.lang.as_str()),
        "EP-11",
        "text",
        None,
        txt.into_bytes(),
    )?;
    let mut pg = cx.page("pack-ident-title");
    pg.p("pack-ident-intro");
    let rows: Vec<Vec<String>> = idents
        .iter()
        .map(|r| {
            vec![
                esc(&r.item.name),
                esc(&r.item.kind),
                esc(&r.item.version),
                r.item.signature.as_deref().map_or_else(String::new, code),
                r.item.file.as_deref().map_or_else(String::new, code),
                r.sha256.as_deref().map_or_else(String::new, code),
            ]
        })
        .collect();
    pg.table(
        "pack-ident-items",
        &[
            "pack-col-name",
            "pack-col-kind",
            "pack-col-version",
            "pack-col-signature",
            "pack-col-path",
            "pack-col-sha256",
        ],
        &rows,
        "pack-none",
    );
    let comp: Vec<Vec<String>> = rel
        .components
        .iter()
        .map(|c| {
            vec![
                esc(&c.name),
                esc(&c.kind),
                esc(&c.version),
                opt_cell(c.supplier.as_deref()),
                c.sha256.as_deref().map_or_else(String::new, code),
            ]
        })
        .collect();
    pg.table(
        "pack-ident-components",
        &[
            "pack-col-name",
            "pack-col-kind",
            "pack-col-version",
            "pack-col-supplier",
            "pack-col-sha256",
        ],
        &comp,
        "pack-none",
    );
    pg.p("pack-sbom-scope");
    f.add(
        &cx.html_name("EP-11-identification"),
        "EP-11",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-12

fn ep12(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let rid = &cx.input.release.release_id;
    let mut o = Object::new();
    o.insert(
        "events",
        Value::Array(cx.events.iter().map(|e| e.to_value()).collect()),
    );
    o.insert(
        "current_serials",
        Value::Array(
            serials_of_release(cx)
                .iter()
                .map(|s| Value::from(s.as_str()))
                .collect(),
        ),
    );
    o.insert(
        "note",
        "Serial assignments recorded for this release up to pack generation, and later moves of those serials to another release. The server's audit log is the full ledger.",
    );
    f.add(
        "elements/EP-12-serials.json",
        "EP-12",
        "json",
        None,
        cx.element("EP-12", o),
    )?;
    let mut pg = cx.page("pack-serials-title");
    let rows: Vec<Vec<String>> = cx
        .events
        .iter()
        .map(|e| {
            vec![
                esc(&e.seq.to_string()),
                esc(&e.spec),
                esc(&e.serials.len().to_string()),
                if e.release_id == *rid {
                    code(&e.release_id)
                } else {
                    format!("{} ({})", code(&e.release_id), pg.t("pack-serials-moved"))
                },
                esc(&e.date),
                esc(&e.at),
                esc(&e.by.label()),
                opt_cell(e.reason.as_deref()),
            ]
        })
        .collect();
    pg.table(
        "pack-serials-events",
        &[
            "pack-col-seq",
            "pack-col-serials",
            "pack-col-count",
            "pack-col-release",
            "pack-col-date",
            "pack-col-at",
            "pack-col-by",
            "pack-col-reason",
        ],
        &rows,
        "pack-serials-none",
    );
    f.add(
        &cx.html_name("EP-12-serials"),
        "EP-12",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ EP-13

fn ep13(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let changes: Vec<Value> = cx
        .prepared
        .iter()
        .map(|p| {
            let b = &p.record.binding;
            let mut x = Object::new();
            x.insert("change", p.input.id.as_str());
            x.insert("binding", b.to_value());
            x.insert("record_hash", b.record_hash().to_hex());
            x.insert(
                "analysis_version",
                text(p.result.impact(), "analysis_version"),
            );
            x.insert("impact_hash", b.impact_hash.to_hex());
            x.insert("diff_hash", b.diff_hash.to_hex());
            x.insert(
                "rule_set",
                b.rules.as_ref().map(|r| {
                    let mut y = Object::new();
                    y.insert("id", r.set_id.as_str());
                    y.insert("version", r.set_version.as_str());
                    y.insert("content_hash", r.content_hash.to_hex());
                    Value::Object(y)
                }),
            );
            x.insert("catalogue_version", b.catalogue_version.as_str());
            x.insert("catalogue_hash", b.catalogue_hash.to_hex());
            x.insert(
                "rerun",
                "logicproof impact --json --revalidation [--rules] --register <register> <old> <new>: the same inputs and tool versions give the same impact_hash",
            );
            Value::Object(x)
        })
        .collect();
    let mut o = Object::new();
    o.insert("pack_tool", cx.input.tool.as_str());
    o.insert("report_template", lp_report::TEMPLATE_VERSION);
    o.insert("render_version", lp_render::RENDER_VERSION);
    o.insert("changes", Value::Array(changes));
    o.insert(
        "determinism",
        "The pack is a pure function of the recorded release: generating it again from the same records gives byte-identical files and the same pack id. Times come from recorded events, never from the clock at generation.",
    );
    f.add(
        "elements/EP-13-reproducibility.json",
        "EP-13",
        "json",
        None,
        cx.element("EP-13", o),
    )
}

// ------------------------------------------------------------------ EP-14

fn ep14(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut pg = cx.page("pack-annex-title");
    pg.notice("pack-notice");
    pg.p("pack-annex-intro");
    for row in crate::annex::rows() {
        pg.raw(&format!(
            "<h2>{}</h2>",
            esc(&format!(
                "{} \u{2014} {}",
                row.elements,
                element_titles(row.elements)
            ))
        ));
        for c in &row.cites {
            pg.raw(&format!("<h3>{}</h3>", esc(c.anchor)));
            if c.text.is_empty() {
                pg.raw(&format!("<p class=\"muted\">{}</p>", esc(c.source)));
            } else {
                pg.quote(c.text, c.source);
            }
        }
        let role = pg.t(row.role_id);
        let still = pg.t(row.still_id);
        let lr = pg.t("pack-annex-does");
        let ls = pg.t("pack-annex-still");
        pg.raw(&format!(
            "<table><caption>{}</caption><tbody><tr><th scope=\"row\">{lr}</th><td>{role}</td></tr><tr><th scope=\"row\">{ls}</th><td>{still}</td></tr></tbody></table>",
            esc(row.elements)
        ));
    }
    pg.h2("pack-annex-disclaimer");
    pg.raw(&format!("<p lang=\"en\">{}</p>", esc(DISCLAIMER)));
    f.add(
        &cx.html_name("EP-14-annex"),
        "EP-14",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

fn element_titles(ids: &str) -> String {
    ids.split(", ")
        .filter_map(|id| ELEMENTS.iter().find(|(e, _)| *e == id).map(|(_, t)| *t))
        .collect::<Vec<_>>()
        .join("; ")
}

// ------------------------------------------------------------------ EP-15

fn ep15(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut keys: BTreeMap<String, PublicKey> = BTreeMap::new();
    keys.insert(cx.pack_key.key_id(), *cx.pack_key);
    for p in cx.prepared {
        keys.insert(p.record_key.key_id(), p.record_key);
        if let Some(k) = p.approval_key {
            keys.insert(k.key_id(), k);
        }
    }
    let mut list_keys = Vec::new();
    for (id, k) in &keys {
        let short: String = id
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(32)
            .collect();
        let path = format!("keys/{short}.pub.pem");
        f.add(&path, "EP-15", "public-key", None, k.to_pem().into_bytes())?;
        let mut x = Object::new();
        x.insert("key_id", id.as_str());
        x.insert("file", path.as_str());
        x.insert("pack_key", *id == cx.pack_key.key_id());
        list_keys.push(Value::Object(x));
    }
    let mut o = Object::new();
    o.insert("manifest", lp_evidence::pack::MANIFEST_JSON);
    o.insert("signed_statement", lp_evidence::pack::MANIFEST_DSSE);
    o.insert("predicate_type", lp_evidence::pack::pack_type());
    o.insert("keys", Value::Array(list_keys));
    o.insert(
        "release_audit_anchor",
        cx.input.release.audit_anchor.as_ref().map(|a| {
            let mut x = Object::new();
            x.insert("seq", uint(a.seq));
            x.insert("entry_hash", a.entry_hash.as_str());
            Value::Object(x)
        }),
    );
    o.insert(
        "note",
        "manifest.json lists every file of the pack with its SHA-256; manifest.dsse.json is a DSSE envelope (Ed25519) over an in-toto Statement whose subjects are manifest.json and every listed file. Verify with: logicproof verify-pack --pubkey <pack key> <pack>. Check the pack key against a copy obtained separately from the manufacturer; the keys carried in keys/ are vouched for by the pack signature only. release_audit_anchor names the audit-log entry that recorded the release (null for releases made with the CLI).",
    );
    f.add(
        "elements/EP-15-anchor.json",
        "EP-15",
        "json",
        None,
        cx.element("EP-15", o),
    )
}

// ------------------------------------------------------------------ EP-17

fn sanitize(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_start_matches('.');
    let s: String = s.chars().take(80).collect();
    if s.is_empty() { "file".to_owned() } else { s }
}

fn ext_of(origin: &str, fallback: &str) -> String {
    origin
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or_else(|| fallback.to_owned())
}

fn ep17(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let mut entries = Vec::new();
    let mut rows = Vec::new();
    for (i, l) in cx.input.logic.iter().enumerate() {
        let stem = l
            .origin
            .rsplit('/')
            .next()
            .unwrap_or(&l.origin)
            .rsplit_once('.')
            .map_or(l.origin.as_str(), |(s, _)| s);
        let (ext, kind) = match l.kind {
            LogicKind::Source => (ext_of(&l.origin, "txt"), "source"),
            LogicKind::Svg => ("svg".to_owned(), "svg"),
            LogicKind::Export => (ext_of(&l.origin, "bin"), "export"),
        };
        let path = format!("logic/{:04}-{}.{ext}", i + 1, sanitize(stem));
        f.add(&path, "EP-17", kind, None, l.bytes.clone())?;
        let h = sha256(&l.bytes).to_hex();
        let mut x = Object::new();
        x.insert("file", path.as_str());
        x.insert("origin", l.origin.as_str());
        x.insert("kind", l.kind.as_str());
        x.insert("size", uint(l.bytes.len() as u64));
        x.insert("sha256", h.as_str());
        entries.push(Value::Object(x));
        rows.push(vec![
            code(&path),
            esc(&l.origin),
            esc(l.kind.as_str()),
            code(&h),
        ]);
    }
    let mut o = Object::new();
    o.insert("location", "logic/");
    o.insert("source", cx.input.logic_source.as_str());
    o.insert("files", Value::Array(entries));
    o.insert(
        "note",
        "Human-readable programming logic of the final version (Art. 10(3), Annex IV Part A (m): to be made available on a reasoned request). Know-how-protected blocks are not readable and are not included in readable form.",
    );
    f.add(
        "elements/EP-17-logic-archive.json",
        "EP-17",
        "json",
        None,
        cx.element("EP-17", o),
    )?;
    let mut pg = cx.page("pack-logic-title");
    pg.p(match cx.input.logic_source {
        crate::LogicSource::CliRendered => "pack-logic-cli",
        crate::LogicSource::ServerExports => "pack-logic-server",
        crate::LogicSource::ServerRendered => "pack-logic-server-rendered",
    });
    pg.table(
        "pack-logic-files",
        &[
            "pack-col-path",
            "pack-col-origin",
            "pack-col-kind",
            "pack-col-sha256",
        ],
        &rows,
        "pack-none",
    );
    f.add(
        &cx.html_name("EP-17-logic-archive"),
        "EP-17",
        "html",
        None,
        pg.finish(cx.pack_id),
    )
}

// ------------------------------------------------------------------ reading aids

/// The manual signature check in `VERIFY.md` (PK-13): DSSE PAE as in the DSSE protocol
/// (<https://github.com/secure-systems-lab/dsse/blob/master/protocol.md>, read 2026-12-16),
/// Ed25519 with `openssl pkeyutl -rawin`, then the signed subjects against the files. The
/// test `verify_md_openssl_commands_check_the_signature` runs exactly this text.
pub(crate) const OPENSSL_CHECK: &str = r#"KEY=/path/to/pack-public-key.pem
W=$(mktemp -d)
jq -j '.payloadType' manifest.dsse.json > "$W/type"
jq -j '.payload' manifest.dsse.json | base64 -d > "$W/payload"
jq -j '.signatures[0].sig' manifest.dsse.json | base64 -d > "$W/sig"
{ printf 'DSSEv1 %d ' "$(wc -c < "$W/type")"; cat "$W/type"
  printf ' %d ' "$(wc -c < "$W/payload")"; cat "$W/payload"; } > "$W/pae"
openssl pkeyutl -verify -pubin -inkey "$KEY" -rawin -in "$W/pae" -sigfile "$W/sig"
jq -r '.subject[] | "\(.digest.sha256)  \(.name)"' "$W/payload" | sha256sum --strict -c -
jq -r '.subject[].name' "$W/payload" | LC_ALL=C sort > "$W/signed"
find . -type f ! -path ./manifest.dsse.json | sed 's|^\./||' | LC_ALL=C sort > "$W/present"
diff "$W/signed" "$W/present"
"#;

fn reading_aids(cx: &Ctx<'_>, f: &mut Files) -> Result<(), PackError> {
    let t = |id: &str| cx.cat.text(cx.lang, id);
    let mut md = String::new();
    let _ = writeln!(md, "# {}\n", t("pack-verify-md-title"));
    let _ = writeln!(
        md,
        "{}\n",
        cx.cat.fmt(
            cx.lang,
            "pack-verify-md-intro",
            &[
                ("pack", Arg::from(cx.pack_id)),
                ("release", Arg::from(cx.input.release.label.as_str())),
            ]
        )
    );
    let _ = writeln!(md, "{}\n", t("pack-verify-md-steps"));
    let _ = writeln!(
        md,
        "```\nlogicproof verify-pack --pubkey <{}> {}\n```\n",
        t("pack-verify-md-key"),
        cx.pack_id
    );
    let _ = writeln!(md, "{}\n", t("pack-verify-md-sums"));
    let _ = writeln!(md, "```\nsha256sum -c SHA256SUMS\n```\n");
    let _ = writeln!(md, "## {}\n", t("pack-verify-md-openssl-title"));
    let _ = writeln!(md, "{}\n", t("pack-verify-md-openssl"));
    let _ = writeln!(md, "```sh\n{OPENSSL_CHECK}```\n");
    let _ = writeln!(md, "{}\n", t("pack-verify-md-start"));
    let _ = writeln!(md, "{}", t("pack-notice"));
    f.add("VERIFY.md", PACK_ELEMENT, "guide", None, md.into_bytes())?;
    let mut sums = String::new();
    for (p, b) in &f.bytes {
        let _ = writeln!(sums, "{}  {p}", sha256(b).to_hex());
    }
    f.add("SHA256SUMS", PACK_ELEMENT, "text", None, sums.into_bytes())
}
