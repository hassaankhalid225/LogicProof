//! `logicproof`: the LogicProof command-line interface.
//!
//! Two modes (ARCHITECTURE §13.3):
//! - **Local (laptop) mode:** full analysis in-process with the same crates as the analyzer,
//!   so laptop and server results have the same output hash.
//! - **Client mode:** `logicproof --server https://… push|fetch|status` with a scoped token.
//!
//! Outputs: canonical JSON, SARIF 2.1.0 and an HTML report. Exit codes per FR-080.
//!
//! Status: `--version`, `--help`, `ir` (lower one ST/SCL file to IR, M1; SimaticML and
//! SIMATIC SD `.s7dcl`/`.s7res`, M2; a folder as one linked project), `inventory` and
//! `safety boundary|suggest|check` and `slice` (M4), `diff` and `impact` (M5), `keygen`,
//! `record`, `verify` and `audit` (M6-lite) exist.
#![forbid(unsafe_code)]

mod bundle;
mod cache;
mod change;
mod evidence;
mod ir;
mod pack;
mod project;
mod render;
mod report;
mod rules;
mod safety;
mod slice;

use std::process::ExitCode;

const HELP: &str = "\
logicproof: flags which safety functions a PLC code change may affect and produces
evidence for review by a qualified person.

USAGE:
    logicproof [--version | --help]
    logicproof ir [OPTIONS] <file>     lower an ST/SCL, SimaticML, SIMATIC SD or L5X file to IR
                                       (see `logicproof ir --help`)
    logicproof ir [OPTIONS] <folder>   link a folder of exports into one project
    logicproof inventory [--json] <folder>
                                       list, hash and classify every file of a folder
    logicproof safety boundary|suggest|check [OPTIONS] <folder>
                                       safety boundary, draft safety-function suggestions,
                                       register check (see `logicproof safety --help`)
    logicproof slice [OPTIONS] <folder>
                                       slices of criteria, witness paths and the
                                       standard-to-safety feeder trace (see
                                       `logicproof slice --help`)
    logicproof diff [OPTIONS] <old-folder> <new-folder>
                                       semantic changes between two versions (see
                                       `logicproof diff --help`)
    logicproof impact [OPTIONS] --register <file> <old-folder> <new-folder>
                                       flags which confirmed safety functions the changes
                                       may affect, with evidence (see
                                       `logicproof impact --help`)
    logicproof cache stats|verify|clear [--cache <dir>]
                                       the local result cache of `diff` and `impact` (see
                                       `logicproof cache --help`)
    logicproof rules list|check [OPTIONS] ...
                                       safety rule checks that flag patterns for review (see
                                       `logicproof rules --help`)
    logicproof keygen --out <prefix>   Ed25519 key pair for signing evidence
    logicproof record [OPTIONS] <old-folder> <new-folder>
                                       runs the impact analysis and writes a signed change
                                       record with the reviewer's decision (see
                                       `logicproof record --help`)
    logicproof verify [OPTIONS] --pubkey <file> <record>
                                       checks a change record offline (see
                                       `logicproof verify --help`)
    logicproof report [OPTIONS] --out <file> <result>
                                       change impact record as HTML, JSON or SARIF, EN or DE
                                       (see `logicproof report --help`)
    logicproof render [OPTIONS] <folder> | <old-folder> <new-folder>
                                       SVG of a LAD/FBD network or of its old and new version
                                       side by side (see `logicproof render --help`)
    logicproof audit init|append|verify|checkpoint ...
                                       hash-chained audit log (see `logicproof audit --help`)
    logicproof pack --release <spec> --key <file> --program <folder> --out <path>
                                       release evidence pack with signed manifest (see
                                       `logicproof pack --help`)
    logicproof verify-pack --pubkey <file> <pack-folder | pack.tar>
                                       checks a release evidence pack offline (see
                                       `logicproof verify-pack --help`)
    logicproof verify-bundle --pubkey <file> <bundle-folder>
                                       checks an offline release bundle before installation
                                       (see `logicproof verify-bundle --help`)
    logicproof sign-bundle [OPTIONS] <bundle-folder>
                                       release step: signs a bundle manifest (see
                                       `logicproof sign-bundle --help`)

