//! Traceability graph of one safety function (PRD FR-055, F-044; ADR-0039; `DESIGN_NOTES.md`
//! API-17).
//!
//! `GET …/projects/{pid}/analyses/{aid}/trace/{sf}` serves the sensor → logic → actuator graph
//! of safety function `sf` from the stored result document. The graph is computed by the
//! analyzer job (lp-impact IM-23, member `trace` of the result, schema `logicproof.trace/1`);
//! this process only reads it and never parses customer files (ADR-0029). Same access as
//! reading the analysis (`read_roles`: a role on the project; without one `404
//! project.not-found`); not audited, like reading the analysis.
//!
//! Errors: `404 analysis.not-found`, `404 trace.not-available` (a result stored before the
//! graphs existed: re-run the analysis), `404 trace.function-not-found`, `500` for a result
//! whose `trace` member does not have the expected form.

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use lp_api_types::API_BASE;
use serde::Serialize;
use serde_json::Value;

use crate::api::{ApiResult, Shared, analysis_of, caller, internal, problem, read_roles};

/// The trace schema this server serves.
pub(crate) const TRACE_SCHEMA: &str = "logicproof.trace/1";

pub(crate) fn routes() -> Router<Shared> {
    Router::new().route(
        &format!("{API_BASE}/projects/{{pid}}/analyses/{{aid}}/trace/{{sf}}"),
        get(get_trace),
    )
}

/// The graph of one function with the hashes that bind it to the analysis.
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct TraceResponse {
    /// Analysis id.
    pub(crate) analysis_id: String,
    /// `logicproof.trace/1`.
    pub(crate) schema: String,
    /// Analysis version that produced the graph.
    pub(crate) analysis_version: String,
    /// Hash of the impact report the graph belongs to.
    pub(crate) impact_hash: String,
    /// Hash of all graphs of the analysis (`trace_hash` of the result).
    pub(crate) trace_hash: String,
    /// SHA-256 of the stored result document.
    pub(crate) result_sha256: String,
    /// The function's graph (`$defs/function` of the schema).
    pub(crate) function: Value,
}

/// Why a graph cannot be served.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum TraceError {
    /// The result has no `trace` member (stored before FR-055).
    NotAvailable,
    /// No graph for this function.
    FunctionNotFound,
    /// The `trace` member does not have the expected form.
    Malformed(&'static str),
}

/// The graph of function `sf` in a stored result document.
pub(crate) fn function_trace(
    result: &Value,
    aid: &str,
    result_sha256: &str,
    sf: &str,
) -> Result<TraceResponse, TraceError> {
    let Some(trace) = result.get("trace") else {
        return Err(TraceError::NotAvailable);
    };
    let text = |v: &Value, k: &'static str| -> Result<String, TraceError> {
        v.get(k)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or(TraceError::Malformed(k))
    };
    let schema = text(trace, "schema")?;
    if schema != TRACE_SCHEMA {
        return Err(TraceError::Malformed("schema"));
    }
    let impact_hash = text(trace, "impact_hash")?;
    if result.get("impact_hash").and_then(Value::as_str) != Some(impact_hash.as_str()) {
        return Err(TraceError::Malformed("impact_hash"));
    }
    let functions = trace
        .get("functions")
        .and_then(Value::as_array)
        .ok_or(TraceError::Malformed("functions"))?;
    let function = functions
        .iter()
        .find(|f| f.get("id").and_then(Value::as_str) == Some(sf))
        .cloned()
        .ok_or(TraceError::FunctionNotFound)?;
    Ok(TraceResponse {
        analysis_id: aid.to_owned(),
        schema,
        analysis_version: text(trace, "analysis_version")?,
        impact_hash,
        trace_hash: text(result, "trace_hash")?,
        result_sha256: result_sha256.to_owned(),
        function,
    })
}

async fn get_trace(
    State(s): State<Shared>,
    headers: HeaderMap,
    UrlPath((pid, aid, sf)): UrlPath<(String, String, String)>,
) -> ApiResult<Json<TraceResponse>> {
    let key = {
        let mut inner = s.lock();
        let c = caller(&s, &mut inner, &headers, false)?;
        read_roles(&inner, &c, &pid)?;
        analysis_of(&inner, &pid, &aid)?.result_sha256.clone()
    };
    let bytes = s.objects.get(&key).map_err(internal)?;
    let result: Value = serde_json::from_slice(&bytes).map_err(|e| internal(e.to_string()))?;
    match function_trace(&result, &aid, &key, &sf) {
        Ok(t) => Ok(Json(t)),
        Err(TraceError::NotAvailable) => Err(problem(
            StatusCode::NOT_FOUND,
            "trace.not-available",
            "this analysis has no traceability graphs; re-run it to compute them",
        )),
        Err(TraceError::FunctionNotFound) => Err(problem(
            StatusCode::NOT_FOUND,
            "trace.function-not-found",
            "no traceability graph for this safety function in this analysis",
        )),
        Err(TraceError::Malformed(m)) => Err(internal(format!(
            "stored result: trace member {m} has an unexpected form"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn result() -> Value {
        json!({
            "impact_hash": "ab",
            "trace_hash": "cd",
            "trace": {
                "schema": TRACE_SCHEMA,
                "analysis_version": "9",
                "impact_hash": "ab",
                "functions": [{"id": "SF-01", "nodes": []}, {"id": "SF-02", "nodes": [1]}]
            }
        })
    }

    #[test]
    fn serves_the_named_function_with_its_bindings() {
        let t = function_trace(&result(), "A1", "ff", "SF-02").unwrap();
        assert_eq!(t.function, json!({"id": "SF-02", "nodes": [1]}));
        assert_eq!(
            (
                t.schema.as_str(),
                t.impact_hash.as_str(),
                t.trace_hash.as_str()
            ),
            (TRACE_SCHEMA, "ab", "cd")
        );
        assert_eq!(
            (t.analysis_id.as_str(), t.result_sha256.as_str()),
            ("A1", "ff")
        );
    }

    #[test]
    fn unknown_function_and_old_results_are_not_found() {
        assert_eq!(
            function_trace(&result(), "A1", "ff", "SF-09"),
            Err(TraceError::FunctionNotFound)
        );
        let mut old = result();
        old.as_object_mut().unwrap().remove("trace");
        assert_eq!(
            function_trace(&old, "A1", "ff", "SF-01"),
            Err(TraceError::NotAvailable)
        );
    }

    #[test]
    fn a_trace_of_another_report_or_schema_is_rejected() {
        let mut r = result();
        r["impact_hash"] = json!("00");
        assert_eq!(
            function_trace(&r, "A1", "ff", "SF-01"),
            Err(TraceError::Malformed("impact_hash"))
        );
        let mut r = result();
        r["trace"]["schema"] = json!("logicproof.trace/2");
        assert_eq!(
            function_trace(&r, "A1", "ff", "SF-01"),
            Err(TraceError::Malformed("schema"))
        );
        let mut r = result();
        r["trace"]["functions"] = json!({});
        assert_eq!(
            function_trace(&r, "A1", "ff", "SF-01"),
            Err(TraceError::Malformed("functions"))
        );
    }
}
