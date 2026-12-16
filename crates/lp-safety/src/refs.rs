//! References to project data in register and hints files (`REGISTER_FORMAT.md` §References).
//!
//! A reference is SCL-like text: a global name (PLC tag or data block) followed by member,
//! index and bit selectors, for example `"estop_ch"`, `"SafeData".out`, `"Cell".rec.speed`,
//! `"Arr"[3]`, `"Word".%X0`. The first segment is resolved against the linked project: a tag
//! with that name or a data block with that (namespace-qualified) name; both, or neither, is an
//! error, never a guess. References are matched exactly (IR-05: Siemens names are
//! case-sensitive).
//!
//! A reference that names an L5X alias tag is rewritten to the alias's ultimate base
//! (`DESIGN_NOTES.md` SB-15, [`crate::class::AliasTable`]): the logic is read with aliases
//! replaced by their base, so only the base location is ever accessed. An alias whose chain
//! does not resolve gives [`RefError::AliasUnresolved`] (fail closed: no criterion, verdict
//! `unknown`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use lp_ir::{Location, Root, Sel, Sik, Type, UnitKind};
use lp_model::ProjectModel;

use crate::class::AliasTable;

/// Maximum length of a reference, in bytes.
pub const MAX_REF_BYTES: usize = 1024;

/// A parsed reference: the global name and the selector path.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ref {
    /// Name of the tag or data block (as written, without quotes).
    pub base: String,
    /// Selectors after the base.
    pub path: Vec<Sel>,
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

struct Cursor<'a> {
    text: &'a str,
    pos: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<char> {
        self.text.get(self.pos..).and_then(|s| s.chars().next())
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn err(&self, what: &str) -> String {
        format!("{what} at byte {}", self.pos)
    }

    fn segment(&mut self) -> Result<String, String> {
        match self.peek() {
            Some('"') => {
                self.bump();
                let start = self.pos;
                loop {
                    match self.bump() {
                        Some('"') => break,
                        Some(c) if c.is_control() => {
                            return Err(self.err("control character in a quoted name"));
                        }
                        Some(_) => {}
                        None => return Err(self.err("unterminated quoted name")),
                    }
                }
                let name = self.text.get(start..self.pos - 1).unwrap_or_default();
                if name.is_empty() {
                    return Err(self.err("empty quoted name"));
                }
                Ok(name.to_owned())
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let start = self.pos;
                while self
                    .peek()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    self.bump();
                }
                Ok(self
                    .text
                    .get(start..self.pos)
                    .unwrap_or_default()
                    .to_owned())
            }
            _ => Err(self.err("expected a name (identifier or \"quoted\")")),
        }
    }

    fn number(&mut self) -> Result<i64, String> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.bump();
        }
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.bump();
        }
        let text = self.text.get(start..self.pos).unwrap_or_default();
        text.parse::<i64>()
            .map_err(|_| self.err("expected an integer index"))
    }
}

/// Parses a reference.
///
/// # Errors
/// A message with the byte position of the first syntax error.
pub fn parse(text: &str) -> Result<Ref, String> {
    if text.len() > MAX_REF_BYTES {
        return Err(format!("longer than {MAX_REF_BYTES} bytes"));
    }
    let mut c = Cursor { text, pos: 0 };
    let base = c.segment()?;
    let mut path = Vec::new();
    while let Some(ch) = c.peek() {
        match ch {
            '.' => {
                c.bump();
                if c.peek() == Some('%') {
                    c.bump();
                    if c.bump() != Some('X') {
                        return Err(c.err("expected %X<bit>"));
                    }
                    let bit = c.number()?;
                    let bit = u32::try_from(bit).map_err(|_| c.err("bit out of range"))?;
                    path.push(Sel::Bit(bit));
                } else {
                    path.push(Sel::Field(c.segment()?));
                }
            }
            '[' => {
                c.bump();
                if c.peek() == Some('*') {
                    c.bump();
                    if c.bump() != Some(']') {
                        return Err(c.err("expected ]"));
                    }
                    path.push(Sel::AnyElem);
                    continue;
                }
                let mut ix = vec![c.number()?];
                loop {
                    match c.bump() {
                        Some(',') => ix.push(c.number()?),
                        Some(']') => break,
                        _ => return Err(c.err("expected , or ]")),
                    }
                }
                path.push(Sel::Elem(ix));
            }
            _ => return Err(c.err("expected . or [ or the end")),
        }
    }
    Ok(Ref { base, path })
}

