//! Core data types, reports, baselines and diff logic.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;

use crate::json::{self, push_json_str};

pub const SCHEMA_SCAN: &str = "lean-trust-scan/scan/v1";
pub const SCHEMA_BASELINE: &str = "lean-trust-scan/baseline/v1";
pub const SCHEMA_DIFF: &str = "lean-trust-scan/diff/v1";
pub const SCHEMA_GUARANTEE: &str = "lean-trust-scan/guarantee/v1";

/// Machine-readable statement of the scanner's own no-execution design.
/// This is a source-level design guarantee about this crate's code, not a
/// formal proof about the scanned artifact.
pub const NO_EXECUTION_JSON: &str = r#"{"executes_artifact_code":false,"invokes_compiler":false,"invokes_shell":false,"invokes_macro_expander":false,"loads_dynamic_libraries":false,"external_dependencies":0,"forbids_unsafe_code":true,"process_spawning_calls":0,"basis":"source-level by construction: zero dependencies, forbid(unsafe_code), and a self-audit test over this crate's src; it is not a kernel sandbox and not a formal proof about the artifact"}"#;

pub fn no_execution_guarantee_json() -> &'static str {
    NO_EXECUTION_JSON
}

pub const DISCLAIMER: &str =
    "Heuristic static triage only. A sorry-free file is NOT known to be sound; \
this is not a trust proof and makes no semantic-adequacy verdict. Findings are lexical signals, \
not kernel-checked facts.";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum HazardKind {
    Sorry,
    SorryInInstance,
    Admit,
    Axiom,
    NativeDecide,
    ImplementedBy,
    Extern,
    Unsafe,
    Macro,
    Elab,
    RunCmd,
    Eval,
    GuardMsgs,
    PrintAxioms,
    DocCommentRequired,
    SimpPanic,
    SorryAx,
    SetOption,
    EnvMutation,
    IoProcess,
    Partial,
}

impl HazardKind {
    pub const ALL: &'static [HazardKind] = &[
        HazardKind::Sorry,
        HazardKind::SorryInInstance,
        HazardKind::Admit,
        HazardKind::Axiom,
        HazardKind::NativeDecide,
        HazardKind::ImplementedBy,
        HazardKind::Extern,
        HazardKind::Unsafe,
        HazardKind::Macro,
        HazardKind::Elab,
        HazardKind::RunCmd,
        HazardKind::Eval,
        HazardKind::GuardMsgs,
        HazardKind::PrintAxioms,
        HazardKind::DocCommentRequired,
        HazardKind::SimpPanic,
        HazardKind::SorryAx,
        HazardKind::SetOption,
        HazardKind::EnvMutation,
        HazardKind::IoProcess,
        HazardKind::Partial,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            HazardKind::Sorry => "sorry",
            HazardKind::SorryInInstance => "sorry_in_instance",
            HazardKind::Admit => "admit",
            HazardKind::Axiom => "axiom",
            HazardKind::NativeDecide => "native_decide",
            HazardKind::ImplementedBy => "implemented_by",
            HazardKind::Extern => "extern",
            HazardKind::Unsafe => "unsafe",
            HazardKind::Macro => "macro",
            HazardKind::Elab => "elab",
            HazardKind::RunCmd => "run_cmd",
            HazardKind::Eval => "eval",
            HazardKind::GuardMsgs => "guard_msgs",
            HazardKind::PrintAxioms => "print_axioms",
            HazardKind::DocCommentRequired => "doc_comment_required",
            HazardKind::SimpPanic => "simp_panic",
            HazardKind::SorryAx => "sorry_ax",
            HazardKind::SetOption => "set_option",
            HazardKind::EnvMutation => "env_mutation",
            HazardKind::IoProcess => "io_process",
            HazardKind::Partial => "partial",
        }
    }

    /// Parse a canonical hazard name or a common alias (case-insensitive).
    pub fn from_name(name: &str) -> Option<HazardKind> {
        let low = name.trim().to_ascii_lowercase();
        let key = low.replace('-', "_");
        match key.as_str() {
            "sorry" => Some(HazardKind::Sorry),
            "sorry_in_instance" | "sorryininstance" => Some(HazardKind::SorryInInstance),
            "admit" => Some(HazardKind::Admit),
            "axiom" | "axiom_decl" | "axiomdecl" => Some(HazardKind::Axiom),
            "native_decide" | "nativedecide" => Some(HazardKind::NativeDecide),
            "implemented_by" | "implementedby" => Some(HazardKind::ImplementedBy),
            "extern" | "extern_attr" => Some(HazardKind::Extern),
            "unsafe" => Some(HazardKind::Unsafe),
            "macro" => Some(HazardKind::Macro),
            "elab" => Some(HazardKind::Elab),
            "run_cmd" | "runcmd" => Some(HazardKind::RunCmd),
            "eval" | "hash_eval" => Some(HazardKind::Eval),
            "guard_msgs" | "guardmsgs" => Some(HazardKind::GuardMsgs),
            "print_axioms" | "printaxioms" => Some(HazardKind::PrintAxioms),
            "doc_comment_required" | "doccommentrequired" | "add_decl_doc" | "adddecldoc" => {
                Some(HazardKind::DocCommentRequired)
            }
            "simp_panic" | "simppanic" | "panic" => Some(HazardKind::SimpPanic),
            "sorry_ax" | "sorryax" => Some(HazardKind::SorryAx),
            "set_option" | "setoption" => Some(HazardKind::SetOption),
            "env_mutation" | "envmutation" | "environment_mutation" => {
                Some(HazardKind::EnvMutation)
            }
            "io_process" | "io.process" | "io.process.exit" | "process.exit" => {
                Some(HazardKind::IoProcess)
            }
            "partial" | "partial_def" | "partialdef" => Some(HazardKind::Partial),
            _ => None,
        }
    }

    /// Macro/Elab/SetOption/IoProcess are report-only (Info); the rest are Warning.
    pub fn severity(self) -> Severity {
        match self {
            HazardKind::Macro
            | HazardKind::Elab
            | HazardKind::SetOption
            | HazardKind::IoProcess => Severity::Info,
            _ => Severity::Warning,
        }
    }

    /// Constructs that can execute code, expand untrusted syntax, or trust
    /// code outside the kernel. Used by `forbid_eval_guarantee`. SetOption is
    /// deliberately excluded: it is a report-only build-trust relaxation, not
    /// an eval-capable construct.
    pub fn is_eval_capable(self) -> bool {
        matches!(
            self,
            HazardKind::Eval
                | HazardKind::RunCmd
                | HazardKind::Macro
                | HazardKind::Elab
                | HazardKind::NativeDecide
                | HazardKind::ImplementedBy
                | HazardKind::Extern
                | HazardKind::Unsafe
                | HazardKind::EnvMutation
                | HazardKind::IoProcess
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Severity {
    Info,
    Warning,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warning => "warning",
        }
    }
}

