//! A small SVG/XML writer: integer coordinates, escaped text, attributes in the order given.
//! No floating point, no clock, no randomness: the same calls give the same bytes (RD-02).

use std::fmt::Write as _;

/// Escapes text for XML character data and attribute values.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            // Control characters are not allowed in XML 1.0 (except tab, newline, CR).
            c if c.is_control() && c != '\t' && c != '\n' && c != '\r' => out.push('\u{FFFD}'),
            c => out.push(c),
        }
    }
    out
}

/// Shortens text to at most `max` characters, ending with `…` when cut.
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// An SVG document under construction.
#[derive(Debug, Default)]
pub struct Svg {
    out: String,
}

/// An attribute value.
#[derive(Debug, Clone, Copy)]
pub enum A<'a> {
    /// Integer.
    I(i64),
    /// Text (escaped).
    S(&'a str),
}

impl From<i64> for A<'_> {
    fn from(n: i64) -> Self {
        Self::I(n)
    }
}

impl<'a> From<&'a str> for A<'a> {
    fn from(s: &'a str) -> Self {
        Self::S(s)
    }
}

impl Svg {
    /// An empty document.
    pub fn new() -> Self {
        Self::default()
    }

    fn attrs(&mut self, attrs: &[(&str, A<'_>)]) {
        for (k, v) in attrs {
            match v {
                A::I(n) => {
                    let _ = write!(self.out, " {k}=\"{n}\"");
                }
                A::S(s) => {
                    let _ = write!(self.out, " {k}=\"{}\"", escape(s));
                }
            }
        }
    }

    /// `<tag attrs>`.
    pub fn open(&mut self, tag: &str, attrs: &[(&str, A<'_>)]) {
        let _ = write!(self.out, "<{tag}");
        self.attrs(attrs);
        self.out.push('>');
    }

    /// `<tag attrs/>`.
    pub fn empty(&mut self, tag: &str, attrs: &[(&str, A<'_>)]) {
        let _ = write!(self.out, "<{tag}");
        self.attrs(attrs);
        self.out.push_str("/>");
    }

    /// `</tag>` and a newline (keeps diffs of golden files readable).
    pub fn close(&mut self, tag: &str) {
        let _ = writeln!(self.out, "</{tag}>");
    }

    /// `<tag attrs>text</tag>`.
    pub fn leaf(&mut self, tag: &str, attrs: &[(&str, A<'_>)], text: &str) {
        self.open(tag, attrs);
        self.out.push_str(&escape(text));
        let _ = writeln!(self.out, "</{tag}>");
    }

    /// Escaped character data.
    pub fn text(&mut self, text: &str) {
        self.out.push_str(&escape(text));
    }

    /// The document text.
    pub fn finish(self) -> String {
        self.out
    }
}

/// Points of a polyline as the `points` attribute value.
pub fn points(p: &[(i64, i64)]) -> String {
    let mut s = String::new();
    for (i, (x, y)) in p.iter().enumerate() {
        if i > 0 {
            s.push(' ');
        }
        let _ = write!(s, "{x},{y}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_markup_and_control_characters() {
        assert_eq!(
            escape("<a href=\"x\">&'\u{1}"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;\u{FFFD}"
        );
        assert_eq!(clip("abcdef", 4), "abc…");
        assert_eq!(clip("abc", 4), "abc");
    }

    #[test]
    fn writes_elements_in_order() {
        let mut s = Svg::new();
        s.open("g", &[("x", 1.into()), ("t", "a<b".into())]);
        s.empty("rect", &[("width", 2.into())]);
        s.close("g");
        assert_eq!(
            s.finish(),
            "<g x=\"1\" t=\"a&lt;b\"><rect width=\"2\"/></g>\n"
        );
        assert_eq!(points(&[(1, 2), (3, -4)]), "1,2 3,-4");
    }
}
