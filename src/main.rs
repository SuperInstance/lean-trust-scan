#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Instant;

use lean_trust_scan::json::{guarantee_json, push_json_str};
use lean_trust_scan::{
    diff_against, scan_paths, Baseline, DiffReport, HazardKind, PolicyRequest, ScanOptions,
    ScanReport, SetOptionMode, Severity, DISCLAIMER,
};

const USAGE: &str = "\
lean-trust-scan — Lean-aware lexer-level static scanner for trust/build hazards
(heuristic triage; sorry-free is NOT soundness; not a trust proof)

USAGE:
    lean-trust-scan [COMMAND] [OPTIONS] <PATH>...

COMMANDS:
    scan        Scan files/directories and print findings (default)
    baseline    Scan and emit a baseline JSON (for later diffing)
    diff        Scan and diff against --baseline; exit 2 on regressions
    guarantee   Print the machine-readable no-execution guarantee descriptor
    help        Show this help
    version     Show version

OPTIONS:
    --format <text|json|jsonl>        Output format (default: text)
    --ignore <pattern>                Extra ignore pattern (repeatable)
    --no-default-ignores              Disable built-in ignores (.git, .lake, target, ...)
    --ext <ext>                       Extension for directory scans (repeatable; default: lean)
    --set-option-mode <mode>          relaxations (default) | max-synth-only | all | off
    --root <dir>                      Relativize absolute paths to dir for stable fingerprints
    --baseline <path>                 Baseline JSON for diff (scan acts like diff)
    --write-baseline <path>           Write baseline JSON from this scan
    --fail-on <kinds>                 Exit 2 if any finding is in comma list: hazard names,
                                      'warnings' (Warning severity only), or 'any' (all findings,
                                      including info-level kinds such as set_option/macro/elab)
    --fail-closed                     Exit 3 if lexical coverage is incomplete (file_errors or
                                      lex_diagnostics) or a policy assertion is unknown
    --assert-no <pattern>              Tri-state assert zero findings (repeatable)
    --closure-bound <n>                Tri-state assert hazard-closure lines <= n
    --forbid-eval                      Tri-state assert no eval-capable construct
    --no-fail                         For diff: do not exit 2 on regressions
    --timing                          Print elapsed ms to stderr
    -o, --output <path>               Write output to path instead of stdout
    -h, --help                        Show help
    -V, --version                     Show version
";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Scan,
    Baseline,
    Diff,
    Guarantee,
    Help,
    Version,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Text,
    Json,
    Jsonl,
}

struct Cli {
    command: Command,
    paths: Vec<PathBuf>,
    format: Format,
    opts: ScanOptions,
    baseline: Option<PathBuf>,
    write_baseline: Option<PathBuf>,
    output: Option<PathBuf>,
    fail_on: Vec<HazardKind>,
    fail_any: bool,
    fail_warnings: bool,
    fail_closed: bool,
    no_fail: bool,
    timing: bool,
    requests: Vec<PolicyRequest>,
}

fn take_value(args: &[String], idx: &mut usize, inline: Option<&str>) -> Result<String, String> {
    if let Some(v) = inline {
        return Ok(String::from(v));
    }
    *idx += 1;
    if *idx >= args.len() {
        return Err(String::from("missing option value"));
    }
    Ok(args[*idx].clone())
}