/// Classification of a `sorry` that occurs inside an instance declaration.
/// This is an additive field on SorryInInstance findings, not a separate
/// hazard kind, so `counts_by_hazard` and `HazardKind::ALL` are unchanged by
/// it (canonical owner: lean-trust-scan).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceClass {
    /// Any `sorry` inside an instance declaration (broad rule; 87 on Challenge).
    InInstance,
    /// A `sorry` preceded by a `;` on the same line inside an instance
    /// declaration (the non-trailing subset; 3 on Challenge).
    NonTrailing,
}

impl InstanceClass {
    pub fn as_str(self) -> &'static str {
        match self {
            InstanceClass::InInstance => "in_instance",
            InstanceClass::NonTrailing => "non_trailing",
        }
    }
}

/// Tri-state outcome of a policy assertion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    Unknown,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Pass => "pass",
            Outcome::Fail => "fail",
            Outcome::Unknown => "unknown",
        }
    }
}

/// A single tri-state policy assertion over a completed scan. Unknown means
/// the property cannot be decided for this input and is never turned into Pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assertion {
    pub policy: String,
    pub target: String,
    pub outcome: Outcome,
    pub observed: Option<u64>,
    pub bound: Option<u64>,
    pub reason: String,
}

impl Assertion {
    pub fn pass(
        policy: &str,
        target: impl Into<String>,
        observed: Option<u64>,
        bound: Option<u64>,
        reason: impl Into<String>,
    ) -> Self {
        Assertion {
            policy: policy.to_string(),
            target: target.into(),
            outcome: Outcome::Pass,
            observed,
            bound,
            reason: reason.into(),
        }
    }

    pub fn fail(
        policy: &str,
        target: impl Into<String>,
        observed: Option<u64>,
        bound: Option<u64>,
        reason: impl Into<String>,
    ) -> Self {
        Assertion {
            policy: policy.to_string(),
            target: target.into(),
            outcome: Outcome::Fail,
            observed,
            bound,
            reason: reason.into(),
        }
    }

    pub fn unknown(policy: &str, target: impl Into<String>, reason: impl Into<String>) -> Self {
        Assertion {
            policy: policy.to_string(),
            target: target.into(),
            outcome: Outcome::Unknown,
            observed: None,
            bound: None,
            reason: reason.into(),
        }
    }

