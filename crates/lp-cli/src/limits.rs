//! `--max-graph-nodes <n>` and `--is-clone-budget <n>` (ADR-0060): the graph size settings
//! `analysis.max_counted_nodes` (ADR-0059, AN-04a) and `analysis.is_clone_budget` (AN-04) of
//! every command that builds a graph (`impact`, `record`, `slice`, `rules check`; `verify`
//! re-runs with the recorded values).
//!
//! A value is a whole number of decimal digits from `AnalysisLimits::MIN` to
//! `AnalysisLimits::MAX`; anything else is a usage error (exit 2) that names the option and
//! the range. Without the options, or with the default values, every output is the same as
//! without the options; other values are named in the output (impact report and record
//! binding `limits`, slice output, text header).

use lp_pipeline::AnalysisLimits;

/// The two options of one command line.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Flags {
    max_counted_nodes: Option<u64>,
    is_clone_budget: Option<u64>,
}

/// `--max-graph-nodes`.
pub(crate) const MAX_GRAPH_NODES: &str = "--max-graph-nodes";
/// `--is-clone-budget`.
pub(crate) const IS_CLONE_BUDGET: &str = "--is-clone-budget";

/// Reads one value: decimal digits only (no sign, no separators), within the range.
pub(crate) fn parse_value(option: &str, text: &str) -> Result<u64, String> {
    let n = if !text.is_empty() && text.len() <= 20 && text.bytes().all(|b| b.is_ascii_digit()) {
        text.parse::<u64>().ok()
    } else {
        None
    };
    n.filter(|v| (AnalysisLimits::MIN..=AnalysisLimits::MAX).contains(v))
        .ok_or_else(|| {
            tr!(
                "cli-limit-invalid",
                option = option,
                value = text,
                min = AnalysisLimits::MIN.to_string(),
                max = AnalysisLimits::MAX.to_string()
            )
        })
}

impl Flags {
    /// Takes `arg` (and its value through `value`) if it is one of the two options; answers
    /// whether it was.
    ///
    /// # Errors
    /// A missing or invalid value, or an option given twice (the message to print).
    pub(crate) fn take(
        &mut self,
        arg: &str,
        value: &mut dyn FnMut(&str) -> Result<String, String>,
    ) -> Result<bool, String> {
        let slot = match arg {
            MAX_GRAPH_NODES => &mut self.max_counted_nodes,
            IS_CLONE_BUDGET => &mut self.is_clone_budget,
            _ => return Ok(false),
        };
        let v = parse_value(arg, &value(arg)?)?;
        if slot.replace(v).is_some() {
            return Err(tr!("cli-given-twice", option = arg));
        }
        Ok(true)
    }

    /// The settings: the given values, the defaults for the others.
    pub(crate) fn limits(&self) -> AnalysisLimits {
        AnalysisLimits {
            max_counted_nodes: self
                .max_counted_nodes
                .unwrap_or(AnalysisLimits::DEFAULT_MAX_COUNTED_NODES),
            is_clone_budget: self
                .is_clone_budget
                .unwrap_or(AnalysisLimits::DEFAULT_IS_CLONE_BUDGET),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn take(args: &[&str]) -> Result<Flags, String> {
        let mut f = Flags::default();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            let mut value = |name: &str| {
                it.next()
                    .map(|s| (*s).to_owned())
                    .ok_or_else(|| tr!("cli-needs-value", option = name))
            };
            assert!(f.take(a, &mut value)?, "{a}");
        }
        Ok(f)
    }

    #[test]
    fn values_in_range_are_taken_and_the_rest_are_defaults() {
        let f = take(&["--max-graph-nodes", "6000000"]).unwrap();
        assert_eq!(
            f.limits(),
            AnalysisLimits {
                max_counted_nodes: 6_000_000,
                ..AnalysisLimits::DEFAULT
            }
        );
        let f = take(&[
            "--is-clone-budget",
            "1000",
            "--max-graph-nodes",
            "100000000",
        ])
        .unwrap();
        assert_eq!(f.limits().is_clone_budget, 1_000);
        assert_eq!(f.limits().max_counted_nodes, 100_000_000);
        assert!(take(&[]).unwrap().limits().is_default());
        // The defaults given explicitly are the defaults (the output does not change).
        assert!(
            take(&[
                "--max-graph-nodes",
                "5000000",
                "--is-clone-budget",
                "5000000"
            ])
            .unwrap()
            .limits()
            .is_default()
        );
        let mut f = Flags::default();
        assert!(!f.take("--mode", &mut |_| Ok(String::new())).unwrap());
    }

    #[test]
    fn zero_absurd_and_malformed_values_are_refused_with_the_range() {
        crate::i18n::set_lang_for_test(lp_i18n::Lang::En);
        for bad in [
            "0",
            "999",
            "100000001",
            "18446744073709551616",
            "-5",
            "+5000",
            "5_000_000",
            "5,000,000",
            "5e6",
            " 5000",
            "",
            "abc",
        ] {
            for opt in [MAX_GRAPH_NODES, IS_CLONE_BUDGET] {
                let e = take(&[opt, bad]).unwrap_err();
                assert_eq!(
                    e,
                    format!(
                        "{opt} needs a whole number from 1000 to 100000000 (digits only), not \"{bad}\""
                    )
                );
            }
        }
        assert_eq!(
            take(&["--max-graph-nodes"]).unwrap_err(),
            "--max-graph-nodes needs a value"
        );
        assert_eq!(
            take(&["--max-graph-nodes", "2000", "--max-graph-nodes", "3000"]).unwrap_err(),
            "--max-graph-nodes given twice"
        );
        crate::i18n::set_lang_for_test(lp_i18n::Lang::De);
        let e = take(&["--is-clone-budget", "0"]).unwrap_err();
        assert!(e.contains("ganze Zahl von 1000 bis 100000000"), "{e}");
        crate::i18n::set_lang_for_test(lp_i18n::Lang::En);
    }
}