fn parse_args(args: &[String]) -> Result<Cli, String> {
    let mut command = Command::Scan;
    let mut start = 0usize;
    if let Some(first) = args.first() {
        match first.as_str() {
            "scan" => {
                command = Command::Scan;
                start = 1;
            }
            "baseline" => {
                command = Command::Baseline;
                start = 1;
            }
            "diff" => {
                command = Command::Diff;
                start = 1;
            }
            "guarantee" => {
                command = Command::Guarantee;
                start = 1;
            }
            "help" => {
                command = Command::Help;
                start = 1;
            }
            "version" => {
                command = Command::Version;
                start = 1;
            }
            _ => {}
        }
    }
    let mut cli = Cli {
        command,
        paths: Vec::new(),
        format: Format::Text,
        opts: ScanOptions::default(),
        baseline: None,
        write_baseline: None,
        output: None,
        fail_on: Vec::new(),
        fail_any: false,
        fail_warnings: false,
        fail_closed: false,
        no_fail: false,
        timing: false,
        requests: Vec::new(),
    };
    let mut ext_customized = false;
    let mut i = start;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            i += 1;
            while i < args.len() {
                cli.paths.push(PathBuf::from(&args[i]));
                i += 1;
            }
            break;
        }
        let (flag, inline) = match a.split_once('=') {
            Some((f, v)) => (f, Some(v)),
            None => (a.as_str(), None),
        };
        match flag {
            "--format" => {
                let v = take_value(args, &mut i, inline)?;
                cli.format = match v.to_ascii_lowercase().as_str() {
                    "text" => Format::Text,
                    "json" => Format::Json,
                    "jsonl" | "ndjson" => Format::Jsonl,
                    other => return Err(format!("unknown format: {}", other)),
                };
            }
            "--ignore" => {
                let v = take_value(args, &mut i, inline)?;
                cli.opts.ignore.push(v);
            }
            "--no-default-ignores" => {
                cli.opts.default_ignores = false;
            }
            "--ext" => {
                let v = take_value(args, &mut i, inline)?;
                if !ext_customized {
                    cli.opts.extensions.clear();
                    ext_customized = true;
                }
                cli.opts.extensions.push(v);
            }
            "--set-option-mode" => {
                let v = take_value(args, &mut i, inline)?;
                cli.opts.set_option_mode = SetOptionMode::parse(&v)
                    .ok_or_else(|| format!("unknown set-option-mode: {}", v))?;
            }
            "--root" => {
                let v = take_value(args, &mut i, inline)?;
                cli.opts.root = Some(v);
            }
            "--baseline" => {
                let v = take_value(args, &mut i, inline)?;
                cli.baseline = Some(PathBuf::from(v));
            }
            "--write-baseline" => {
                let v = take_value(args, &mut i, inline)?;
                cli.write_baseline = Some(PathBuf::from(v));
            }
            "--fail-on" => {
                let v = take_value(args, &mut i, inline)?;
                let mut saw_item = false;
                for item in v.split(',') {
                    let t = item.trim();
                    if t.is_empty() {
                        continue;
                    }
                    saw_item = true;
                    if t.eq_ignore_ascii_case("any") {
                        cli.fail_any = true;
                    } else if t.eq_ignore_ascii_case("warnings")
                        || t.eq_ignore_ascii_case("warning")
                    {
                        cli.fail_warnings = true;
                    } else if t.eq_ignore_ascii_case("sorry") {
                        cli.fail_on.push(HazardKind::Sorry);
                        cli.fail_on.push(HazardKind::SorryInInstance);
                    } else if let Some(k) = HazardKind::from_name(t) {
                        cli.fail_on.push(k);
                    } else {
                        return Err(format!("unknown hazard in --fail-on: {}", t));
                    }
                }
                if !saw_item {
                    return Err(String::from(
                        "--fail-on requires at least one hazard name or 'any'",
                    ));
                }
            }
            "--no-fail" => {
                cli.no_fail = true;
            }
            "--fail-closed" => {
                cli.fail_closed = true;
            }
            "--assert-no" => {
                let v = take_value(args, &mut i, inline)?;
                cli.requests.push(PolicyRequest::NoPattern(v));
            }
            "--closure-bound" => {
                let v = take_value(args, &mut i, inline)?;
                let n: u64 = v
                    .parse()
                    .map_err(|_| format!("invalid --closure-bound value: {}", v))?;
                cli.requests.push(PolicyRequest::ClosureBound(n));
            }
            "--forbid-eval" => {
                cli.requests.push(PolicyRequest::ForbidEval);
            }
            "--timing" => {
                cli.timing = true;
            }
            "-o" | "--output" => {
                let v = take_value(args, &mut i, inline)?;
                cli.output = Some(PathBuf::from(v));
            }
            "-h" | "--help" => {
                cli.command = Command::Help;
            }
            "-V" | "--version" => {
                cli.command = Command::Version;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option: {}", other));
            }
            _ => {
                cli.paths.push(PathBuf::from(a));
            }
        }
        i += 1;
    }
    Ok(cli)
}

fn write_out(path: Option<&PathBuf>, text: &str) -> io::Result<()> {
    match path {
        Some(p) => std::fs::write(p, text.as_bytes()),
        None => {
            let stdout = io::stdout();
            let mut lock = stdout.lock();
            match lock.write_all(text.as_bytes()).and_then(|_| lock.flush()) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
                Err(e) => Err(e),
            }
        }
    }
}

