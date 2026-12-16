//! Traceability graph of one safety function (PRD FR-055, F-044; ADR-0039, ADR-0045;
//! `DESIGN_NOTES.md` API-18).
//!
//! `GET …/projects/{pid}/analyses/{aid}/trace/{sf}` serves the sensor → logic → actuator graph
//! of safety function `sf` from the stored result document. The graph is computed by the
//! analyzer job (lp-impact IM-23/IM-24, member `trace` of the result); this process only reads
//! it and never parses customer files (ADR-0029). Same access as reading the analysis
//! (`read_roles`: a role on the project; without one `404 project.not-found`); not audited,
//! like reading the analysis.
//!
//! Stored forms: `logicproof.trace/2` (shared element and connection tables, each function a
//! list of row runs; ADR-0045) and `logicproof.trace/1` (one full graph per function; results
//! stored by earlier versions). Both are answered in the per-function shape of
//! `logicproof.trace/1` (`$defs/function`), so the web page reads one form.
//!
//! Display cap (ADR-0045): a graph with more than [`NODE_LIMIT`] elements or
//! [`EDGE_LIMIT`] connections is answered as a deterministic part of it, with a `truncated`
//! member that counts what is not shown by impact state. Never hidden: elements on the
//! change path or an unchanged-but-affected path, changed, affected or declared elements, and
//! connections on the change path (so the shown part can exceed the limits). Unknown
//! elements come before elements that are not on a change path; within one class the stored
//! order decides. The stored result keeps the whole graph (download the result for it).
//!
//! Errors: `404 analysis.not-found`, `404 trace.not-available` (a result stored before the
//! graphs existed: re-run the analysis), `404 trace.function-not-found`, `500` for a result
//! whose `trace` member does not have the expected form.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use lp_api_types::API_BASE;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::api::{ApiResult, Shared, analysis_of, caller, internal, problem, read_roles};

/// The trace schema of results stored by earlier versions (one graph per function).
pub(crate) const TRACE_SCHEMA_V1: &str = "logicproof.trace/1";
/// The trace schema the analyzer writes now (shared tables, ADR-0045).
pub(crate) const TRACE_SCHEMA_V2: &str = "logicproof.trace/2";

/// Elements shown before the display cap applies (ADR-0045).
pub(crate) const NODE_LIMIT: usize = 250;
/// Connections shown before the display cap applies (ADR-0045).
pub(crate) const EDGE_LIMIT: usize = 1000;

pub(crate) fn routes() -> crate::api::Routes {
    crate::api::Routes::new().route(
        &format!("{API_BASE}/projects/{{pid}}/analyses/{{aid}}/trace/{{sf}}"),
        get(get_trace),
    )
}

/// Counts per impact state.
#[derive(Debug, Serialize, PartialEq, Eq, Default, Clone, Copy)]
pub(crate) struct ImpactCounts {
    pub(crate) affected: usize,
    pub(crate) unknown: usize,
    pub(crate) none: usize,
}

impl ImpactCounts {
    fn add(&mut self, impact: &str) {
        // Anything unexpected counts as unknown, never as none.
        match impact {
            "affected" => self.affected += 1,
            "none" => self.none += 1,
            _ => self.unknown += 1,
        }
    }
}

/// What the display cap left out of a graph.
#[derive(Debug, Serialize, PartialEq, Eq, Clone)]
pub(crate) struct Truncated {
    /// [`NODE_LIMIT`].
    pub(crate) node_limit: usize,
    /// [`EDGE_LIMIT`].
    pub(crate) edge_limit: usize,
    /// Elements of the whole graph.
    pub(crate) nodes_total: usize,
    /// Elements shown.
    pub(crate) nodes_shown: usize,
    /// Connections of the whole graph.
    pub(crate) edges_total: usize,
    /// Connections shown.
    pub(crate) edges_shown: usize,
    /// Elements not shown, by impact state.
    pub(crate) hidden_nodes: ImpactCounts,
    /// Connections not shown, by impact state.
    pub(crate) hidden_edges: ImpactCounts,
}