    pub fn is_fail(&self) -> bool {
        self.outcome == Outcome::Fail
    }

    pub fn is_unknown(&self) -> bool {
        self.outcome == Outcome::Unknown
    }

    pub fn write_fields_json(&self, out: &mut String) {
        out.push_str("\"policy\":");
        push_json_str(out, &self.policy);
        out.push_str(",\"target\":");
        push_json_str(out, &self.target);
        out.push_str(",\"outcome\":");
        push_json_str(out, self.outcome.as_str());
        out.push_str(",\"observed\":");
        match self.observed {
            Some(n) => {
                let _ = write!(out, "{}", n);
            }
            None => out.push_str("null"),
        }
        out.push_str(",\"bound\":");
        match self.bound {
            Some(n) => {
                let _ = write!(out, "{}", n);
            }
            None => out.push_str("null"),
        }
        out.push_str(",\"reason\":");
        push_json_str(out, &self.reason);
    }
}

/// A requested policy check (CLI/API level).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicyRequest {
    NoPattern(String),
    ClosureBound(u64),
    ForbidEval,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub hazard: HazardKind,
    pub severity: Severity,
    pub file: String,
    pub line: u32,
    pub col: u32,
    pub start: usize,
    pub end: usize,
    pub snippet: String,
    pub note: String,
    pub option: Option<String>,
    pub value: Option<String>,
    pub use_count: Option<u64>,
    pub reset_extensions: Vec<String>,
    pub mutations: Vec<String>,
    pub fingerprint: String,
    /// For SorryInInstance findings: broad `in_instance` vs the non-trailing
    /// (`; sorry` on the same line) subset. None for all other findings.
    pub instance: Option<InstanceClass>,
}