fn push_segment(out: &mut String, name: &str, force_quotes: bool) -> bool {
    if name.contains('"') || name.chars().any(char::is_control) || name.is_empty() {
        return false;
    }
    if !force_quotes && is_ident(name) {
        out.push_str(name);
    } else {
        out.push('"');
        out.push_str(name);
        out.push('"');
    }
    true
}

/// The text of a reference; `None` if a name cannot be written in the syntax (contains `"`).
/// The base is always quoted; members are quoted only when they are not identifiers.
/// `parse(display(r)) == r` for every displayable reference.
pub fn display(base: &str, path: &[Sel]) -> Option<String> {
    let mut out = String::new();
    if !push_segment(&mut out, base, true) {
        return None;
    }
    for sel in path {
        match sel {
            Sel::Field(f) => {
                out.push('.');
                if !push_segment(&mut out, f, false) {
                    return None;
                }
            }
            Sel::Elem(ix) => {
                let ix: Vec<String> = ix.iter().map(i64::to_string).collect();
                let _ = write!(out, "[{}]", ix.join(","));
            }
            Sel::AnyElem => out.push_str("[*]"),
            Sel::Bit(b) => {
                let _ = write!(out, ".%X{b}");
            }
            Sel::Whole => {}
        }
    }
    Some(out)
}

/// Why a reference does not resolve.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RefError {
    /// Not valid reference syntax.
    Syntax(String),
    /// No tag or data block has this name.
    Unknown(String),
    /// A tag and a data block both have this name.
    Ambiguous(String),
    /// The member path does not exist in the declared type.
    UnknownMember(String),
    /// The name is an alias tag whose chain does not resolve (cycle, too long, undeclared
    /// base; SB-15).
    AliasUnresolved(String),
}

impl RefError {
    /// A short code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Syntax(_) => "syntax",
            Self::Unknown(_) => "unknown-name",
            Self::Ambiguous(_) => "ambiguous-name",
            Self::UnknownMember(_) => "unknown-member",
            Self::AliasUnresolved(_) => "alias-unresolved",
        }
    }

    /// The message.
    pub fn message(&self) -> &str {
        match self {
            Self::Syntax(m)
            | Self::Unknown(m)
            | Self::Ambiguous(m)
            | Self::UnknownMember(m)
            | Self::AliasUnresolved(m) => m,
        }
    }
}

/// A resolved reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    /// The LPIR location.
    pub location: Location,
    /// Set when the member path could not be checked against a type (opaque or missing
    /// type); the location is kept as written.
    pub unchecked: Option<String>,
    /// Set when the reference named an alias tag and was rewritten to its base: the alias
    /// chain as written (`Door_Closed`, `SafeIO:SI.Pt00Data`; SB-15).
    pub alias_chain: Option<Vec<String>>,
}

/// Resolves references against a linked project, and writes locations back as references.
#[derive(Debug, Clone)]
pub struct Resolver<'a> {
    model: &'a ProjectModel,
    tags: BTreeMap<String, Sik>,
    dbs: BTreeMap<String, Sik>,
    aliases: AliasTable,
}

/// The namespace-qualified name of a unit (`N.X`, `lp-model` LM-16).
pub fn qualified_name(u: &lp_ir::Unit) -> String {
    match u.namespace.as_deref() {
        Some(ns) if !ns.is_empty() => format!("{ns}.{}", u.name),
        _ => u.name.clone(),
    }
}

impl<'a> Resolver<'a> {
    /// A resolver over the model's device.
    pub fn new(model: &'a ProjectModel) -> Self {
        let mut tags = BTreeMap::new();
        let mut dbs = BTreeMap::new();
        let mut aliases = AliasTable::default();
        if let Some(dev) = model.project.devices.get(&model.device) {
            aliases = AliasTable::new(dev);
            for (sik, d) in &dev.tags {
                tags.insert(d.name.clone(), sik.clone());
            }
            for (sik, u) in &dev.units {
                if matches!(u.kind, UnitKind::GlobalDb | UnitKind::InstanceDb) {
                    dbs.insert(qualified_name(u), sik.clone());
                }
            }
        }
        Self {
            model,
            tags,
            dbs,
            aliases,
        }
    }