fn scan_text(r: &ScanReport) -> String {
    let mut out = String::new();
    out.push_str("lean-trust-scan — heuristic triage; sorry-free != sound; not a trust proof\n");
    out.push_str("DISCLAIMER: ");
    out.push_str(DISCLAIMER);
    out.push_str("\n\n");
    out.push_str(&format!(
        "files: {}  bytes: {}  lines: {}  ignored_files: {}  ignored_dirs: {}\n",
        r.files, r.bytes, r.lines, r.ignored_files, r.ignored_dirs
    ));
    out.push_str(&format!(
        "coverage: {} (lexical; file_errors={} lex_diagnostics={})\n",
        if r.coverage_complete() {
            "complete"
        } else {
            "incomplete"
        },
        r.file_errors.len(),
        r.lex_diagnostics.len()
    ));
    out.push_str(&format!(
        "findings: {}  suppressed: {}\n",
        r.findings.len(),
        r.suppressed.len()
    ));
    out.push_str("counts by hazard:\n");
    for k in HazardKind::ALL {
        out.push_str(&format!("  {:<22} {}\n", k.as_str(), r.count_of(*k)));
    }
    if !r.option_counts.is_empty() {
        out.push_str("set_option occurrences:\n");
        for (k, v) in &r.option_counts {
            out.push_str(&format!("  {:<40} {}\n", k, v));
        }
    }
    if !r.findings.is_empty() {
        out.push_str("\nfindings:\n");
        for f in &r.findings {
            out.push_str(&format!(
                "{}:{}:{} [{}] {} — {} ({})\n",
                f.file,
                f.line,
                f.col,
                f.severity.as_str(),
                f.hazard.as_str(),
                f.note,
                f.snippet
            ));
        }
    }
    if !r.suppressions.is_empty() {
        out.push_str("\nsuppressions:\n");
        for s in &r.suppressions {
            out.push_str(&format!(
                "  {}:line {}: scope={} applied={} reason={}\n",
                s.file.as_deref().unwrap_or("<source>"),
                s.suppression.line,
                if s.suppression.file_level {
                    "file"
                } else {
                    "line"
                },
                s.applied,
                s.suppression.reason
            ));
        }
    }
    if !r.file_errors.is_empty() {
        out.push_str("\nfile errors:\n");
        for e in &r.file_errors {
            out.push_str(&format!("  {}\n", e));
        }
    }
    if !r.lex_diagnostics.is_empty() {
        out.push_str("\nlexical diagnostics:\n");
        for d in &r.lex_diagnostics {
            out.push_str(&format!("  {}\n", d));
        }
    }
    if !r.assertions.is_empty() {
        out.push_str("\npolicy assertions:\n");
        for a in &r.assertions {
            out.push_str(&format!(
                "  [{}] {} {}: {}\n",
                a.outcome.as_str(),
                a.policy,
                a.target,
                a.reason
            ));
        }
    }
    out
}

fn diff_text(d: &DiffReport) -> String {
    let mut out = String::new();
    out.push_str(
        "lean-trust-scan diff — heuristic triage; sorry-free != sound; not a trust proof\n",
    );
    out.push_str("DISCLAIMER: ");
    out.push_str(DISCLAIMER);
    out.push_str("\n\n");
    out.push_str(&format!(
        "baseline findings: {}  current findings: {}\n",
        d.baseline_total, d.current_total
    ));
    out.push_str(&format!(
        "coverage (current): {}\n",
        if d.coverage_complete {
            "complete"
        } else {
            "incomplete"
        }
    ));
    out.push_str(&format!(
        "verdict: {}  regressions: {}  resolved: {}\n",
        if d.is_regression() {
            "regression"
        } else {
            "clean"
        },
        d.regressions.len(),
        d.resolved.len()
    ));
    for e in &d.regressions {
        out.push_str(&format!(
            "  + {} {} {} (baseline {} -> current {})\n",
            e.hazard.map(|h| h.as_str()).unwrap_or("?"),
            e.file,
            e.snippet,
            e.baseline_count,
            e.current_count
        ));
    }
    for e in &d.resolved {
        out.push_str(&format!(
            "  - {} {} {} (baseline {} -> current {})\n",
            e.hazard.map(|h| h.as_str()).unwrap_or("?"),
            e.file,
            e.snippet,
            e.baseline_count,
            e.current_count
        ));
    }
    out
}