fn fnv1a_update(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Lexically normalize a path spelling without touching the filesystem:
/// backslashes become `/`, duplicate separators collapse, `.` segments are
/// removed, and `..` segments are folded where possible. Idempotent. This is
/// the canonical spelling used in baseline fingerprints.
pub fn normalize_path_spelling(path: &str) -> String {
    let replaced = path.replace('\\', "/");
    let absolute = replaced.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in replaced.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if let Some(last) = parts.last() {
                    if *last != ".." {
                        parts.pop();
                        continue;
                    }
                }
                if !absolute {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if absolute {
        if joined.is_empty() {
            String::from("/")
        } else {
            format!("/{}", joined)
        }
    } else {
        joined
    }
}

/// Canonicalize an existing fingerprint string (`file:hazard:hash`) by
/// normalizing only its file-path component. Non-fingerprint strings are
/// returned unchanged.
pub fn canonicalize_fingerprint(fp: &str) -> String {
    if let Some((rest, hash)) = fp.rsplit_once(':') {
        if let Some((file, hazard)) = rest.rsplit_once(':') {
            let norm = if file.is_empty() {
                String::from("<source>")
            } else {
                normalize_path_spelling(file)
            };
            return format!("{}:{}:{}", norm, hazard, hash);
        }
    }
    fp.to_string()
}

/// Stable identity of a finding for baseline diffing: normalized file, hazard,
/// and FNV-1a hash of the whitespace-normalized source line (line numbers are
/// deliberately not included so inserting lines does not create spurious
/// regressions).
pub fn fingerprint_of(file: &str, hazard: HazardKind, line_text: &str) -> String {
    let mut h = 0xcbf29ce484222325u64;
    let mut in_ws = false;
    let mut started = false;
    for c in line_text.chars() {
        if c.is_whitespace() {
            if started {
                in_ws = true;
            }
            continue;
        }
        if in_ws {
            h = fnv1a_update(h, b" ");
            in_ws = false;
        }
        started = true;
        let mut buf = [0u8; 4];
        let s = c.encode_utf8(&mut buf);
        h = fnv1a_update(h, s.as_bytes());
    }
    let norm = normalize_path_spelling(file);
    let f = if norm.is_empty() {
        String::from("<source>")
    } else {
        norm
    };
    format!("{}:{}:{:016x}", f, hazard.as_str(), h)
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut truncated = false;
    for (count, c) in s.chars().enumerate() {
        if count >= max {
            truncated = true;
            break;
        }
        out.push(c);
    }
    if truncated {
        out.push_str("...");
    }
    out
}

impl Finding {
    /// Write the JSON object fields without the surrounding braces.
    pub fn write_fields_json(&self, out: &mut String) {
        out.push_str("\"hazard\":");
        push_json_str(out, self.hazard.as_str());
        out.push_str(",\"severity\":");
        push_json_str(out, self.severity.as_str());
        out.push_str(",\"file\":");
        push_json_str(out, &self.file);
        let _ = write!(out, ",\"line\":{},\"col\":{}", self.line, self.col);
        let _ = write!(out, ",\"start\":{},\"end\":{}", self.start, self.end);
        out.push_str(",\"snippet\":");
        push_json_str(out, &self.snippet);
        out.push_str(",\"note\":");
        push_json_str(out, &self.note);
        out.push_str(",\"fingerprint\":");
        push_json_str(out, &self.fingerprint);
        if let Some(c) = &self.instance {
            out.push_str(",\"instance\":");
            push_json_str(out, c.as_str());
        }
        if let Some(opt) = &self.option {
            out.push_str(",\"option\":");
            push_json_str(out, opt);
        }
        if let Some(val) = &self.value {
            out.push_str(",\"value\":");
            push_json_str(out, val);
        }
        if let Some(n) = self.use_count {
            let _ = write!(out, ",\"use_count\":{}", n);
        }
        if !self.reset_extensions.is_empty() {
            out.push_str(",\"reset_extensions\":[");
            for (i, e) in self.reset_extensions.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                push_json_str(out, e);
            }
            out.push(']');
        }
        if !self.mutations.is_empty() {
            out.push_str(",\"mutations\":[");
            for (i, m) in self.mutations.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                push_json_str(out, m);
            }
            out.push(']');
        }
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push('{');
        self.write_fields_json(&mut out);
        out.push('}');
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SuppressionSelector {
    All,
    Kinds(Vec<HazardKind>),
}

impl SuppressionSelector {
    pub fn matches(&self, hazard: HazardKind) -> bool {
        match self {
            SuppressionSelector::All => true,
            SuppressionSelector::Kinds(v) => v.contains(&hazard),
        }
    }
    pub fn names(&self) -> Vec<String> {
        match self {
            SuppressionSelector::All => alloc::vec![String::from("all")],
            SuppressionSelector::Kinds(v) => v.iter().map(|k| k.as_str().to_string()).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suppression {
    /// Line on which the directive comment appears (1-based).
    pub line: u32,
    /// True if the comment line has no code before the comment.
    pub standalone: bool,
    /// Line targeted when the directive is standalone (next code line).
    pub target_line: Option<u32>,
    /// If true, applies to every finding in the file.
    pub file_level: bool,
    pub selector: SuppressionSelector,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuppressionRecord {
    /// File this suppression came from (None for unnamed in-memory scans).
    /// Preserved across `ScanReport::merge` so merged reports keep attribution.
    pub file: Option<String>,
    pub suppression: Suppression,
    pub applied: usize,
}

impl SuppressionRecord {
    pub fn write_fields_json(&self, out: &mut String) {
        let s = &self.suppression;
        out.push_str("\"file\":");
        match &self.file {
            Some(f) => push_json_str(out, f),
            None => out.push_str("null"),
        }
        let _ = write!(out, ",\"line\":{}", s.line);
        out.push_str(",\"scope\":");
        push_json_str(out, if s.file_level { "file" } else { "line" });
        let _ = write!(
            out,
            ",\"standalone\":{},\"target_line\":",
            if s.standalone { "true" } else { "false" }
        );
        match s.target_line {
            Some(t) => {
                let _ = write!(out, "{}", t);
            }
            None => out.push_str("null"),
        }
        out.push_str(",\"selector\":[");
        for (i, n) in s.selector.names().iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(out, n);
        }
        out.push_str("],\"reason\":");
        push_json_str(out, &s.reason);
        let _ = write!(out, ",\"applied\":{}", self.applied);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetOptionMode {
    /// Curated trust/build relaxations (default).
    Relaxations,
    /// Only maxSynthPendingDepth occurrences.
    MaxSynthOnly,
    /// Every set_option occurrence.
    All,
    /// No SetOption findings (option_counts is still recorded).
    Off,
}

impl SetOptionMode {
    pub fn parse(s: &str) -> Option<SetOptionMode> {
        match s.to_ascii_lowercase().as_str() {
            "relaxations" | "relaxation" | "default" => Some(SetOptionMode::Relaxations),
            "max-synth-only" | "maxsynthonly" | "max_synth_only" => {
                Some(SetOptionMode::MaxSynthOnly)
            }
            "all" => Some(SetOptionMode::All),
            "off" | "none" => Some(SetOptionMode::Off),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScanOptions {
    /// Extra ignore patterns (file/dir names or glob patterns).
    pub ignore: Vec<String>,
    /// Built-in ignore list (.git, .lake, target, build, node_modules, ...).
    pub default_ignores: bool,
    /// Extensions scanned during directory walks (default: ["lean"]).
    pub extensions: Vec<String>,
    pub set_option_mode: SetOptionMode,
    /// Optional root directory used to relativize absolute file paths for
    /// stable path-independent display/fingerprints (`--root`). Defaults to
    /// the current working directory for absolute paths under `std`.
    pub root: Option<String>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        ScanOptions {
            ignore: Vec::new(),
            default_ignores: true,
            extensions: alloc::vec![String::from("lean")],
            set_option_mode: SetOptionMode::Relaxations,
            root: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScanReport {
    pub files: usize,
    pub bytes: u64,
    pub lines: u64,
    pub ignored_files: usize,
    pub ignored_dirs: usize,
    pub findings: Vec<Finding>,
    pub suppressed: Vec<Finding>,
    pub suppressions: Vec<SuppressionRecord>,
    pub option_counts: BTreeMap<String, usize>,
    pub counts: BTreeMap<HazardKind, usize>,
    /// Per-file read/encoding failures that were skipped rather than aborting
    /// the whole scan (e.g. non-UTF-8 files in a tree).
    pub file_errors: Vec<String>,
    /// Non-fatal lexical diagnostics (e.g. unterminated literals).
    pub lex_diagnostics: Vec<String>,
    /// Tri-state policy assertions (empty unless policies were requested).
    pub assertions: Vec<Assertion>,
}

impl ScanReport {
    pub fn total_findings(&self) -> usize {
        self.findings.len()
    }

    /// True when lexical coverage is complete: no files failed to decode and
    /// no file contained an unterminated string/comment/raw-string/guillemet
    /// literal that could hide later hazards. Absence of findings cannot be
    /// asserted on an incomplete report.
    pub fn coverage_complete(&self) -> bool {
        self.file_errors.is_empty() && self.lex_diagnostics.is_empty()
    }

    /// Distinct source lines with at least one active finding, excluding the
    /// report-only `set_option` relaxation flood. This is a lexical line-level
    /// review-surface bound, NOT a semantic dependency closure.
    pub fn hazard_closure_lines(&self) -> u64 {
        let mut lines: Vec<u32> = self
            .findings
            .iter()
            .filter(|f| f.hazard != HazardKind::SetOption)
            .map(|f| f.line)
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines.len() as u64
    }

    pub fn run_policy(&self, requests: &[PolicyRequest]) -> Vec<Assertion> {
        requests
            .iter()
            .map(|req| match req {
                PolicyRequest::NoPattern(pat) => crate::policy::assert_no_pattern(self, pat),
                PolicyRequest::ClosureBound(n) => crate::policy::assert_closure_bound(self, *n),
                PolicyRequest::ForbidEval => crate::policy::forbid_eval_guarantee(self),
            })
            .collect()
    }

    pub fn assert_no_pattern(&self, pat: &str) -> Assertion {
        crate::policy::assert_no_pattern(self, pat)
    }

    pub fn assert_closure_bound(&self, bound: u64) -> Assertion {
        crate::policy::assert_closure_bound(self, bound)
    }

    pub fn forbid_eval_guarantee(&self) -> Assertion {
        crate::policy::forbid_eval_guarantee(self)
    }

    pub fn assertions_failed(&self) -> usize {
        self.assertions.iter().filter(|a| a.is_fail()).count()
    }

    pub fn assertions_unknown(&self) -> usize {
        self.assertions.iter().filter(|a| a.is_unknown()).count()
    }

    /// Aggregated policy outcome: any Fail -> Fail; else any Unknown -> Unknown;
    /// else Pass (including the no-assertions case).
    pub fn policy_summary(&self) -> Outcome {
        if self.assertions.iter().any(|a| a.is_fail()) {
            Outcome::Fail
        } else if self.assertions.iter().any(|a| a.is_unknown()) {
            Outcome::Unknown
        } else {
            Outcome::Pass
        }
    }

    pub fn recompute_counts(&mut self) {
        self.counts.clear();
        for f in &self.findings {
            *self.counts.entry(f.hazard).or_insert(0) += 1;
        }
    }

    pub fn count_of(&self, kind: HazardKind) -> usize {
        *self.counts.get(&kind).unwrap_or(&0)
    }

    pub fn sort_findings(&mut self) {
        self.findings.sort_by(|a, b| {
            (&a.file, a.line, a.col, a.hazard, &a.note, &a.snippet)
                .cmp(&(&b.file, b.line, b.col, b.hazard, &b.note, &b.snippet))
        });
        self.suppressed.sort_by(|a, b| {
            (&a.file, a.line, a.col, a.hazard, &a.note, &a.snippet)
                .cmp(&(&b.file, b.line, b.col, b.hazard, &b.note, &b.snippet))
        });
    }

    pub fn finalize(&mut self) {
        self.sort_findings();
        self.recompute_counts();
    }

    pub fn merge(&mut self, other: ScanReport) {
        self.files += other.files;
        self.bytes += other.bytes;
        self.lines += other.lines;
        self.ignored_files += other.ignored_files;
        self.ignored_dirs += other.ignored_dirs;
        self.findings.extend(other.findings);
        self.suppressed.extend(other.suppressed);
        self.suppressions.extend(other.suppressions);
        self.file_errors.extend(other.file_errors);
        self.lex_diagnostics.extend(other.lex_diagnostics);
        self.assertions.extend(other.assertions);
        for (k, v) in other.option_counts {
            *self.option_counts.entry(k).or_insert(0) += v;
        }
        self.finalize();
    }

    pub fn write_json(&self, out: &mut String) {
        out.push('{');
        out.push_str("\"schema\":");
        push_json_str(out, SCHEMA_SCAN);
        out.push_str(",\"disclaimer\":");
        push_json_str(out, DISCLAIMER);
        let _ = write!(
            out,
            ",\"files\":{},\"bytes\":{},\"lines\":{},\"ignored_files\":{},\"ignored_dirs\":{}",
            self.files, self.bytes, self.lines, self.ignored_files, self.ignored_dirs
        );
        let _ = write!(
            out,
            ",\"coverage_complete\":{}",
            if self.coverage_complete() {
                "true"
            } else {
                "false"
            }
        );
        let _ = write!(
            out,
            ",\"total_findings\":{},\"suppressed_count\":{}",
            self.findings.len(),
            self.suppressed.len()
        );
        out.push_str(",\"counts_by_hazard\":{");
        for (i, k) in HazardKind::ALL.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(out, k.as_str());
            let _ = write!(out, ":{}", self.count_of(*k));
        }
        out.push('}');
        out.push_str(",\"option_counts\":{");
        for (i, (k, v)) in self.option_counts.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(out, k);
            let _ = write!(out, ":{}", v);
        }
        out.push('}');
        out.push_str(",\"suppressions\":[");
        for (i, r) in self.suppressions.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            r.write_fields_json(out);
            out.push('}');
        }
        out.push(']');
        out.push_str(",\"suppressed_findings\":[");
        for (i, f) in self.suppressed.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            f.write_fields_json(out);
            out.push('}');
        }
        out.push(']');
        out.push_str(",\"findings\":[");
        for (i, f) in self.findings.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            f.write_fields_json(out);
            out.push('}');
        }
        out.push(']');
        out.push_str(",\"file_errors\":[");
        for (i, e) in self.file_errors.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(out, e);
        }
        out.push(']');
        out.push_str(",\"lex_diagnostics\":[");
        for (i, d) in self.lex_diagnostics.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(out, d);
        }
        out.push(']');
        out.push_str(",\"assertions\":[");
        for (i, a) in self.assertions.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            a.write_fields_json(out);
            out.push('}');
        }
        out.push(']');
        out.push('}');
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    /// JSONL: one finding object per line, plus a final summary object.
    pub fn to_jsonl(&self) -> String {
        let mut out = String::new();
        for f in &self.findings {
            out.push_str("{\"type\":\"finding\",");
            f.write_fields_json(&mut out);
            out.push_str("}\n");
        }
        out.push_str("{\"type\":\"summary\",\"schema\":");
        push_json_str(&mut out, SCHEMA_SCAN);
        out.push_str(",\"disclaimer\":");
        push_json_str(&mut out, DISCLAIMER);
        let _ = write!(
            out,
            ",\"coverage_complete\":{}",
            if self.coverage_complete() {
                "true"
            } else {
                "false"
            }
        );
        let _ = write!(
            out,
            ",\"files\":{},\"bytes\":{},\"lines\":{},\"total_findings\":{},\"suppressed_count\":{},\"counts_by_hazard\":{{",
            self.files,
            self.bytes,
            self.lines,
            self.findings.len(),
            self.suppressed.len()
        );
        for (i, k) in HazardKind::ALL.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(&mut out, k.as_str());
            let _ = write!(out, ":{}", self.count_of(*k));
        }
        out.push_str("},\"option_counts\":{");
        for (i, (k, v)) in self.option_counts.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(&mut out, k);
            let _ = write!(out, ":{}", v);
        }
        out.push_str("},\"file_errors\":[");
        for (i, e) in self.file_errors.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(&mut out, e);
        }
        out.push_str("],\"lex_diagnostics\":[");
        for (i, d) in self.lex_diagnostics.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(&mut out, d);
        }
        out.push_str("],\"assertions\":[");
        for (i, a) in self.assertions.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            a.write_fields_json(&mut out);
            out.push('}');
        }
        out.push_str("]}\n");
        out
    }
}