    /// The model.
    pub fn model(&self) -> &'a ProjectModel {
        self.model
    }

    /// Resolves reference text.
    ///
    /// # Errors
    /// [`RefError`] when the text is not a reference, the name is unknown or ambiguous, or the
    /// member path does not exist.
    pub fn resolve_text(&self, text: &str) -> Result<Resolution, RefError> {
        let r = parse(text).map_err(RefError::Syntax)?;
        self.resolve(&r)
    }

    /// Resolves a parsed reference.
    ///
    /// # Errors
    /// As [`Resolver::resolve_text`].
    pub fn resolve(&self, r: &Ref) -> Result<Resolution, RefError> {
        let dev = self.model.project.devices.get(&self.model.device);
        match (self.tags.get(&r.base), self.dbs.get(&r.base)) {
            (Some(_), Some(_)) => Err(RefError::Ambiguous(format!(
                "\"{}\" names both a PLC tag and a data block",
                r.base
            ))),
            (None, None) => Err(RefError::Unknown(format!(
                "no PLC tag or data block named \"{}\" in the project",
                r.base
            ))),
            (Some(tag), None) => {
                if let Some(alias) = self.aliases.aliases.get(tag) {
                    let Some(location) = alias.base_location(&r.path) else {
                        return Err(RefError::AliasUnresolved(format!(
                            "\"{}\" is an alias tag whose base cannot be resolved ({}; alias \
                             chain {}): accesses through it are widened, so no criterion is \
                             produced and the function's verdict is unknown",
                            r.base,
                            alias.base.detail(),
                            alias.chain_text()
                        )));
                    };
                    let Root::Decl { sik } = &location.root else {
                        return Err(RefError::AliasUnresolved(format!(
                            "\"{}\": alias base is not a tag",
                            r.base
                        )));
                    };
                    let unchecked = match dev.and_then(|d| d.tags.get(sik)) {
                        Some(d) => self.check_path(&d.ty, &location.path)?,
                        None => Some("tag-not-found".to_owned()),
                    };
                    return Ok(Resolution {
                        location,
                        unchecked,
                        alias_chain: Some(alias.chain.clone()),
                    });
                }
                let decl = dev.and_then(|d| d.tags.get(tag));
                let unchecked = match decl {
                    Some(d) => self.check_path(&d.ty, &r.path)?,
                    None => Some("tag-not-found".to_owned()),
                };
                Ok(Resolution {
                    location: Location {
                        root: Root::Decl { sik: tag.clone() },
                        path: r.path.clone(),
                    },
                    unchecked,
                    alias_chain: None,
                })
            }
            (None, Some(db)) => {
                let unchecked = self.check_db_path(db, &r.path)?;
                Ok(Resolution {
                    location: Location {
                        root: Root::Db { sik: db.clone() },
                        path: r.path.clone(),
                    },
                    unchecked,
                    alias_chain: None,
                })
            }
        }
    }

    fn check_path(&self, ty: &Type, path: &[Sel]) -> Result<Option<String>, RefError> {
        match self.model.types.member_type(ty, path) {
            Ok(_) => Ok(None),
            Err(reason)
                if reason.starts_with("unknown-member:") || reason == "selector-mismatch" =>
            {
                Err(RefError::UnknownMember(format!(
                    "member path does not match the declared type ({reason})"
                )))
            }
            Err(reason) => Ok(Some(reason)),
        }
    }

    fn check_db_path(&self, db: &Sik, path: &[Sel]) -> Result<Option<String>, RefError> {
        let Some(unit) = self
            .model
            .project
            .devices
            .get(&self.model.device)
            .and_then(|d| d.units.get(db))
        else {
            return Ok(Some("db-not-found".to_owned()));
        };
        let Some((first, rest)) = path.split_first() else {
            return Ok(None);
        };
        let members: &[lp_ir::Declaration] = if unit.kind == UnitKind::InstanceDb {
            match self
                .model
                .aliases
                .instance_dbs
                .get(db)
                .and_then(|fb| self.model.types.fb_interface(fb))
            {
                Some(m) => m,
                None => return Ok(Some("instance-db-fb-unknown".to_owned())),
            }
        } else {
            &unit.interface
        };
        let Sel::Field(name) = first else {
            return Err(RefError::UnknownMember(
                "a data block is accessed by member name first".to_owned(),
            ));
        };
        let Some(decl) = members.iter().find(|d| &d.name == name) else {
            return Err(RefError::UnknownMember(format!(
                "data block \"{}\" has no member {name}",
                unit.name
            )));
        };
        self.check_path(&decl.ty, rest)
    }

    /// The name a location's root is referred to by: tag name or qualified DB name.
    pub fn base_name(&self, loc: &Location) -> Option<String> {
        let dev = self.model.project.devices.get(&self.model.device)?;
        match &loc.root {
            Root::Decl { sik } => dev.tags.get(sik).map(|d| d.name.clone()),
            Root::Db { sik } => dev.units.get(sik).map(qualified_name),
            _ => None,
        }
    }

    /// The reference text of a location, if it has one (tags and data blocks).
    pub fn display(&self, loc: &Location) -> Option<String> {
        display(&self.base_name(loc)?, &loc.path)
    }

    /// The reference text, or the model's display form for locations without a reference
    /// (locals, absolute addresses, pseudo-locations).
    pub fn display_or_fmt(&self, loc: &Location) -> String {
        self.display(loc)
            .unwrap_or_else(|| lp_model::model::fmt_location(loc))
    }
}

