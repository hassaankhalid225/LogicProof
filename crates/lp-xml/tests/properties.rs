//! Property tests for `lp-xml`: arbitrary input never panics, and generated well-formed
//! documents round-trip through the reader.
#![allow(clippy::unwrap_used, reason = "test code")]

use std::fmt::Write as _;

use lp_xml::{EventKind, Limits, XmlReader};
use proptest::prelude::*;

/// A tiny element tree used to generate well-formed documents.
#[derive(Debug, Clone)]
enum Node {
    Element {
        name: String,
        attrs: Vec<(String, String)>,
        children: Vec<Node>,
    },
    Text(String),
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn write(node: &Node, out: &mut String) {
    match node {
        Node::Text(t) => out.push_str(&escape(t)),
        Node::Element {
            name,
            attrs,
            children,
        } => {
            out.push('<');
            out.push_str(name);
            for (k, v) in attrs {
                let _ = write!(out, " {k}=\"{}\"", escape(v));
            }
            out.push('>');
            for child in children {
                write(child, out);
            }
            let _ = write!(out, "</{name}>");
        }
    }
}

/// Expected event stream: adjacent text children are merged, empty text is dropped.
fn expected(node: &Node, out: &mut Vec<EventKind>) {
    match node {
        Node::Text(t) => {
            if t.is_empty() {
                return;
            }
            if let Some(EventKind::Text(prev)) = out.last_mut() {
                prev.push_str(t);
            } else {
                out.push(EventKind::Text(t.clone()));
            }
        }
        Node::Element {
            name,
            attrs,
            children,
        } => {
            out.push(EventKind::Start(lp_xml::Element {
                name: name.clone(),
                attributes: attrs
                    .iter()
                    .map(|(k, v)| lp_xml::Attribute {
                        name: k.clone(),
                        value: v.clone(),
                    })
                    .collect(),
            }));
            for child in children {
                expected(child, out);
            }
            out.push(EventKind::End(name.clone()));
        }
    }
}

fn name() -> impl Strategy<Value = String> {
    "[A-Za-z_][A-Za-z0-9_.-]{0,8}"
}

fn text() -> impl Strategy<Value = String> {
    // Printable text including markup characters and non-ASCII, but no CR (normalised away).
    "[ -~äöüß€\u{1F600}\n\t]{0,12}"
}

fn attrs() -> impl Strategy<Value = Vec<(String, String)>> {
    prop::collection::btree_map(name(), "[ -~äöü€]{0,10}", 0..4)
        .prop_map(|m| m.into_iter().collect())
}

fn tree() -> impl Strategy<Value = Node> {
    let leaf = (name(), attrs()).prop_map(|(name, attrs)| Node::Element {
        name,
        attrs,
        children: vec![],
    });
    leaf.prop_recursive(5, 48, 6, |inner| {
        (
            name(),
            attrs(),
            prop::collection::vec(prop_oneof![inner, text().prop_map(Node::Text)], 0..6),
        )
            .prop_map(|(name, attrs, children)| Node::Element {
                name,
                attrs,
                children,
            })
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn arbitrary_bytes_never_panic(input in prop::collection::vec(any::<u8>(), 0..2048)) {
        if let Ok(mut reader) = XmlReader::new(&input, Limits::default()) {
            let mut steps = 0_usize;
            while let Ok(Some(_)) = reader.next_event() {
                steps += 1;
                prop_assert!(steps <= input.len() + 1, "reader must make progress");
            }
        }
    }

    #[test]
    fn arbitrary_markup_never_panics(input in "[<>/!?&;#x=\"' a-z0-9\\[\\]-]{0,512}") {
        if let Ok(mut reader) = XmlReader::new(input.as_bytes(), Limits::default()) {
            while let Ok(Some(_)) = reader.next_event() {}
        }
    }

    #[test]
    fn well_formed_documents_round_trip(root in tree()) {
        let mut doc = String::new();
        write(&root, &mut doc);
        let mut reader = XmlReader::new(doc.as_bytes(), Limits::default()).unwrap();
        let mut got = Vec::new();
        while let Some(event) = reader.next_event().unwrap() {
            got.push(event.kind);
        }
        let mut want = Vec::new();
        expected(&root, &mut want);
        prop_assert_eq!(got, want);
    }
}
