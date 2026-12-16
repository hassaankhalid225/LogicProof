//! `GET /api/v1/projects/{pid}/analyses/{aid}/report?format=…&lang=…`: the change impact
//! record of an analysis (`lp-report`, ADR-0035). A child module of `api`, so it uses the same
//! authentication, project-role check (anyone who may read the analysis) and audit helpers.
//!
//! The report is built from what the server stores: the result document, and for an approved
//! analysis the signed record and approval statement, verified with the server key before use
//! (a failed check is an error, never a report). The server does not parse vendor files
//! (ADR-0029), so server reports carry text diffs of the changed elements but no LAD/FBD
//! diagrams; `logicproof report --old … --new …` adds those.
//!
//! Formats: `html` (default; download), `json`, `sarif` (downloads) and `views` (the
//! language-specific diff views the web diff page shows inline). `pdf` answers 501 with the
//! documented reason. Downloads are audited as `export` like the other downloads.

use axum::extract::{Path as UrlPath, RawQuery, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use lp_canon::Object;
use lp_i18n::Lang;
use lp_report::{Format, HistoryStep, RecordInput, Report, ResultInput, ServerApproval, Workflow};

use super::{
    ApiResult, Shared, analysis_of, audit, caller, internal, person, problem, read_roles, save,
};
use crate::Inner;
use crate::store::Analysis;

/// What the endpoint can answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Report(Format),
    Views,
}

fn query(raw: Option<&str>) -> ApiResult<(Kind, Lang)> {
    let mut kind = Kind::Report(Format::Html);
    let mut lang = Lang::En;
    for pair in raw.unwrap_or("").split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        match k {
            "format" if v == "views" => kind = Kind::Views,
            "format" => {
                kind = Kind::Report(Format::parse(v).ok_or_else(|| {
                    problem(
                        StatusCode::BAD_REQUEST,
                        "report.format",
                        "format must be html, json, sarif or views",
                    )
                })?);
            }
            "lang" => {
                lang = Lang::parse(v).ok_or_else(|| {
                    problem(
                        StatusCode::BAD_REQUEST,
                        "report.lang",
                        "lang must be en or de",
                    )
                })?;
            }
            _ => {
                return Err(problem(
                    StatusCode::BAD_REQUEST,
                    "report.query",
                    "unknown query parameter (format, lang)",
                ));
            }
        }
    }
    Ok((kind, lang))
}

fn who(inner: &Inner, id: &str) -> String {
    let p = person(inner, id);
    format!("{} ({})", p.display_name, p.actor_id)
}

fn workflow(inner: &Inner, a: &Analysis) -> Workflow {
    Workflow {
        title: a.title.clone(),
        status: a.status.as_str().to_owned(),
        author: who(inner, &a.author_id),
        created_at: a.created_at.clone(),
        history: a
            .history
            .iter()
            .map(|h| HistoryStep {
                at: h.at.clone(),
                actor: who(inner, &h.actor_id),
                action: h.action.clone(),
                role: h.role.map(|r| r.as_str().to_owned()),
                status: h.status.as_str().to_owned(),
                reason: h.reason.clone(),
            })
            .collect(),
        approval: a.approval.as_ref().map(|p| ServerApproval {
            approver: who(inner, &p.approver_id),
            role: p.role.as_str().to_owned(),
            at: p.at.clone(),
            reason: p.reason.clone(),
            record_hash: p.record_hash.clone(),
            key_id: p.key_id.clone(),
            policy: p.policy.clone(),
            approval_sha256: p.approval_sha256.clone(),
        }),
    }
}

fn report_error(e: &lp_report::ReportError) -> super::ApiError {
    match e {
        lp_report::ReportError::PdfUnavailable => problem(
            StatusCode::NOT_IMPLEMENTED,
            "report.pdf-unavailable",
            e.to_string(),
        ),
        // Stored inputs that do not check out are a server-side integrity problem.
        _ => internal(format!("report: {e}")),
    }
}

/// Builds the report of a stored analysis.
fn build(s: &Shared, inner: &Inner, a: &Analysis) -> ApiResult<Report> {
    let bytes = s.objects.get(&a.result_sha256).map_err(internal)?;
    let result = ResultInput::parse(&bytes).map_err(|e| report_error(&e))?;
    let mut rep = Report::new(env!("CARGO_PKG_VERSION"), result);
    if let Some(ap) = &a.approval {
        let rb = s.objects.get(&ap.record_sha256).map_err(internal)?;
        let rec = RecordInput::read(&rb, Some(&s.public_key)).map_err(|e| report_error(&e))?;
        rep = rep.with_record(rec).map_err(|e| report_error(&e))?;
        if let Some(k) = &ap.approval_sha256 {
            let ab = s.objects.get(k).map_err(internal)?;
            rep.add_approval(&ab, Some(&s.public_key))
                .map_err(|e| report_error(&e))?;
        }
    }
    rep.workflow = Some(workflow(inner, a));
    Ok(rep)
}

pub(super) async fn download_report(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid)): UrlPath<(String, String)>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Response> {
    let (kind, lang) = query(raw.as_deref())?;
    let mut inner = s.lock();
    let c = caller(&s, &mut inner, &headers, false)?;
    read_roles(&inner, &c, &pid)?;
    let a = analysis_of(&inner, &pid, &aid)?.clone();
    let rep = build(&s, &inner, &a)?;
    let format = match kind {
        Kind::Views => {
            let bytes = rep.views(lang).map_err(|e| report_error(&e))?;
            let mut res = axum::body::Body::from(bytes).into_response();
            res.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            return Ok(res);
        }
        Kind::Report(f) => f,
    };
    let bytes = rep.render(format, lang).map_err(|e| report_error(&e))?;
    let mut d = Object::new();
    d.insert("project", pid.as_str());
    d.insert("what", "change impact report");
    d.insert("format", format.as_str());
    d.insert("lang", lang.as_str());
    d.insert("report_sha256", rep.report_sha256().to_hex());
    let h = lp_canon::sha256(&bytes);
    audit(
        &s,
        &mut inner,
        &c.actor_id,
        "export",
        ("report", &aid, h),
        d,
    )?;
    // The seal names the log head (M8 re-check N-05): re-seal the unchanged state.
    save(&s, &mut inner)?;
    let name = format!("{aid}.report.{}.{}", lang.as_str(), format.extension());
    let mut res = axum::body::Body::from(bytes).into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.media_type()),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{name}\""))
            .unwrap_or_else(|_| HeaderValue::from_static("attachment")),
    );
    Ok(res)
}
