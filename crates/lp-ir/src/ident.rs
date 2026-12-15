//! Identifiers: stable identity keys (SIK, `IR_SPEC.md` §9.1) and node IDs (NID, §9.2).
//!
//! - A **SIK** identifies a device, unit, declaration, type, task or F-runtime group across
//!   versions. SIKs never contain vendor `UId`s, `ID`s, block numbers or ordinals (IR-25).
//!   Semantic hashes refer to locations by SIK.
//! - A **NID** identifies a node inside one snapshot (network ordinal, `UId`, op index ...). NIDs
//!   are for references and presentation; they never appear in semantic hashes.

use std::fmt;
use std::fmt::Write as _;

/// Percent-encodes one name segment for use inside a SIK or NID.
///
/// IR-27 requires escaping of `/`, `%`, `"` and control characters. This crate also escapes
/// `:` and `.` so that the key grammar (`unit:<ns>::<name>`, `var:<a>.<b>`) stays injective
/// for any segment text (`DESIGN_NOTES.md` D-15). Every escaped byte is written as `%XX` with
/// uppercase hexadecimal digits; all other characters are kept as they are (no Unicode
/// normalisation, IR-04).
pub fn escape_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for c in segment.chars() {
        if matches!(c, '/' | '%' | '"' | ':' | '.') || c.is_control() {
            let mut buf = [0_u8; 4];
            for byte in c.encode_utf8(&mut buf).bytes() {
                let _ = write!(out, "%{byte:02X}");
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A stable identity key (SIK, `IR_SPEC.md` §9.1), kept in its canonical text form.
///
/// Build SIKs only with the constructors, which escape every segment. The order is the byte
/// order of the text form.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sik(String);

impl Sik {
    /// Device: `dev:<name>`.
    pub fn device(name: &str) -> Self {
        Self(format!("dev:{}", escape_segment(name)))
    }

    /// Siemens unit: `dev:<d>/unit:<namespace>::<name>`. Pass `""` when the unit has no
    /// namespace. The unit kind is not part of the key, so an FC→FB change is a kind change of
    /// one unit.
    pub fn siemens_unit(device: &Self, namespace: &str, name: &str) -> Self {
        Self(format!(
            "{device}/unit:{}::{}",
            escape_segment(namespace),
            escape_segment(name)
        ))
    }

    /// L5X program: `dev:<d>/prog:<P>` (`DESIGN_NOTES.md` D-16: the SIK table in §9.1 names
    /// routines only; a program also needs a key because it owns program tags).
    ///
    /// L5X names are matched case-insensitively (IR-05): the caller passes the folded
    /// matching key, and keeps the original spelling in [`Unit::name`](crate::Unit::name).
    pub fn l5x_program(device: &Self, program: &str) -> Self {
        Self(format!("{device}/prog:{}", escape_segment(program)))
    }

    /// L5X routine: `dev:<d>/prog:<P>/routine:<R>` (case folding as for
    /// [`Sik::l5x_program`]).
    pub fn l5x_routine(device: &Self, program: &str, routine: &str) -> Self {
        Self(format!(
            "{}/routine:{}",
            Self::l5x_program(device, program),
            escape_segment(routine)
        ))
    }

    /// L5X Add-On Instruction: `dev:<d>/aoi:<A>`.
    pub fn l5x_aoi(device: &Self, name: &str) -> Self {
        Self(format!("{device}/aoi:{}", escape_segment(name)))
    }

    /// L5X user-defined type: `dev:<d>/udt:<T>`.
    pub fn l5x_udt(device: &Self, name: &str) -> Self {
        Self(format!("{device}/udt:{}", escape_segment(name)))
    }

    /// Declaration inside a unit (or program): `<owner>/var:<seg>.<seg>...`. Segments are
    /// escaped, so a `.` inside a vendor name never splits a path (IR-03).
    pub fn declaration(owner: &Self, path: &[&str]) -> Self {
        let mut out = format!("{owner}/var:");
        for (i, seg) in path.iter().enumerate() {
            if i > 0 {
                out.push('.');
            }
            out.push_str(&escape_segment(seg));
        }
        Self(out)
    }

    /// Global tag (tag-table tag, controller tag): `dev:<d>/tag:<name>`. The tag-table name
    /// is an attribute, so moving a tag between tables does not change its key.
    pub fn tag(device: &Self, name: &str) -> Self {
        Self(format!("{device}/tag:{}", escape_segment(name)))
    }

    /// Type: `dev:<d>/type:<name>`.
    pub fn type_(device: &Self, name: &str) -> Self {
        Self(format!("{device}/type:{}", escape_segment(name)))
    }

    /// Type declared inside a namespace (SIMATIC SD / SCL `NAMESPACE`):
    /// `dev:<d>/type:<namespace>::<name>`; with an empty namespace this is [`Sik::type_`]
    /// (`DESIGN_NOTES.md` D-20). Injective: an escaped root type name never contains `::`.
    pub fn namespaced_type(device: &Self, namespace: &str, name: &str) -> Self {
        if namespace.is_empty() {
            return Self::type_(device, name);
        }
        Self(format!(
            "{device}/type:{}::{}",
            escape_segment(namespace),
            escape_segment(name)
        ))
    }

    /// Task: `dev:<d>/task:<name>`.
    pub fn task(device: &Self, name: &str) -> Self {
        Self(format!("{device}/task:{}", escape_segment(name)))
    }

    /// F-runtime group or safety task: `dev:<d>/rtg:<id>`.
    pub fn runtime_group(device: &Self, id: &str) -> Self {
        Self(format!("{device}/rtg:{}", escape_segment(id)))
    }

    /// The canonical text form.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Sik {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The local part of a NID (`IR_SPEC.md` §9.2).
///
/// Variants are declared in the alphabetical order of their tag letters (`o`, `r`, `s`, `u`),
/// so the derived order is the lexicographic order of the text form, with numbers compared
/// numerically (IR-27).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LocalKey {
    /// `o<op_index>`: an L3 op, by its index in the network's op list.
    Op(u32),
    /// `r<rung>.<element>`: an L5X neutral-text or SD rung element.
    Element {
        /// Rung index.
        rung: u32,
        /// Element index inside the rung.
        index: u32,
    },
    /// `s<a>.<b>...`: an SCL/ST statement by its AST path.
    Stmt(Vec<u32>),
    /// `u<UId>`: a graph node with a vendor `UId`.
    Uid(u64),
}

impl fmt::Display for LocalKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Op(i) => write!(f, "o{i}"),
            Self::Element { rung, index } => write!(f, "r{rung}.{index}"),
            Self::Stmt(path) => {
                f.write_str("s")?;
                for (i, p) in path.iter().enumerate() {
                    if i > 0 {
                        f.write_str(".")?;
                    }
                    write!(f, "{p}")?;
                }
                Ok(())
            }
            Self::Uid(u) => write!(f, "u{u}"),
        }
    }
}