#[derive(Clone, Debug)]
pub struct BaselineEntry {
    pub fingerprint: String,
    pub count: usize,
    pub hazard: Option<HazardKind>,
    pub file: String,
    pub snippet: String,
}

#[derive(Clone, Debug, Default)]
pub struct Baseline {
    pub entries: BTreeMap<String, BaselineEntry>,
    pub counts: BTreeMap<HazardKind, usize>,
    pub total: usize,
}

impl Baseline {
    pub fn from_report(report: &ScanReport) -> Baseline {
        let mut b = Baseline::default();
        for f in &report.findings {
            let e = b
                .entries
                .entry(f.fingerprint.clone())
                .or_insert_with(|| BaselineEntry {
                    fingerprint: f.fingerprint.clone(),
                    count: 0,
                    hazard: Some(f.hazard),
                    file: f.file.clone(),
                    snippet: f.snippet.clone(),
                });
            e.count += 1;
        }
        for e in b.entries.values() {
            if let Some(h) = e.hazard {
                *b.counts.entry(h).or_insert(0) += e.count;
            }
        }
        b.total = b.entries.values().map(|e| e.count).sum();
        b
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        out.push('{');
        out.push_str("\"schema\":");
        push_json_str(&mut out, SCHEMA_BASELINE);
        out.push_str(",\"disclaimer\":");
        push_json_str(&mut out, DISCLAIMER);
        let _ = write!(out, ",\"total\":{}", self.total);
        out.push_str(",\"counts_by_hazard\":{");
        for (i, k) in HazardKind::ALL.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(&mut out, k.as_str());
            let _ = write!(out, ":{}", *self.counts.get(k).unwrap_or(&0));
        }
        out.push('}');
        out.push_str(",\"entries\":[");
        for (i, e) in self.entries.values().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            out.push_str("\"fingerprint\":");
            push_json_str(&mut out, &e.fingerprint);
            let _ = write!(out, ",\"count\":{}", e.count);
            out.push_str(",\"hazard\":");
            match e.hazard {
                Some(h) => push_json_str(&mut out, h.as_str()),
                None => out.push_str("null"),
            }
            out.push_str(",\"file\":");
            push_json_str(&mut out, &e.file);
            out.push_str(",\"snippet\":");
            push_json_str(&mut out, &e.snippet);
            out.push('}');
        }
        out.push(']');
        out.push('}');
        out
    }

    pub fn from_json(input: &str) -> Result<Baseline, String> {
        let v = json::parse(input)?;
        let entries_val = v
            .get("entries")
            .ok_or_else(|| String::from("baseline missing \"entries\""))?;
        let arr = entries_val
            .as_array()
            .ok_or_else(|| String::from("baseline \"entries\" is not an array"))?;
        let mut b = Baseline::default();
        for item in arr {
            let fp = item
                .get("fingerprint")
                .and_then(|x| x.as_str())
                .ok_or_else(|| String::from("baseline entry missing fingerprint"))?;
            // Canonicalize legacy path spellings (e.g. "./src/A.lean") so old
            // baselines keep matching after fingerprint path normalization.
            let fp = canonicalize_fingerprint(fp);
            let count = item
                .get("count")
                .and_then(|x| x.as_u64())
                .ok_or_else(|| String::from("baseline entry missing count"))?
                as usize;
            let hazard = item
                .get("hazard")
                .and_then(|x| x.as_str())
                .and_then(HazardKind::from_name);
            let file = item
                .get("file")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let snippet = item
                .get("snippet")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let e = BaselineEntry {
                fingerprint: fp.clone(),
                count,
                hazard,
                file,
                snippet,
            };
            if let Some(existing) = b.entries.get_mut(&fp) {
                existing.count += count;
            } else {
                b.entries.insert(fp, e);
            }
        }
        for e in b.entries.values() {
            if let Some(h) = e.hazard {
                *b.counts.entry(h).or_insert(0) += e.count;
            }
        }
        b.total = b.entries.values().map(|e| e.count).sum();
        Ok(b)
    }
}