/// The graph of one function with the hashes that bind it to the analysis.
#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct TraceResponse {
    /// Analysis id.
    pub(crate) analysis_id: String,
    /// The stored form: `logicproof.trace/2`, or `logicproof.trace/1` for older results.
    pub(crate) schema: String,
    /// Analysis version that produced the graph.
    pub(crate) analysis_version: String,
    /// Hash of the impact report the graph belongs to.
    pub(crate) impact_hash: String,
    /// Hash of all graphs of the analysis (`trace_hash` of the result).
    pub(crate) trace_hash: String,
    /// SHA-256 of the stored result document.
    pub(crate) result_sha256: String,
    /// The function's graph (`$defs/function` of `logicproof.trace-1.schema.json`), the shown
    /// part when `truncated` is present.
    pub(crate) function: Value,
    /// Present when the display cap left elements or connections out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) truncated: Option<Truncated>,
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

fn array<'a>(v: &'a Value, k: &'static str) -> Result<&'a Vec<Value>, TraceError> {
    v.get(k)
        .and_then(Value::as_array)
        .ok_or(TraceError::Malformed(k))
}

fn index(v: &Value, len: usize, what: &'static str) -> Result<usize, TraceError> {
    v.as_u64()
        .and_then(|i| usize::try_from(i).ok())
        .filter(|i| *i < len)
        .ok_or(TraceError::Malformed(what))
}

/// The rows a function names by runs `[[first, count], ...]`, in run order.
fn rows<'a>(
    table: &'a [Value],
    runs: &Value,
    what: &'static str,
) -> Result<Vec<&'a Value>, TraceError> {
    let mut out = Vec::new();
    for r in runs.as_array().ok_or(TraceError::Malformed(what))? {
        let (Some(first), Some(n)) = (
            r.get(0).and_then(Value::as_u64),
            r.get(1).and_then(Value::as_u64),
        ) else {
            return Err(TraceError::Malformed(what));
        };
        let end = first.checked_add(n).ok_or(TraceError::Malformed(what))?;
        let rows = usize::try_from(first)
            .ok()
            .zip(usize::try_from(end).ok())
            .and_then(|(a, b)| table.get(a..b))
            .ok_or(TraceError::Malformed(what))?;
        out.extend(rows);
    }
    Ok(out)
}

/// Expands function `f` of a `logicproof.trace/2` member into the per-function shape of
/// `logicproof.trace/1`.
fn expand_v2(trace: &Value, f: &Value) -> Result<Value, TraceError> {
    let ids = array(trace, "ids")?;
    let id = |v: Option<&Value>, what: &'static str| -> Result<Value, TraceError> {
        let i = index(v.ok_or(TraceError::Malformed(what))?, ids.len(), what)?;
        ids.get(i).cloned().ok_or(TraceError::Malformed(what))
    };
    let mut nodes = Vec::new();
    for n in rows(array(trace, "nodes")?, &f["nodes"], "nodes")? {
        let mut n = n
            .as_object()
            .cloned()
            .ok_or(TraceError::Malformed("nodes"))?;
        n.insert("id".into(), id(n.get("id"), "nodes")?);
        nodes.push(Value::Object(n));
    }
    let mut edges = Vec::new();
    for e in rows(array(trace, "edges")?, &f["edges"], "edges")? {
        let mut e = e
            .as_object()
            .cloned()
            .ok_or(TraceError::Malformed("edges"))?;
        e.insert("from".into(), id(e.get("from"), "edges")?);
        e.insert("to".into(), id(e.get("to"), "edges")?);
        edges.push(Value::Object(e));
    }
    let mut o: Map<String, Value> = f
        .as_object()
        .cloned()
        .ok_or(TraceError::Malformed("functions"))?;
    o.remove("node_count");
    o.remove("edge_count");
    o.insert("nodes".into(), Value::Array(nodes));
    o.insert("edges".into(), Value::Array(edges));
    Ok(Value::Object(o))
}

fn text_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

