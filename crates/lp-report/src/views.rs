//! Language-specific views for the web diff page (`logicproof.report-views/1`, RP-08): per
//! change a side-by-side text diff of the old and new value (SVG plus its table rows), per
//! diagram the side-by-side network view. The web app shows the SVG as an image and the rows
//! as the table alternative. Not hashed and not signed: it is a presentation of the report,
//! whose hash it carries.

use lp_canon::{Object, Value, to_canonical_bytes};
use lp_i18n::Lang;
use lp_render::View;

use crate::html::change_label;
use crate::{Report, ReportError, VIEWS_SCHEMA, field, list, opt_text, text};

fn view_value(v: &View) -> Value {
    let mut o = Object::new();
    o.insert("title", v.title.as_str());
    o.insert("desc", v.desc.as_str());
    o.insert("svg", v.svg.as_str());
    if let Some(n) = &v.note {
        o.insert("note", n.as_str());
    }
    let rows = v
        .rows
        .iter()
        .map(|r| {
            let mut x = Object::new();
            if let Some(s) = r.side {
                x.insert("side", s.as_str());
            }
            x.insert("element", r.element.as_str());
            x.insert("kind", r.kind.as_str());
            x.insert("detail", r.detail.as_str());
            x.insert("mark", r.mark.as_str());
            Value::Object(x)
        })
        .collect();
    o.insert("rows", Value::Array(rows));
    Value::Object(o)
}

pub(crate) fn render(r: &Report, lang: Lang) -> Result<Vec<u8>, ReportError> {
    let imp = r.result.impact();
    let changes = list(field(imp, "diff").unwrap_or(&Value::Null), "changes");
    let mut out = Vec::new();
    for (i, ch) in changes.iter().enumerate() {
        let (old, new) = (opt_text(ch, "value_old"), opt_text(ch, "value_new"));
        let label = change_label(ch);
        let mut o = Object::new();
        o.insert("id", text(ch, "id"));
        o.insert("element", label.as_str());
        o.insert("categories", Value::Array(list(ch, "categories").to_vec()));
        if old.is_some() || new.is_some() {
            let v = lp_render::render_text_diff(
                old.unwrap_or(""),
                new.unwrap_or(""),
                &label,
                lang,
                &format!("c{}", i + 1),
            )
            .map_err(|e| ReportError::Internal(e.0))?;
            o.insert("view", view_value(&v));
        }
        out.push(Value::Object(o));
    }
    let mut diagrams = Vec::new();
    for (i, d) in r.diagrams.iter().enumerate() {
        let v = lp_render::render_network_diff(
            d.old.as_ref(),
            d.new.as_ref(),
            &d.unit,
            d.network,
            lang,
            &format!("dg{}", i + 1),
        )
        .map_err(|e| ReportError::Internal(e.0))?;
        let mut o = Object::new();
        o.insert("unit", d.unit.as_str());
        o.insert("network", d.network);
        o.insert("view", view_value(&v));
        diagrams.push(Value::Object(o));
    }
    let mut o = Object::new();
    o.insert("schema", VIEWS_SCHEMA);
    o.insert("lang", lang.as_str());
    o.insert("report_sha256", r.report_sha256().to_hex());
    o.insert("impact_hash", r.result.impact_hash.to_hex());
    o.insert("changes", Value::Array(out));
    o.insert("diagrams", Value::Array(diagrams));
    Ok(to_canonical_bytes(&Value::Object(o)))
}