#[derive(Clone, Debug)]
pub struct DiffEntry {
    pub fingerprint: String,
    pub hazard: Option<HazardKind>,
    pub file: String,
    pub snippet: String,
    pub baseline_count: usize,
    pub current_count: usize,
    pub delta: i64,
}

impl DiffEntry {
    pub fn write_fields_json(&self, out: &mut String) {
        out.push_str("\"fingerprint\":");
        push_json_str(out, &self.fingerprint);
        out.push_str(",\"hazard\":");
        match self.hazard {
            Some(h) => push_json_str(out, h.as_str()),
            None => out.push_str("null"),
        }
        out.push_str(",\"file\":");
        push_json_str(out, &self.file);
        out.push_str(",\"snippet\":");
        push_json_str(out, &self.snippet);
        let _ = write!(
            out,
            ",\"baseline_count\":{},\"current_count\":{},\"delta\":{}",
            self.baseline_count, self.current_count, self.delta
        );
    }
}

#[derive(Clone, Debug)]
pub struct DiffReport {
    pub baseline_total: usize,
    pub current_total: usize,
    /// Whether the current scan's lexical coverage was complete.
    pub coverage_complete: bool,
    pub regressions: Vec<DiffEntry>,
    pub resolved: Vec<DiffEntry>,
    pub counts_delta: BTreeMap<HazardKind, i64>,
}

