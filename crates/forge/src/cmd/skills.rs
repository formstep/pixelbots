//! Compare paired observations offline. The command neither runs a model
//! nor interprets a case name, a check or a skill as executable code.

use anyhow::{Context, ensure};
use clap::Subcommand;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum SkillCommand {
    /// Compare recorded baseline and candidate results in a local JSON file.
    Evaluate { file: PathBuf },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    case: String,
    should_read: bool,
    baseline: Observation,
    candidate: Observation,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    read: bool,
    tokens: Option<u64>,
    checks: BTreeMap<String, bool>,
}

#[derive(Default, Debug)]
struct Score {
    passed: usize,
    missed: usize,
    false_activations: usize,
    tokens: Option<u128>,
}

impl Score {
    fn add(&mut self, observed: &Observation, expected: bool) {
        self.missed += usize::from(expected && !observed.read);
        self.false_activations += usize::from(!expected && observed.read);
        self.passed += observed.checks.values().filter(|&&ok| ok).count();
    }
}

#[derive(Default, Debug)]
struct Comparison {
    baseline: Score,
    candidate: Score,
    checks: usize,
    failures: Vec<String>,
}

fn compare(cases: &[Case]) -> anyhow::Result<Comparison> {
    let mut names = BTreeSet::new();
    let mut report = Comparison::default();
    ensure!(
        cases.iter().any(|case| case.should_read) && cases.iter().any(|case| !case.should_read),
        "include at least one use case and one near miss"
    );
    for case in cases {
        let name = case.case.trim();
        ensure!(
            !name.is_empty() && names.insert(name),
            "case names must be distinct and nonempty"
        );
        let (before, after) = (&case.baseline, &case.candidate);
        ensure!(
            !before.checks.is_empty() && before.checks.keys().eq(after.checks.keys()),
            "both observations must cover the same nonempty set of checks for {name}"
        );
        report.baseline.add(before, case.should_read);
        report.candidate.add(after, case.should_read);
        report.checks += before.checks.len();
        if after.read != case.should_read {
            let issue = if after.read {
                "false activation"
            } else {
                "missed use"
            };
            report.failures.push(format!("{name} — {issue}"));
        }
        for (check, &passed) in &after.checks {
            ensure!(!check.trim().is_empty(), "name each check");
            if !passed {
                let issue = if before.checks[check] {
                    "regression"
                } else {
                    "still failing"
                };
                report.failures.push(format!("{name} — {issue} in {check}"));
            }
        }
    }
    report.baseline.tokens = cases
        .iter()
        .map(|c| c.baseline.tokens.map(u128::from))
        .sum();
    report.candidate.tokens = cases
        .iter()
        .map(|c| c.candidate.tokens.map(u128::from))
        .sum();
    Ok(report)
}

pub fn run(SkillCommand::Evaluate { file }: SkillCommand) -> anyhow::Result<()> {
    let bytes = std::fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;
    let cases: Vec<Case> = serde_json::from_slice(&bytes).context("invalid skill evaluation")?;
    let report = compare(&cases)?;
    for (label, score) in [
        ("Baseline", report.baseline),
        ("Candidate", report.candidate),
    ] {
        let tokens = score
            .tokens
            .map_or_else(|| "unknown".to_string(), |n| n.to_string());
        println!(
            "{label}   {}/{} checks passed   {} missed uses   {} false activations   {tokens} tokens",
            score.passed, report.checks, score.missed, score.false_activations
        );
    }
    for failure in &report.failures {
        println!("{}", forge::text::clean(failure));
    }
    ensure!(
        report.failures.is_empty(),
        "the candidate failed one or more checks"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn examples() -> Vec<Case> {
        serde_json::from_str(include_str!("../../../../docs/guide/skill-evaluation.json")).unwrap()
    }

    #[test]
    fn reports_selection_and_outcomes_separately_and_keeps_regressions_visible() {
        let mut cases = examples();
        let report = compare(&cases).unwrap();
        assert_eq!((report.baseline.passed, report.candidate.passed), (2, 3));
        assert_eq!(
            (report.baseline.tokens, report.candidate.tokens),
            (Some(730), Some(800))
        );
        assert!(report.failures.is_empty());
        cases[0].candidate.read = false;
        cases[0].candidate.tokens = None;
        cases[1].candidate.read = true;
        cases[1]
            .candidate
            .checks
            .insert("retains_internal_context".into(), false);
        let report = compare(&cases).unwrap();
        assert_eq!(report.candidate.tokens, None);
        assert_eq!(
            (report.candidate.missed, report.candidate.false_activations),
            (1, 1)
        );
        assert_eq!(report.failures.len(), 3);
        assert!(report.failures[2].contains("regression"));
    }

    #[test]
    fn incomplete_or_mismatched_cases_cannot_pass() {
        let mut cases = examples();
        assert!(compare(&cases[..1]).is_err());
        cases[0].candidate.checks.clear();
        assert!(compare(&cases).is_err());
        let mut cases = examples();
        cases[1].case = cases[0].case.clone();
        assert!(compare(&cases).is_err());
    }
}