/// `true` if two locations may overlap: same root, and one selector path is a prefix of the
/// other (elements compare equal when either is `[*]`). `Top` overlaps everything.
pub fn overlaps(a: &Location, b: &Location) -> bool {
    let top = |l: &Location| {
        matches!(
            l.root,
            Root::Pseudo {
                kind: lp_ir::PseudoKind::Top,
                ..
            }
        )
    };
    if top(a) || top(b) {
        return true;
    }
    if a.root != b.root {
        return false;
    }
    a.path.iter().zip(&b.path).all(|(x, y)| match (x, y) {
        (Sel::AnyElem, Sel::Elem(_) | Sel::AnyElem)
        | (Sel::Elem(_), Sel::AnyElem)
        | (Sel::Whole, _)
        | (_, Sel::Whole) => true,
        _ => x == y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_display_round_trip() {
        for text in [
            "\"estop_ch\"",
            "\"SafeData\".out",
            "\"Cell\".rec.speed",
            "\"Arr\"[3]",
            "\"Arr\"[-1,2].x",
            "\"Arr\"[*]",
            "\"Word\".%X7",
            "\"Ns.DB\".\"member with space\"",
        ] {
            let r = parse(text).unwrap();
            assert_eq!(display(&r.base, &r.path).as_deref(), Some(text), "{text}");
        }
        let bare = parse("estop_ch.a").unwrap();
        assert_eq!(bare.base, "estop_ch");
        assert_eq!(display(&bare.base, &bare.path).unwrap(), "\"estop_ch\".a");
    }

    #[test]
    fn parse_rejects_bad_syntax() {
        for bad in [
            "", " x", "x ", "\"\"", "\"open", "x.", "x[", "x[1", "x[a]", "x.%Y1", "1x", "x..y",
            "x[1]]", "\"a\nb\"",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert!(parse(&"a".repeat(MAX_REF_BYTES + 1)).is_err());
    }

    #[test]
    fn overlap_rules() {
        let d = Sik::device("d");
        let db = Location::db(Sik::siemens_unit(&d, "", "DB"), &["a"]);
        let deeper = db.clone().with(Sel::Field("b".into()));
        assert!(overlaps(&db, &deeper));
        assert!(overlaps(&deeper, &db));
        let other = Location::db(Sik::siemens_unit(&d, "", "DB"), &["c"]);
        assert!(!overlaps(&db, &other));
        assert!(overlaps(&Location::top(), &other));
        let arr = Location::db(Sik::siemens_unit(&d, "", "DB"), &[]);
        assert!(overlaps(
            &arr.clone().with(Sel::Elem(vec![1])),
            &arr.clone().with(Sel::AnyElem)
        ));
        assert!(!overlaps(
            &arr.clone().with(Sel::Elem(vec![1])),
            &arr.with(Sel::Elem(vec![2]))
        ));
    }
}