impl DiffReport {
    pub fn is_regression(&self) -> bool {
        !self.regressions.is_empty()
    }

    pub fn write_json(&self, out: &mut String) {
        out.push('{');
        out.push_str("\"schema\":");
        push_json_str(out, SCHEMA_DIFF);
        out.push_str(",\"disclaimer\":");
        push_json_str(out, DISCLAIMER);
        let _ = write!(
            out,
            ",\"coverage_complete\":{},\"baseline_total\":{},\"current_total\":{},\"regression_count\":{},\"resolved_count\":{},\"verdict\":",
            if self.coverage_complete { "true" } else { "false" },
            self.baseline_total,
            self.current_total,
            self.regressions.len(),
            self.resolved.len()
        );
        push_json_str(
            out,
            if self.is_regression() {
                "regression"
            } else {
                "clean"
            },
        );
        out.push_str(",\"counts_by_hazard_delta\":{");
        for (i, k) in HazardKind::ALL.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            push_json_str(out, k.as_str());
            let _ = write!(out, ":{}", *self.counts_delta.get(k).unwrap_or(&0));
        }
        out.push('}');
        out.push_str(",\"regressions\":[");
        for (i, e) in self.regressions.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            e.write_fields_json(out);
            out.push('}');
        }
        out.push(']');
        out.push_str(",\"resolved\":[");
        for (i, e) in self.resolved.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push('{');
            e.write_fields_json(out);
            out.push('}');
        }
        out.push(']');
        out.push('}');
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }
}