/// Element ids on the function's change path and its unchanged-but-affected paths.
fn path_ids(f: &Value) -> BTreeSet<String> {
    let steps = |p: Option<&Value>| -> Vec<String> {
        p.and_then(|p| p.get("steps"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|s| text_of(s, "node").to_owned())
            .collect()
    };
    let mut out: BTreeSet<String> = steps(f.get("path")).into_iter().collect();
    for u in f
        .get("unchanged_paths")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        out.extend(steps(u.get("path")));
        out.insert(text_of(u, "node").to_owned());
    }
    out
}

/// Which elements the display cap shows: every element of class 0 (evidence), then
/// unknown (class 1) and other (class 2) elements in stored order up to `limit`.
fn select_nodes(nodes: &[Value], on_paths: &BTreeSet<String>, limit: usize) -> Vec<bool> {
    let class = |n: &Value| -> u8 {
        let impact = text_of(n, "impact");
        let evidence = impact == "affected"
            || flag(n, "on_path")
            || flag(n, "unchanged_affected")
            || flag(n, "declared")
            || n.get("changes")
                .and_then(Value::as_array)
                .is_some_and(|c| !c.is_empty())
            || on_paths.contains(text_of(n, "id"));
        if evidence {
            0
        } else if impact == "none" {
            2
        } else {
            1
        }
    };
    let mut keep = vec![false; nodes.len()];
    let mut shown = 0_usize;
    for c in 0..=2_u8 {
        for (k, n) in keep.iter_mut().zip(nodes) {
            if class(n) == c && (c == 0 || shown < limit) {
                *k = true;
                shown += 1;
            }
        }
    }
    keep
}

/// Which connections the display cap shows: those between shown elements, every connection
/// on the change path, then affected, unknown and other ones in stored order up to `limit`.
fn select_edges(edges: &[Value], kept: &BTreeSet<&str>, limit: usize) -> Vec<bool> {
    let rank = |e: &Value| -> u8 {
        if flag(e, "on_path") {
            0
        } else {
            match text_of(e, "impact") {
                "affected" => 1,
                "none" => 3,
                _ => 2,
            }
        }
    };
    let mut keep = vec![false; edges.len()];
    let mut shown = 0_usize;
    for r in 0..=3_u8 {
        for (k, e) in keep.iter_mut().zip(edges) {
            let ends = kept.contains(text_of(e, "from")) && kept.contains(text_of(e, "to"));
            if ends && rank(e) == r && (r == 0 || shown < limit) {
                *k = true;
                shown += 1;
            }
        }
    }
    keep
}

/// Splits `items` into the shown ones and the counts of the hidden ones.
fn split(items: Vec<Value>, keep: &[bool]) -> (Vec<Value>, ImpactCounts) {
    let mut hidden = ImpactCounts::default();
    let mut shown = Vec::new();
    for (x, k) in items.into_iter().zip(keep) {
        if *k {
            shown.push(x);
        } else {
            hidden.add(text_of(&x, "impact"));
        }
    }
    (shown, hidden)
}