fn diff_jsonl(d: &DiffReport) -> String {
    let mut out = String::new();
    out.push_str("{\"type\":\"diff-summary\",\"schema\":");
    push_json_str(&mut out, "lean-trust-scan/diff/v1");
    out.push_str(",\"disclaimer\":");
    push_json_str(&mut out, DISCLAIMER);
    out.push_str(&format!(
        ",\"coverage_complete\":{},\"baseline_total\":{},\"current_total\":{},\"regression_count\":{},\"resolved_count\":{},\"verdict\":",
        if d.coverage_complete { "true" } else { "false" },
        d.baseline_total,
        d.current_total,
        d.regressions.len(),
        d.resolved.len()
    ));
    push_json_str(
        &mut out,
        if d.is_regression() {
            "regression"
        } else {
            "clean"
        },
    );
    out.push_str("}\n");
    for e in &d.regressions {
        out.push_str("{\"type\":\"regression\",");
        e.write_fields_json(&mut out);
        out.push_str("}\n");
    }
    for e in &d.resolved {
        out.push_str("{\"type\":\"resolved\",");
        e.write_fields_json(&mut out);
        out.push_str("}\n");
    }
    out
}

fn run() -> Result<i32, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = parse_args(&args)?;

    match cli.command {
        Command::Help => {
            print!("{}", USAGE);
            return Ok(0);
        }
        Command::Version => {
            println!("lean-trust-scan {}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
        Command::Guarantee => {
            println!("{}", guarantee_json());
            return Ok(0);
        }
        _ => {}
    }

    if cli.paths.is_empty() {
        return Err(String::from("no input paths given (use --help for usage)"));
    }
    if cli.command == Command::Diff && cli.baseline.is_none() {
        return Err(String::from("diff requires --baseline <path>"));
    }
    if (cli.command == Command::Diff || cli.baseline.is_some()) && !cli.requests.is_empty() {
        return Err(String::from(
            "policy assertions (--assert-no/--closure-bound/--forbid-eval) cannot be combined with diff/--baseline",
        ));
    }

    let start = Instant::now();
    let mut report = scan_paths(&cli.paths, &cli.opts).map_err(|e| format!("scan error: {}", e))?;

    let mut gate = false;

    if !cli.requests.is_empty() {
        report.assertions = report.run_policy(&cli.requests);
        if report.assertions.iter().any(|a| a.is_fail()) {
            gate = true;
        }
    }

    if let Some(bp) = &cli.write_baseline {
        let base = Baseline::from_report(&report);
        std::fs::write(bp, base.to_json().as_bytes())
            .map_err(|e| format!("cannot write baseline {}: {}", bp.display(), e))?;
    }

    let belongs_to_diff = cli.command == Command::Diff || cli.baseline.is_some();
    let baseline_obj = if let Some(bp) = &cli.baseline {
        let text = std::fs::read_to_string(bp)
            .map_err(|e| format!("cannot read baseline {}: {}", bp.display(), e))?;
        Some(Baseline::from_json(&text)?)
    } else {
        None
    };

    let output_text = match cli.command {
        Command::Baseline => {
            let base = Baseline::from_report(&report);
            base.to_json()
        }
        _ if belongs_to_diff => {
            let base = baseline_obj
                .as_ref()
                .ok_or_else(|| String::from("internal error: missing baseline"))?;
            let d = diff_against(base, &report);
            if d.is_regression() && !cli.no_fail {
                gate = true;
            }
            match cli.format {
                Format::Text => diff_text(&d),
                Format::Json => d.to_json(),
                Format::Jsonl => diff_jsonl(&d),
            }
        }
        _ => {
            if (cli.fail_any && !report.findings.is_empty())
                || (cli.fail_warnings
                    && report.findings.iter().any(|f| f.severity != Severity::Info))
                || (!cli.fail_on.is_empty()
                    && report
                        .findings
                        .iter()
                        .any(|f| cli.fail_on.contains(&f.hazard)))
            {
                gate = true;
            }
            match cli.format {
                Format::Text => scan_text(&report),
                Format::Json => report.to_json(),
                Format::Jsonl => report.to_jsonl(),
            }
        }
    };

    write_out(cli.output.as_ref(), &output_text)
        .map_err(|e| format!("cannot write output: {}", e))?;

    if cli.timing {
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        eprintln!("elapsed_ms={:.3}", ms);
    }

    if gate {
        return Ok(2);
    }
    // Fail-closed is opt-in so the documented default tri-state exit convention
    // (exit 2 only on fail; unknown/incomplete still 0) is not silently changed.
    if cli.fail_closed
        && (!report.coverage_complete() || report.assertions.iter().any(|a| a.is_unknown()))
    {
        return Ok(3);
    }
    Ok(0)
}

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("error: {}", e);
            eprintln!("run with --help for usage");
            std::process::exit(1);
        }
    }
}
