//! Regression tests for the outside-builder findings F1, F2, F5, F7, F8.
//!
//! F1  coverage-incomplete is explicit (coverage_complete JSON field + opt-in
//!     --fail-closed exit 3; default tri-state exit stays 0).
//! F2  baseline/diff fingerprints normalize path spellings (`./`, absolute).
//! F5  partial def / macro_rules / elab_rules are detected.
//! F7  --fail-on any includes info-level findings; --fail-on warnings excludes them.
//! F8  SuppressionRecord carries file attribution across merges.

use lean_trust_scan::json::parse as parse_json;
use lean_trust_scan::*;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_lean-trust-scan")
}

fn run_in(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .current_dir(dir)
        .args(args)
        .output()
        .expect("binary runs")
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .output()
        .expect("binary runs")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lts-outside-{}-{}-{}",
        tag,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---------------------------------------------------------------------------
// F1: lex-incomplete coverage is explicit; fail-closed is opt-in exit 3
// ---------------------------------------------------------------------------

#[test]
fn f1_coverage_complete_field_and_fail_closed_exit_3() {
    let dir = temp_dir("f1");
    let bad = dir.join("bad.lean");
    std::fs::write(
        &bad,
        "theorem t : True := by\n/- unterminated comment\ntheorem u : False := sorry\n",
    )
    .unwrap();
    let bad_s = bad.to_str().unwrap();

    // Default documented behaviour is unchanged: unknown/incomplete exits 0.
    let out = run(&["scan", bad_s, "--fail-on", "sorry"]);
    assert_eq!(out.status.code(), Some(0));
    let out = run(&["scan", bad_s, "--assert-no", "sorry"]);
    assert_eq!(out.status.code(), Some(0));

    // Explicit --fail-closed turns incomplete coverage into exit 3.
    let out = run(&["scan", bad_s, "--fail-on", "sorry", "--fail-closed"]);
    assert_eq!(
        out.status.code(),
        Some(3),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = run(&["scan", bad_s, "--assert-no", "sorry", "--fail-closed"]);
    assert_eq!(out.status.code(), Some(3));

    // JSON always surfaces coverage_complete:false (additive field).
    let out = run(&["scan", bad_s, "--format", "json"]);
    let v = parse_json(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(
        v.get("coverage_complete").and_then(|x| x.as_bool()),
        Some(false)
    );
    assert_eq!(v.get("total_findings").and_then(|x| x.as_u64()), Some(0));
    let jsonl = {
        let out = run(&["scan", bad_s, "--format", "jsonl"]);
        String::from_utf8(out.stdout).unwrap()
    };
    let summary = parse_json(jsonl.lines().last().unwrap()).unwrap();
    assert_eq!(
        summary.get("coverage_complete").and_then(|x| x.as_bool()),
        Some(false)
    );

    // A complete clean file still exits 0 under --fail-closed.
    let clean = dir.join("clean.lean");
    std::fs::write(&clean, "theorem t : True := trivial\n").unwrap();
    let out = run(&["scan", clean.to_str().unwrap(), "--fail-closed"]);
    assert_eq!(out.status.code(), Some(0));
    let out = run(&["scan", clean.to_str().unwrap(), "--format", "json"]);
    let v = parse_json(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(
        v.get("coverage_complete").and_then(|x| x.as_bool()),
        Some(true)
    );

    // Fail (exit 2) takes precedence over incomplete (exit 3).
    let both = dir.join("both.lean");
    std::fs::write(
        &both,
        "theorem t : False := sorry\ndef s := \"unterminated\n",
    )
    .unwrap();
    let out = run(&[
        "scan",
        both.to_str().unwrap(),
        "--fail-on",
        "sorry",
        "--fail-closed",
    ]);
    assert_eq!(out.status.code(), Some(2));

    // Library view agrees.
    let src = std::fs::read_to_string(&bad).unwrap();
    let r = scan_source_named(&src, "bad.lean", &ScanOptions::default());
    assert!(!r.coverage_complete());
    assert_eq!(r.assert_no_pattern("sorry").outcome, Outcome::Unknown);

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// F2: path spelling normalization in fingerprints / baseline diff
// ---------------------------------------------------------------------------

#[test]
fn f2_path_spelling_does_not_break_baseline_fingerprints() {
    let base = scan_source_named(
        "theorem x : False := sorry\n",
        "./src/A.lean",
        &ScanOptions::default(),
    );
    let plain = scan_source_named(
        "theorem x : False := sorry\n",
        "src/A.lean",
        &ScanOptions::default(),
    );
    assert_eq!(base.findings.len(), 1);
    assert_eq!(base.findings[0].file, "src/A.lean");
    assert_eq!(base.findings[0].fingerprint, plain.findings[0].fingerprint);
    assert_eq!(
        fingerprint_of(
            "./src//A.lean",
            HazardKind::Sorry,
            "theorem x : False := sorry"
        ),
        fingerprint_of(
            "src/A.lean",
            HazardKind::Sorry,
            "theorem x : False := sorry"
        )
    );

    // Absolute path with --root relativizes to the same key.
    let dir = temp_dir("f2");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/A.lean"), "theorem x : False := sorry\n").unwrap();
    let abs = dir.join("src/A.lean");
    let abs_s = abs.to_str().unwrap();
    let opts = ScanOptions {
        root: Some(dir.to_string_lossy().replace('\\', "/")),
        ..ScanOptions::default()
    };
    let rooted = scan_source_named("theorem x : False := sorry\n", abs_s, &opts);
    assert_eq!(
        rooted.findings[0].fingerprint,
        plain.findings[0].fingerprint
    );
    assert_eq!(rooted.findings[0].file, "src/A.lean");

    // CLI: baseline from src/A.lean (cwd = dir), then diff ./src/A.lean and abs.
    let baseline = dir.join("base.json");
    let baseline_s = baseline.to_str().unwrap();
    let out = run_in(&dir, &["baseline", "src/A.lean", "-o", baseline_s]);
    assert!(out.status.success());

    for spelling in ["src/A.lean", "./src/A.lean"] {
        let out = run_in(
            &dir,
            &[
                "diff",
                "--baseline",
                baseline_s,
                spelling,
                "--format",
                "json",
            ],
        );
        assert_eq!(
            out.status.code(),
            Some(0),
            "spelling {spelling}: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        let v = parse_json(&String::from_utf8(out.stdout).unwrap()).unwrap();
        assert_eq!(v.get("regression_count").and_then(|x| x.as_u64()), Some(0));
        assert_eq!(v.get("resolved_count").and_then(|x| x.as_u64()), Some(0));
    }
    let out = run_in(
        &dir,
        &["diff", "--baseline", baseline_s, abs_s, "--format", "json"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "absolute spelling: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let v = parse_json(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(v.get("regression_count").and_then(|x| x.as_u64()), Some(0));
    assert_eq!(v.get("resolved_count").and_then(|x| x.as_u64()), Some(0));

    // Legacy baseline with ./-spelled fingerprint still loads and matches.
    let legacy = std::fs::read_to_string(&baseline)
        .unwrap()
        .replace("\"src/A.lean:", "\"./src/A.lean:");
    let legacy_parsed = Baseline::from_json(&legacy).unwrap();
    let current = scan_source_named(
        "theorem x : False := sorry\n",
        "src/A.lean",
        &ScanOptions::default(),
    );
    let d = diff_against(&legacy_parsed, &current);
    assert!(!d.is_regression());
    assert_eq!(d.resolved.len(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// F5: partial def, macro_rules, elab_rules
// ---------------------------------------------------------------------------

#[test]
fn f5_partial_macro_rules_elab_rules_detected() {
    let opts = ScanOptions::default();

    let r = scan_source_named(
        "partial def loop (n : Nat) : Nat := loop (n + 1)\n",
        "partial.lean",
        &opts,
    );
    assert_eq!(r.count_of(HazardKind::Partial), 1);
    let f = r
        .findings
        .iter()
        .find(|f| f.hazard == HazardKind::Partial)
        .unwrap();
    assert_eq!(f.severity, Severity::Warning);

    let r = scan_source_named(
        "mutual\npartial def loop (n : Nat) : Nat := loop (n + 1)\nend\n",
        "mutual.lean",
        &opts,
    );
    assert_eq!(r.count_of(HazardKind::Partial), 1);

    // Dotted members still do not false-positive.
    let r = scan_source_named("def x := Foo.partial\n", "dot.lean", &opts);
    assert_eq!(r.count_of(HazardKind::Partial), 0);

    let r = scan_source_named("macro_rules | x => x\n", "mrules.lean", &opts);
    assert_eq!(r.count_of(HazardKind::Macro), 1);
    assert_eq!(r.count_of(HazardKind::Elab), 0);

    let r = scan_source_named("elab_rules : command => pure ()\n", "erules.lean", &opts);
    assert_eq!(r.count_of(HazardKind::Elab), 1);
    assert_eq!(r.count_of(HazardKind::Macro), 0);

    // CLI --fail-on gates on the mapped kinds.
    let dir = temp_dir("f5");
    let mr = dir.join("mr.lean");
    let er = dir.join("er.lean");
    let pd = dir.join("pd.lean");
    std::fs::write(&mr, "macro_rules | x => x\n").unwrap();
    std::fs::write(&er, "elab_rules : command => pure ()\n").unwrap();
    std::fs::write(&pd, "partial def loop (n : Nat) : Nat := loop (n + 1)\n").unwrap();

    for (path, kind) in [(&mr, "macro"), (&er, "elab"), (&pd, "partial")] {
        let out = run(&["scan", path.to_str().unwrap(), "--fail-on", kind]);
        assert_eq!(
            out.status.code(),
            Some(2),
            "kind {kind} should gate: {}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    let out = run(&["scan", pd.to_str().unwrap(), "--fail-on", "warnings"]);
    assert_eq!(out.status.code(), Some(2));

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// F7: --fail-on any vs --fail-on warnings (info-level hazards)
// ---------------------------------------------------------------------------

#[test]
fn f7_fail_on_any_includes_info_warnings_excludes_info() {
    let dir = temp_dir("f7");
    let setopt = dir.join("setopt.lean");
    std::fs::write(
        &setopt,
        "set_option maxHeartbeats 1000000 in theorem t : True := trivial\n",
    )
    .unwrap();
    let s = setopt.to_str().unwrap();

    // Documented behaviour: any includes info-level set_option.
    let out = run(&["scan", s, "--fail-on", "any"]);
    assert_eq!(out.status.code(), Some(2));
    // Explicit Warning-severity-only mode does not gate on info.
    let out = run(&["scan", s, "--fail-on", "warnings"]);
    assert_eq!(out.status.code(), Some(0));

    let sorry = dir.join("sorry.lean");
    std::fs::write(&sorry, "theorem t : False := sorry\n").unwrap();
    let out = run(&["scan", sorry.to_str().unwrap(), "--fail-on", "warnings"]);
    assert_eq!(out.status.code(), Some(2));

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// F8: suppression records carry file attribution and survive merge
// ---------------------------------------------------------------------------

#[test]
fn f8_suppression_records_carry_file_and_merge_preserves_it() {
    let a = scan_source_named(
        "-- trust-scan: ignore[sorry]\ntheorem a : False := sorry\n",
        "a.lean",
        &ScanOptions::default(),
    );
    let b = scan_source_named(
        "-- trust-scan: ignore-file[ok]\ntheorem b : False := sorry\n",
        "sub/b.lean",
        &ScanOptions::default(),
    );
    assert_eq!(a.suppressions.len(), 1);
    assert_eq!(a.suppressions[0].file.as_deref(), Some("a.lean"));
    assert_eq!(a.suppressions[0].applied, 1);
    assert_eq!(b.suppressions[0].file.as_deref(), Some("sub/b.lean"));

    let mut merged = a;
    merged.merge(b);
    let files: Vec<Option<&str>> = merged
        .suppressions
        .iter()
        .map(|s| s.file.as_deref())
        .collect();
    assert_eq!(files, vec![Some("a.lean"), Some("sub/b.lean")]);

    // JSON carries the file field; an unnamed scan reports null.
    let v = parse_json(&merged.to_json()).unwrap();
    let sups = v.get("suppressions").and_then(|x| x.as_array()).unwrap();
    assert_eq!(sups.len(), 2);
    assert_eq!(sups[0].get("file").and_then(|x| x.as_str()), Some("a.lean"));
    let unnamed = scan_source_named(
        "-- trust-scan: ignore[sorry]\ntheorem u : False := sorry\n",
        "",
        &ScanOptions::default(),
    );
    assert_eq!(unnamed.suppressions[0].file, None);
    let uv = parse_json(&unnamed.to_json()).unwrap();
    let us = uv.get("suppressions").and_then(|x| x.as_array()).unwrap();
    assert!(matches!(
        us[0].get("file"),
        Some(lean_trust_scan::json::Value::Null)
    ));
}