/// Applies the display cap to an expanded function graph (ADR-0045): returns what it left
/// out, or `None` when the whole graph is shown.
pub(crate) fn cap(f: &mut Value, node_limit: usize, edge_limit: usize) -> Option<Truncated> {
    let nodes: Vec<Value> = f.get("nodes").and_then(Value::as_array).cloned()?;
    let edges: Vec<Value> = f.get("edges").and_then(Value::as_array).cloned()?;
    if nodes.len() <= node_limit && edges.len() <= edge_limit {
        return None;
    }
    let (nodes_total, edges_total) = (nodes.len(), edges.len());
    let keep = select_nodes(&nodes, &path_ids(f), node_limit);
    let kept: BTreeSet<&str> = nodes
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(n, _)| text_of(n, "id"))
        .collect();
    let ekeep = select_edges(&edges, &kept, edge_limit);
    drop(kept);
    let (out_nodes, hidden_nodes) = split(nodes, &keep);
    let (out_edges, hidden_edges) = split(edges, &ekeep);
    let t = Truncated {
        node_limit,
        edge_limit,
        nodes_total,
        nodes_shown: out_nodes.len(),
        edges_total,
        edges_shown: out_edges.len(),
        hidden_nodes,
        hidden_edges,
    };
    if let Some(o) = f.as_object_mut() {
        o.insert("nodes".into(), Value::Array(out_nodes));
        o.insert("edges".into(), Value::Array(out_edges));
    }
    Some(t)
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
    if schema != TRACE_SCHEMA_V1 && schema != TRACE_SCHEMA_V2 {
        return Err(TraceError::Malformed("schema"));
    }
    let impact_hash = text(trace, "impact_hash")?;
    if result.get("impact_hash").and_then(Value::as_str) != Some(impact_hash.as_str()) {
        return Err(TraceError::Malformed("impact_hash"));
    }
    let functions = array(trace, "functions")?;
    let stored = functions
        .iter()
        .find(|f| f.get("id").and_then(Value::as_str) == Some(sf))
        .ok_or(TraceError::FunctionNotFound)?;
    let mut function = if schema == TRACE_SCHEMA_V2 {
        expand_v2(trace, stored)?
    } else {
        stored.clone()
    };
    let truncated = cap(&mut function, NODE_LIMIT, EDGE_LIMIT);
    Ok(TraceResponse {
        analysis_id: aid.to_owned(),
        schema,
        analysis_version: text(trace, "analysis_version")?,
        impact_hash,
        trace_hash: text(result, "trace_hash")?,
        result_sha256: result_sha256.to_owned(),
        function,
        truncated,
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
                "schema": TRACE_SCHEMA_V1,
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
            (TRACE_SCHEMA_V1, "ab", "cd")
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
        r["trace"]["schema"] = json!("logicproof.trace/9");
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

    /// A `logicproof.trace/2` member: two functions sharing rows.
    fn result_v2() -> Value {
        json!({
            "impact_hash": "ab",
            "trace_hash": "cd",
            "trace": {
                "schema": TRACE_SCHEMA_V2,
                "analysis_version": "9",
                "impact_hash": "ab",
                "ids": ["in:a", "out:q", "unit:A"],
                "nodes": [
                    {"id": 0, "kind": "sensor", "impact": "none"},
                    {"id": 2, "kind": "standard-block", "impact": "affected"},
                    {"id": 2, "kind": "standard-block", "impact": "none"},
                    {"id": 1, "kind": "actuator", "impact": "none"}
                ],
                "edges": [
                    {"from": 0, "to": 2, "impact": "none"},
                    {"from": 2, "to": 1, "impact": "affected"},
                    {"from": 2, "to": 1, "impact": "none"}
                ],
                "functions": [
                    {"id": "SF-01", "node_count": 3, "edge_count": 2,
                     "nodes": [[0, 1], [2, 2]], "edges": [[0, 1], [2, 1]], "notes": []},
                    {"id": "SF-02", "node_count": 3, "edge_count": 2,
                     "nodes": [[0, 2], [3, 1]], "edges": [[0, 2]], "notes": []}
                ]
            }
        })
    }

    #[test]
    fn a_v2_function_expands_to_the_v1_shape() {
        let t = function_trace(&result_v2(), "A1", "ff", "SF-02").unwrap();
        assert_eq!(t.schema, TRACE_SCHEMA_V2);
        assert_eq!(t.truncated, None);
        assert_eq!(
            t.function,
            json!({
                "id": "SF-02",
                "nodes": [
                    {"id": "in:a", "kind": "sensor", "impact": "none"},
                    {"id": "unit:A", "kind": "standard-block", "impact": "affected"},
                    {"id": "out:q", "kind": "actuator", "impact": "none"}
                ],
                "edges": [
                    {"from": "in:a", "to": "unit:A", "impact": "none"},
                    {"from": "unit:A", "to": "out:q", "impact": "affected"}
                ],
                "notes": []
            })
        );
        let t = function_trace(&result_v2(), "A1", "ff", "SF-01").unwrap();
        assert_eq!(t.function["nodes"][1]["impact"], "none");
        assert_eq!(t.function["edges"][1]["from"], "unit:A");
    }

    #[test]
    fn a_damaged_v2_member_is_rejected() {
        for (path, bad) in [
            ("/trace/functions/0/nodes", json!([[2, 5]])),
            ("/trace/functions/0/nodes", json!([[0]])),
            ("/trace/functions/0/edges", json!({})),
            ("/trace/nodes/0/id", json!(7)),
            ("/trace/edges/0/to", json!("unit:A")),
            ("/trace/ids", json!(null)),
        ] {
            let mut r = result_v2();
            *r.pointer_mut(path).unwrap() = bad;
            assert!(
                matches!(
                    function_trace(&r, "A1", "ff", "SF-01"),
                    Err(TraceError::Malformed(_))
                ),
                "{path}"
            );
        }
    }

    /// A function graph with `n` elements: `n - 3` plain blocks (every third unknown), a
    /// changed block on the path, a declared actuator, and edges between neighbours.
    fn big(n: usize) -> Value {
        let mut nodes = vec![
            json!({"id": "unit:changed", "impact": "affected", "on_path": true, "changes": ["c1"]}),
            json!({"id": "out:q", "impact": "none", "declared": true}),
            json!({"id": "unit:ua", "impact": "affected", "unchanged_affected": true}),
        ];
        for i in 3..n {
            let impact = if i % 3 == 0 { "unknown" } else { "none" };
            nodes.push(json!({"id": format!("unit:b{i:04}"), "impact": impact}));
        }
        let mut edges = vec![
            json!({"from": "unit:changed", "to": "out:q", "impact": "affected", "on_path": true}),
        ];
        for i in 4..n {
            edges.push(json!({"from": format!("unit:b{:04}", i - 1), "to": format!("unit:b{i:04}"), "impact": "none"}));
        }
        json!({"id": "SF-01", "nodes": nodes, "edges": edges,
               "path": {"steps": [{"node": "unit:changed"}, {"node": "out:q"}]},
               "unchanged_paths": []})
    }

    #[test]
    fn a_small_graph_is_shown_whole() {
        let mut f = big(20);
        let before = f.clone();
        assert_eq!(cap(&mut f, 20, 100), None);
        assert_eq!(f, before);
    }

    #[test]
    fn the_cap_keeps_the_evidence_and_counts_what_it_hides() {
        let mut f = big(40);
        let t = cap(&mut f, 10, 4).unwrap();
        let ids: Vec<&str> = f["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap())
            .collect();
        // Evidence first (never hidden), then unknown elements in stored order.
        assert_eq!(&ids[..3], ["unit:changed", "out:q", "unit:ua"]);
        assert_eq!(ids.len(), 10);
        assert!(
            f["nodes"].as_array().unwrap()[3..]
                .iter()
                .all(|n| n["impact"] == "unknown")
        );
        assert_eq!((t.nodes_total, t.nodes_shown), (40, 10));
        // 37 plain blocks: 13 unknown (i % 3 == 0), 24 none; 7 unknown shown.
        assert_eq!(
            t.hidden_nodes,
            ImpactCounts {
                affected: 0,
                unknown: 6,
                none: 24
            }
        );
        // The path edge is shown; edges need both ends shown.
        assert_eq!(f["edges"][0]["on_path"], true);
        assert_eq!(t.edges_total, 37);
        assert_eq!(t.edges_shown, f["edges"].as_array().unwrap().len());
        assert_eq!(
            t.hidden_edges.affected + t.hidden_edges.unknown + t.hidden_edges.none,
            t.edges_total - t.edges_shown
        );
        // Deterministic.
        let mut again = big(40);
        assert_eq!(cap(&mut again, 10, 4), Some(t));
        assert_eq!(again, f);
    }

    #[test]
    fn evidence_is_shown_even_above_the_cap_and_unknown_is_never_counted_as_none() {
        let mut f = big(40);
        let t = cap(&mut f, 1, 0).unwrap();
        assert_eq!(t.nodes_shown, 3);
        assert_eq!(t.edges_shown, 1);
        assert_eq!(t.hidden_nodes.unknown, 13);
        let mut odd = big(8);
        odd["nodes"][5]["impact"] = json!("strange");
        let t = cap(&mut odd, 3, 0).unwrap();
        // b0003 and b0006 are unknown, b0005 has a state this server does not know.
        assert_eq!(
            t.hidden_nodes,
            ImpactCounts {
                affected: 0,
                unknown: 3,
                none: 2
            }
        );
    }
}
