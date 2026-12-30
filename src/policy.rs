//! Tri-state policy assertions over a completed `ScanReport`.
//!
//! Pass = the property was checked and held. Fail = the property was checked
//! and was violated. Unknown = the property cannot be decided for this input
//! (an unrecognized pattern, or incomplete lexical coverage because some files
//! failed to decode). Unknown is never silently turned into Pass.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::model::*;

/// True when lexical coverage is incomplete: some files failed to decode,
/// or some files contain unterminated lexical constructs (strings, block
/// comments, raw strings, guillemets) that hide the remainder of the file.
/// Absence of a finding cannot be asserted on such input.
fn coverage_incomplete(report: &ScanReport) -> bool {
    !report.file_errors.is_empty() || !report.lex_diagnostics.is_empty()
}

/// "sorry" sums the two sorry-family kinds (Sorry + SorryInInstance).
fn pattern_count(report: &ScanReport, pat: &str) -> Option<(String, u64)> {
    let norm = pat.trim().to_ascii_lowercase();
    if norm.is_empty() {
        return None;
    }
    if norm == "sorry" {
        let n = report.count_of(HazardKind::Sorry) as u64
            + report.count_of(HazardKind::SorryInInstance) as u64;
        return Some((String::from("sorry"), n));
    }
    match HazardKind::from_name(&norm) {
        Some(h) => {
            let n = report.count_of(h) as u64;
            Some((h.as_str().to_string(), n))
        }
        None => None,
    }
}

/// Assert that a named hazard pattern has zero findings.
///
/// Recognized patterns are the hazard-kind names accepted by
/// `HazardKind::from_name` (plus the alias spellings it accepts, and `sorry`
/// which sums Sorry + SorryInInstance). An unrecognized pattern returns
/// Unknown rather than guessing.
pub fn assert_no_pattern(report: &ScanReport, pat: &str) -> Assertion {
    let raw = pat.trim();
    let target = raw.to_string();
    if raw.is_empty() {
        return Assertion::unknown("assert_no_pattern", target, "empty pattern");
    }
    match pattern_count(report, raw) {
        None => Assertion::unknown(
            "assert_no_pattern",
            target,
            format!("unrecognized pattern '{}'", raw),
        ),
        Some((label, count)) => {
            if count > 0 {
                Assertion::fail(
                    "assert_no_pattern",
                    target,
                    Some(count),
                    Some(0),
                    format!("{} '{}' finding(s) in scanned Lean source", count, label),
                )
            } else if coverage_incomplete(report) {
                Assertion::unknown(
                    "assert_no_pattern",
                    target,
                    "lexical coverage is incomplete (files failed to decode or contain unterminated literals), so absence cannot be asserted",
                )
            } else {
                Assertion::pass(
                    "assert_no_pattern",
                    target,
                    Some(0),
                    Some(0),
                    format!(
                        "no '{}' findings found by the lexical scan (heuristic; not a proof of absence of hidden behavior)",
                        label
                    ),
                )
            }
        }
    }
}

/// Assert that the hazard closure (distinct source lines with at least one
/// active finding, excluding the report-only `set_option` relaxation flood)
/// is <= bound.
///
/// This is a lexical line-level review-surface bound, NOT a semantic
/// dependency closure.
pub fn assert_closure_bound(report: &ScanReport, bound: u64) -> Assertion {
    let target = format!("hazard_closure_lines<=({})", bound);
    let observed = report.hazard_closure_lines();
    if observed > bound {
        Assertion::fail(
            "assert_closure_bound",
            target,
            Some(observed),
            Some(bound),
            format!(
                "hazard closure = {} distinct source line(s) with >= 1 active finding (excluding set_option) exceeds bound {} (lexical line-level review-surface bound, not a semantic dependency closure)",
                observed, bound
            ),
        )
    } else if coverage_incomplete(report) {
        Assertion::unknown(
            "assert_closure_bound",
            target,
            format!(
                "lexical coverage is incomplete (files failed to decode or contain unterminated literals); observed closure {} may be incomplete (bound {})",
                observed, bound
            ),
        )
    } else {
        Assertion::pass(
            "assert_closure_bound",
            target,
            Some(observed),
            Some(bound),
            format!(
                "hazard closure = {} distinct source line(s) with >= 1 active finding (excluding set_option) <= bound {} (lexical line-level review-surface bound, not a semantic dependency closure)",
                observed, bound
            ),
        )
    }
}

/// Assert that the input contains no eval-capable construct: eval, run_cmd,
/// elab, macro, native_decide, implemented_by, extern, unsafe, env_mutation,
/// io_process. SetOption is excluded (report-only build-trust relaxation, not
/// an eval-capable construct). Pass is heuristic only and does not rule out
/// behavior hidden behind unexpanded macros/imports.
pub fn forbid_eval_guarantee(report: &ScanReport) -> Assertion {
    let target = String::from("eval_capable");
    let mut total = 0u64;
    let mut parts: Vec<String> = Vec::new();
    for h in HazardKind::ALL {
        if h.is_eval_capable() {
            let c = report.count_of(*h) as u64;
            if c > 0 {
                total += c;
                parts.push(format!("{}={}", h.as_str(), c));
            }
        }
    }
    if total > 0 {
        Assertion::fail(
            "forbid_eval_guarantee",
            target,
            Some(total),
            Some(0),
            format!(
                "eval-capable findings present: {} (reported, never executed by this scanner)",
                parts.join(", ")
            ),
        )
    } else if coverage_incomplete(report) {
        Assertion::unknown(
            "forbid_eval_guarantee",
            target,
            "lexical coverage is incomplete (files failed to decode or contain unterminated literals)",
        )
    } else {
        Assertion::pass(
            "forbid_eval_guarantee",
            target,
            Some(0),
            Some(0),
            "no eval-capable construct found by lexical scan (heuristic; does not rule out hidden behavior behind macros, elabs, imports, or constructs not in the hazard list)",
        )
    }
}