Status: early. Analysis commands arrive with milestones M1-M6.";

/// Outcome of running the CLI with the given arguments: exit code and text for stdout or stderr.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// Success: text on stdout, exit 0.
    Stdout(String),
    /// Result with findings (blocking diagnostics): text on stdout, exit 1.
    Findings(String),
    /// Usage or I/O error: text on stderr, exit 2.
    Usage(String),
    /// The result was already written to the output writer (streamed); exit 1 with findings,
    /// else 0.
    Written {
        /// Findings to review.
        findings: bool,
    },
}

/// A folder source, or why the folder cannot be used.
type FolderResult = Result<Box<dyn lp_intake::Source>, String>;

/// File-system access of the CLI (injected for tests).
struct Io<'a> {
    /// Reads a file.
    read: &'a dyn Fn(&str) -> std::io::Result<Vec<u8>>,
    /// `None` if the path is not a folder; else the folder as a source.
    folder: &'a dyn Fn(&str) -> Option<FolderResult>,
}

/// Runs the CLI; commands that stream (`slice`) write to `out` and return
/// [`Outcome::Written`], the others return their text.
fn run_to(args: &[String], io: &Io<'_>, out: &mut dyn std::io::Write) -> Outcome {
    match args.first().map(String::as_str) {
        Some("ir") => match args.get(1).map(String::as_str) {
            Some("--help" | "-h") => Outcome::Stdout(ir::USAGE.to_owned()),
            _ => ir::run(args.get(1..).unwrap_or_default(), io),
        },
        Some("inventory") => project::inventory(args.get(1..).unwrap_or_default(), io),
        Some("safety") => safety::run(args.get(1..).unwrap_or_default(), io),
        Some("slice") => slice::run(args.get(1..).unwrap_or_default(), io, out),
        Some("diff") => change::diff(args.get(1..).unwrap_or_default(), io),
        Some("impact") => change::impact(args.get(1..).unwrap_or_default(), io),
        Some("rules") => rules::run(args.get(1..).unwrap_or_default(), io),
        Some("cache") => cache::run(args.get(1..).unwrap_or_default()),
        Some("keygen") => evidence::keygen(args.get(1..).unwrap_or_default()),
        Some("record") => evidence::record(args.get(1..).unwrap_or_default(), io),
        Some("verify") => evidence::verify(args.get(1..).unwrap_or_default(), io),
        Some("report") => report::run(args.get(1..).unwrap_or_default(), io),
        Some("render") => render::run(args.get(1..).unwrap_or_default(), io),
        Some("audit") => evidence::audit(args.get(1..).unwrap_or_default(), io),
        Some("sign-bundle") => bundle::sign(args.get(1..).unwrap_or_default()),
        Some("verify-bundle") => bundle::verify(args.get(1..).unwrap_or_default()),
        Some("pack") => pack::run(args.get(1..).unwrap_or_default(), io),
        Some("verify-pack") => pack::verify(args.get(1..).unwrap_or_default(), io),
        Some("--version" | "-V") => {
            Outcome::Stdout(format!("logicproof {}", env!("CARGO_PKG_VERSION")))
        }
        None | Some("--help" | "-h") => Outcome::Stdout(HELP.to_owned()),
        Some(other) => Outcome::Usage(format!("logicproof: unknown argument: {other}\n\n{HELP}")),
    }
}

/// Runs the CLI with the output collected: a streamed result becomes [`Outcome::Stdout`] or
/// [`Outcome::Findings`] with the text `main` would have printed (without the final newline,
/// as `println!` adds it).
#[cfg(test)]
fn run(args: &[String], io: &Io<'_>) -> Outcome {
    let mut buf = Vec::new();
    match run_to(args, io, &mut buf) {
        Outcome::Written { findings } => {
            let mut text = String::from_utf8(buf).unwrap_or_default();
            text.pop();
            if findings {
                Outcome::Findings(text)
            } else {
                Outcome::Stdout(text)
            }
        }
        o => o,
    }
}