/// A node ID: `<unit SIK>/n<network ordinal>/<local key>` (`IR_SPEC.md` §9.2).
///
/// The derived order is the tuple order (unit SIK text, ordinal, local key), which is the
/// order IR-27 requires for every set of NIDs in outputs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Nid {
    /// The unit that contains the node.
    pub unit: Sik,
    /// 1-based network ordinal.
    pub network: u32,
    /// The node inside the network.
    pub local: LocalKey,
}

impl fmt::Display for Nid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/n{}/{}", self.unit, self.network, self.local)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sik_text_forms() {
        let d = Sik::device("cpu0");
        assert_eq!(d.as_str(), "dev:cpu0");
        let u = Sik::siemens_unit(&d, "", "Main_Safety_RTG1");
        assert_eq!(u.as_str(), "dev:cpu0/unit:::Main_Safety_RTG1");
        let v = Sik::declaration(&u, &["Safety.DataFromStandard", "Estop button 0"]);
        assert_eq!(
            v.as_str(),
            "dev:cpu0/unit:::Main_Safety_RTG1/var:Safety%2EDataFromStandard.Estop button 0"
        );
        assert_eq!(Sik::tag(&d, "a/b").as_str(), "dev:cpu0/tag:a%2Fb");
        assert_eq!(
            Sik::l5x_routine(&d, "MainProgram", "MainRoutine").as_str(),
            "dev:cpu0/prog:MainProgram/routine:MainRoutine"
        );
        assert_eq!(Sik::l5x_aoi(&d, "X").as_str(), "dev:cpu0/aoi:X");
        assert_eq!(Sik::l5x_udt(&d, "T").as_str(), "dev:cpu0/udt:T");
        assert_eq!(Sik::type_(&d, "T").as_str(), "dev:cpu0/type:T");
        assert_eq!(Sik::namespaced_type(&d, "", "T"), Sik::type_(&d, "T"));
        assert_eq!(
            Sik::namespaced_type(&d, "Unit.Part", "T").as_str(),
            "dev:cpu0/type:Unit%2EPart::T"
        );
        assert_eq!(Sik::task(&d, "OB1").as_str(), "dev:cpu0/task:OB1");
        assert_eq!(Sik::runtime_group(&d, "RTG1").as_str(), "dev:cpu0/rtg:RTG1");
    }

    #[test]
    fn escaping_is_injective_for_separators() {
        let d = Sik::device("d");
        // Without escaping ':' these two would both be "unit:a::b::c".
        assert_ne!(
            Sik::siemens_unit(&d, "a::b", "c"),
            Sik::siemens_unit(&d, "a", "b::c")
        );
        // Without escaping '.' these would both be "var:a.b".
        assert_ne!(
            Sik::declaration(&d, &["a.b"]),
            Sik::declaration(&d, &["a", "b"])
        );
        assert_ne!(Sik::namespaced_type(&d, "a", "b"), Sik::type_(&d, "a::b"));
        assert_ne!(Sik::namespaced_type(&d, "a", "b"), Sik::type_(&d, "a.b"));
        assert_eq!(escape_segment("%\"\n\u{7f}ä"), "%25%22%0A%7Fä");
    }

    #[test]
    fn nid_order_is_numeric_and_by_tag_letter() {
        let u = Sik::siemens_unit(&Sik::device("d"), "", "FB1");
        let nid = |network, local| Nid {
            unit: u.clone(),
            network,
            local,
        };
        let mut nids = [
            nid(10, LocalKey::Uid(2)),
            nid(2, LocalKey::Uid(21)),
            nid(2, LocalKey::Uid(3)),
            nid(2, LocalKey::Op(0)),
            nid(2, LocalKey::Stmt(vec![3, 1, 2])),
            nid(2, LocalKey::Element { rung: 1, index: 0 }),
        ];
        nids.sort();
        let text: Vec<String> = nids.iter().map(ToString::to_string).collect();
        assert_eq!(
            text,
            [
                "dev:d/unit:::FB1/n2/o0",
                "dev:d/unit:::FB1/n2/r1.0",
                "dev:d/unit:::FB1/n2/s3.1.2",
                "dev:d/unit:::FB1/n2/u3",
                "dev:d/unit:::FB1/n2/u21",
                "dev:d/unit:::FB1/n10/u2",
            ]
        );
    }
}