pub fn diff_against(baseline: &Baseline, current: &ScanReport) -> DiffReport {
    let mut current_map: BTreeMap<String, (usize, &Finding)> = BTreeMap::new();
    for f in &current.findings {
        let e = current_map.entry(f.fingerprint.clone()).or_insert((0, f));
        e.0 += 1;
    }

    let mut regressions = Vec::new();
    let mut resolved = Vec::new();

    for (fp, e) in &current_map {
        let base_count = baseline.entries.get(fp).map(|b| b.count).unwrap_or(0);
        if e.0 > base_count {
            regressions.push(DiffEntry {
                fingerprint: fp.clone(),
                hazard: Some(e.1.hazard),
                file: e.1.file.clone(),
                snippet: e.1.snippet.clone(),
                baseline_count: base_count,
                current_count: e.0,
                delta: (e.0 as i64) - (base_count as i64),
            });
        }
    }
    for (fp, b) in &baseline.entries {
        let cur_count = current_map.get(fp).map(|x| x.0).unwrap_or(0);
        if cur_count < b.count {
            let (hazard, file, snippet) = match current_map.get(fp) {
                Some((_, f)) => (Some(f.hazard), f.file.clone(), f.snippet.clone()),
                None => (b.hazard, b.file.clone(), b.snippet.clone()),
            };
            resolved.push(DiffEntry {
                fingerprint: fp.clone(),
                hazard,
                file,
                snippet,
                baseline_count: b.count,
                current_count: cur_count,
                delta: (cur_count as i64) - (b.count as i64),
            });
        }
    }

    let mut counts_delta = BTreeMap::new();
    for k in HazardKind::ALL {
        let cur = current.count_of(*k) as i64;
        let base = *baseline.counts.get(k).unwrap_or(&0) as i64;
        counts_delta.insert(*k, cur - base);
    }

    DiffReport {
        baseline_total: baseline.total,
        current_total: current.findings.len(),
        coverage_complete: current.coverage_complete(),
        regressions,
        resolved,
        counts_delta,
    }
}