/// The real file system: a path is a folder if it is a directory or a link to one (a link is
/// then rejected by `FsSource::new`: links are never followed).
fn fs_folder(path: &str) -> Option<FolderResult> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let is_dir = meta.is_dir()
        || (meta.file_type().is_symlink() && std::fs::metadata(path).is_ok_and(|m| m.is_dir()));
    is_dir
        .then(|| lp_intake::FsSource::new(path).map(|s| Box::new(s) as Box<dyn lp_intake::Source>))
}

#[allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "binary entry point"
)]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    cache::set_defaults(cache::defaults_from(
        std::env::var_os("LOGICPROOF_CACHE").as_deref(),
        cache::user_cache_root(),
    ));
    let io = Io {
        read: &|p| std::fs::read(p),
        folder: &fs_folder,
    };
    let stdout = std::io::stdout();
    let mut out = std::io::BufWriter::new(stdout.lock());
    match run_to(&args, &io, &mut out) {
        Outcome::Written { findings } => {
            if findings {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Outcome::Stdout(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Outcome::Findings(text) => {
            println!("{text}");
            ExitCode::from(1)
        }
        Outcome::Usage(text) => {
            eprintln!("{text}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_files(_: &str) -> std::io::Result<Vec<u8>> {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file"))
    }

    fn no_folder(_: &str) -> Option<FolderResult> {
        None
    }

    fn with_read(args: &[String], read: &dyn Fn(&str) -> std::io::Result<Vec<u8>>) -> Outcome {
        super::run(
            args,
            &Io {
                read,
                folder: &no_folder,
            },
        )
    }

    fn run(args: &[String]) -> Outcome {
        with_read(args, &no_files)
    }

    fn run_with(args: &[&str], name: &str, text: &str) -> Outcome {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let name = name.to_owned();
        let bytes = text.as_bytes().to_vec();
        with_read(&args, &move |p: &str| {
            if p == name {
                Ok(bytes.clone())
            } else {
                Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file"))
            }
        })
    }

    const FB: &str = "FUNCTION_BLOCK \"Fb\"\nVAR_INPUT a : BOOL; END_VAR\nVAR_OUTPUT q : BOOL; END_VAR\nBEGIN\n  #q := #a AND NOT #q;\nEND_FUNCTION_BLOCK\n";

    #[test]
    fn ir_prints_canonical_json_deterministically() {
        let a = run_with(&["ir", "fb.scl"], "fb.scl", FB);
        let b = run_with(&["ir", "fb.scl"], "fb.scl", FB);
        assert_eq!(a, b);
        let Outcome::Stdout(text) = a else {
            panic!("expected success, got {a:?}")
        };
        assert!(lp_canon::is_canonical(text.as_bytes()).unwrap());
        assert!(text.contains("\"unit.sem\""));
    }

    #[test]
    fn ir_hashes_ignore_comments_and_layout() {
        let other = FB
            .replace("BEGIN\n", "BEGIN // start\n")
            .replace("  #q", "#q");
        let a = run_with(&["ir", "--hashes", "fb.scl"], "fb.scl", FB);
        let b = run_with(&["ir", "--hashes", "fb.scl"], "fb.scl", &other);
        assert_eq!(a, b);
        let c = run_with(
            &["ir", "--hashes", "fb.scl"],
            "fb.scl",
            &FB.replace("AND NOT", "OR NOT"),
        );
        assert_ne!(a, c);
    }

    #[test]
    fn ir_reports_blocking_diagnostics_with_exit_1() {
        let broken = FB.replace("#q := #a AND NOT #q;", "#q := #a AND ;");
        assert!(matches!(
            run_with(&["ir", "fb.scl"], "fb.scl", &broken),
            Outcome::Findings(_)
        ));
    }

    #[test]
    fn ir_dump_and_errors() {
        let Outcome::Stdout(d) = run_with(&["ir", "--dump", "fb.scl"], "fb.scl", FB) else {
            panic!("dump")
        };
        assert!(d.contains("#q := and(#a, not(#q))"), "{d}");
        assert!(matches!(run(&["ir".into()]), Outcome::Usage(_)));
        assert!(matches!(
            run(&["ir".into(), "missing.scl".into()]),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run(&["ir".into(), "--dump".into(), "--hashes".into(), "x".into()]),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run(&["ir".into(), "--help".into()]),
            Outcome::Stdout(_)
        ));
    }

    fn run_files(args: &[&str], files: &[(&str, &str)]) -> Outcome {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let files: Vec<(String, Vec<u8>)> = files
            .iter()
            .map(|(n, t)| ((*n).to_owned(), t.as_bytes().to_vec()))
            .collect();
        with_read(&args, &move |p: &str| {
            files
                .iter()
                .find(|(n, _)| n == p)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no file"))
        })
    }

    const SD: &str = "{ S7_Optimized := \"TRUE\"; S7_PreferredLanguage := \"LAD\" }\nFUNCTION_BLOCK \"Fb\"\n    VAR a : Bool; q : Bool; END_VAR\n    { S7_Language := \"LAD\"; S7_NetworkTitle := \"MLC_1\" }\n    NETWORK\n        RUNG wire#powerrail\n            Contact( #a )\n            Coil( #q )\n        END_RUNG\n    END_NETWORK\nEND_FUNCTION_BLOCK\n";
    const RES: &str = "MultiLingualTexts:\n  - id: MLC_1\n    en-US: Latch\n";

    #[test]
    fn ir_reads_simatic_sd_files() {
        let Outcome::Stdout(json) = run_files(&["ir", "fb.s7dcl"], &[("fb.s7dcl", SD)]) else {
            panic!("s7dcl json")
        };
        assert!(lp_canon::is_canonical(json.as_bytes()).unwrap());
        assert!(json.contains("\"kind\":\"folded\""), "{json}");
        let Outcome::Stdout(dump) = run_files(
            &["ir", "--dump", "--res", "fb.s7res", "fb.s7dcl"],
            &[("fb.s7dcl", SD), ("fb.s7res", RES)],
        ) else {
            panic!("s7dcl dump")
        };
        assert!(dump.contains("title[en-US] Latch"), "{dump}");
        assert!(dump.contains("folded"), "{dump}");
        assert!(!dump.contains("sd-graphical-provisional"), "{dump}");
        let Outcome::Stdout(dump) = run_files(
            &["ir", "--dump", "fb.s7dcl"],
            &[("fb.s7dcl", &SD.replace("Coil( #q )", "S_Coil( #q )"))],
        ) else {
            panic!("s7dcl dump (outside the documented subset)")
        };
        assert!(dump.contains("sd-graphical-provisional"), "{dump}");
        let a = run_files(&["ir", "--hashes", "fb.s7dcl"], &[("fb.s7dcl", SD)]);
        let b = run_files(
            &["ir", "--hashes", "fb.s7dcl"],
            &[("fb.s7dcl", &SD.replace("Contact( #a )", "Contact(#a) // c"))],
        );
        assert_eq!(a, b);
        let Outcome::Stdout(res) = run_files(&["ir", "--dump", "fb.s7res"], &[("fb.s7res", RES)])
        else {
            panic!("s7res")
        };
        assert!(res.contains("text MLC_1 [en-US] Latch"), "{res}");
        assert!(matches!(
            run_files(&["ir", "x.s7res"], &[("x.s7res", "Other: 1\n")]),
            Outcome::Findings(_)
        ));
        assert!(matches!(
            run_files(&["ir", "--body", "fb.s7dcl"], &[("fb.s7dcl", SD)]),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run_files(&["ir", "--res", "fb.s7res", "fb.scl"], &[("fb.scl", FB)]),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run_files(
                &["ir", "--res", "missing.s7res", "fb.s7dcl"],
                &[("fb.s7dcl", SD)]
            ),
            Outcome::Usage(_)
        ));
    }

    /// A minimal synthetic SimaticML block: one LAD network `#q := #a AND NOT #b`.
    fn simatic(negated: bool) -> String {
        let neg = if negated {
            "<Part Name=\"Contact\" UId=\"24\"><Negated Name=\"operand\"/></Part>"
        } else {
            "<Part Name=\"Contact\" UId=\"24\"/>"
        };
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Document><Engineering version=\"V19\"/>\
             <SW.Blocks.FC ID=\"0\"><AttributeList><Interface><Sections xmlns=\"http://www.siemens.com/automation/Openness/SW/Interface/v5\">\
             <Section Name=\"Input\"><Member Name=\"a\" Datatype=\"Bool\"/><Member Name=\"b\" Datatype=\"Bool\"/></Section>\
             <Section Name=\"Output\"><Member Name=\"q\" Datatype=\"Bool\"/></Section></Sections></Interface>\
             <Name>Fc</Name><ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList><ObjectList>\
             <SW.Blocks.CompileUnit ID=\"1\" CompositionName=\"CompileUnits\"><AttributeList><NetworkSource>\
             <FlgNet xmlns=\"http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5\"><Parts>\
             <Access Scope=\"LocalVariable\" UId=\"21\"><Symbol><Component Name=\"a\"/></Symbol></Access>\
             <Access Scope=\"LocalVariable\" UId=\"22\"><Symbol><Component Name=\"b\"/></Symbol></Access>\
             <Access Scope=\"LocalVariable\" UId=\"23\"><Symbol><Component Name=\"q\"/></Symbol></Access>\
             <Part Name=\"Contact\" UId=\"25\"/>{neg}<Part Name=\"Coil\" UId=\"26\"/></Parts><Wires>\
             <Wire UId=\"30\"><Powerrail/><NameCon UId=\"25\" Name=\"in\"/></Wire>\
             <Wire UId=\"31\"><IdentCon UId=\"21\"/><NameCon UId=\"25\" Name=\"operand\"/></Wire>\
             <Wire UId=\"32\"><NameCon UId=\"25\" Name=\"out\"/><NameCon UId=\"24\" Name=\"in\"/></Wire>\
             <Wire UId=\"33\"><IdentCon UId=\"22\"/><NameCon UId=\"24\" Name=\"operand\"/></Wire>\
             <Wire UId=\"34\"><NameCon UId=\"24\" Name=\"out\"/><NameCon UId=\"26\" Name=\"in\"/></Wire>\
             <Wire UId=\"35\"><IdentCon UId=\"23\"/><NameCon UId=\"26\" Name=\"operand\"/></Wire>\
             </Wires></FlgNet></NetworkSource><ProgrammingLanguage>LAD</ProgrammingLanguage></AttributeList>\
             </SW.Blocks.CompileUnit></ObjectList></SW.Blocks.FC></Document>\n"
        )
    }

    #[test]
    fn ir_reads_simaticml_by_extension_and_by_content() {
        let xml = simatic(true);
        let Outcome::Stdout(d) = run_with(&["ir", "--dump", "fc.xml"], "fc.xml", &xml) else {
            panic!("dump")
        };
        assert!(d.contains("#q := and(#a, not(#b)) "), "{d}");
        assert!(d.contains("uid[26,21,22,23,24,25]"), "{d}");
        // Detected by content without the `.xml` extension.
        let by_content = run_with(&["ir", "--hashes", "export"], "export", &xml);
        let by_ext = run_with(&["ir", "--hashes", "fc.xml"], "fc.xml", &xml);
        assert_eq!(by_content, by_ext);
        let Outcome::Stdout(json) = run_with(&["ir", "fc.xml"], "fc.xml", &xml) else {
            panic!("json")
        };
        assert!(lp_canon::is_canonical(json.as_bytes()).unwrap());
        // A changed contact changes the hash; renumbered UIds do not.
        let other = run_with(&["ir", "--hashes", "fc.xml"], "fc.xml", &simatic(false));
        assert_ne!(by_ext, other);
        let renumbered = xml.replace("UId=\"2", "UId=\"7");
        assert_eq!(
            by_ext,
            run_with(&["ir", "--hashes", "fc.xml"], "fc.xml", &renumbered)
        );
    }

    #[test]
    fn ir_rejects_hostile_simaticml_with_exit_1() {
        let evil =
            "<!DOCTYPE d [<!ENTITY x SYSTEM \"file:///etc/passwd\">]><Document>&x;</Document>";
        assert!(matches!(
            run_with(&["ir", "e.xml"], "e.xml", evil),
            Outcome::Findings(_)
        ));
    }

    fn run_folder(args: &[&str], files: &[(&str, &str)]) -> Outcome {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let mut m = lp_intake::MemSource::new();
        for (p, t) in files {
            m.file(p, *t);
        }
        super::run(
            &args,
            &Io {
                read: &no_files,
                folder: &move |p: &str| {
                    (p == "proj").then(|| Ok(Box::new(m.clone()) as Box<dyn lp_intake::Source>))
                },
            },
        )
    }

    #[test]
    fn ir_and_inventory_of_a_folder() {
        let files = [
            ("a/fb.scl", FB),
            ("b/fc.xml", &*simatic(true)),
            ("notes.txt", "x"),
        ];
        let Outcome::Stdout(json) = run_folder(&["ir", "proj"], &files) else {
            panic!("folder json")
        };
        assert!(lp_canon::is_canonical(json.as_bytes()).unwrap());
        assert!(json.contains("\"project.sem\""), "{json}");
        assert_eq!(run_folder(&["ir", "proj"], &files), Outcome::Stdout(json));
        let Outcome::Stdout(h) = run_folder(&["ir", "--hashes", "proj"], &files) else {
            panic!("hashes")
        };
        assert!(
            h.lines().nth(1).is_some_and(|l| l.ends_with("project.sem")),
            "{h}"
        );
        assert_eq!(h.lines().count(), 4, "{h}");
        let Outcome::Stdout(inv) = run_folder(&["inventory", "proj"], &files) else {
            panic!("inventory")
        };
        assert!(
            inv.contains("unrecognised  -                 notes.txt"),
            "{inv}"
        );
        let Outcome::Stdout(j) = run_folder(&["inventory", "--json", "proj"], &files) else {
            panic!("inventory json")
        };
        assert!(lp_canon::is_canonical(j.as_bytes()).unwrap());
        let dup = [("a/fb.scl", FB), ("b/fb.scl", FB)];
        assert!(matches!(
            run_folder(&["ir", "proj"], &dup),
            Outcome::Findings(_)
        ));
        assert!(matches!(
            run_folder(&["ir", "--body", "proj"], &files),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run_folder(&["inventory"], &files),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run_folder(&["inventory", "nofolder"], &files),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run_folder(&["inventory", "--help"], &files),
            Outcome::Stdout(_)
        ));
    }

    #[test]
    fn version_prints_package_version() {
        assert_eq!(
            run(&["--version".into()]),
            Outcome::Stdout(format!("logicproof {}", env!("CARGO_PKG_VERSION")))
        );
    }

    #[test]
    fn unknown_argument_is_a_usage_error() {
        assert!(matches!(run(&["--frobnicate".into()]), Outcome::Usage(_)));
    }

    #[test]
    fn help_uses_decision_support_wording() {
        let Outcome::Stdout(text) = run(&[]) else {
            panic!("help must go to stdout")
        };
        assert!(text.contains("flags"));
        for banned in ["certif", "guarantee", "ensures", "proves"] {
            assert!(
                !text.to_lowercase().contains(banned),
                "banned word {banned}"
            );
        }
    }
}
