//! Fold-in tests: guarantee descriptor + self-audit (no-execution boundary),
//! tri-state policy assertions, and CLI-level gates.

use lean_trust_scan::json;
use lean_trust_scan::*;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_lean-trust-scan")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .output()
        .expect("binary runs")
}

fn scan(src: &str) -> ScanReport {
    scan_source_named(src, "synthetic.lean", &ScanOptions::default())
}

// ---------------------------------------------------------------------------
// Guarantee descriptor + self-audit (no-execution boundary)
// ---------------------------------------------------------------------------

#[test]
fn guarantee_subcommand_prints_machine_readable_descriptor() {
    let out = run(&["guarantee"]);
    assert!(out.status.success());
    let v = json::parse(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(
        v.get("schema").and_then(|x| x.as_str()),
        Some(SCHEMA_GUARANTEE)
    );
    let ne = v.get("no_execution").unwrap();
    assert_eq!(
        ne.get("executes_artifact_code").and_then(|x| x.as_bool()),
        Some(false)
    );
    assert_eq!(
        ne.get("invokes_compiler").and_then(|x| x.as_bool()),
        Some(false)
    );
    assert_eq!(
        ne.get("invokes_shell").and_then(|x| x.as_bool()),
        Some(false)
    );
    assert_eq!(
        ne.get("invokes_macro_expander").and_then(|x| x.as_bool()),
        Some(false)
    );
    assert_eq!(
        ne.get("loads_dynamic_libraries").and_then(|x| x.as_bool()),
        Some(false)
    );
    assert_eq!(
        ne.get("external_dependencies").and_then(|x| x.as_u64()),
        Some(0)
    );
    assert_eq!(
        ne.get("forbids_unsafe_code").and_then(|x| x.as_bool()),
        Some(true)
    );
}

#[test]
fn self_audit_no_process_spawn_or_dynamic_loading_calls() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src_dir = manifest_dir.join("src");
    let mut checked = 0usize;
    for entry in std::fs::read_dir(&src_dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for pat in [
            "process::Command",
            "Command::new",
            "libloading",
            "dlopen",
            "dlsym",
            "execve",
            "posix_spawn",
            "fork(",
            "std::os::unix::process",
        ] {
            assert!(
                !text.contains(pat),
                "forbidden API marker '{}' found in {}",
                pat,
                path.display()
            );
        }
        checked += 1;
    }
    assert!(
        checked >= 6,
        "expected to inspect all src files, saw {}",
        checked
    );

    let lib = std::fs::read_to_string(src_dir.join("lib.rs")).unwrap();
    assert!(lib.contains("#![forbid(unsafe_code)]"));

    let cargo = std::fs::read_to_string(manifest_dir.join("Cargo.toml")).unwrap();
    let mut in_deps = false;
    let mut dep_lines = 0usize;
    for line in cargo.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_deps = trimmed == "[dependencies]";
            continue;
        }
        if in_deps && !trimmed.is_empty() && !trimmed.starts_with('#') {
            dep_lines += 1;
        }
    }
    assert_eq!(dep_lines, 0, "Cargo.toml must declare zero dependencies");
}

// ---------------------------------------------------------------------------
// Tri-state policy assertions (library)
// ---------------------------------------------------------------------------

#[test]
fn policy_tri_state_outcomes() {
    let clean = scan("theorem t : True := trivial\n");
    assert_eq!(clean.assert_no_pattern("sorry").outcome, Outcome::Pass);
    assert_eq!(clean.assert_no_pattern("eval").outcome, Outcome::Pass);
    assert_eq!(clean.forbid_eval_guarantee().outcome, Outcome::Pass);
    assert_eq!(clean.assert_closure_bound(0).outcome, Outcome::Pass);
    assert_eq!(
        clean.assert_no_pattern("nonsense").outcome,
        Outcome::Unknown
    );

    let sorry = scan("theorem t : False := sorry\n");
    let a = sorry.assert_no_pattern("sorry");
    assert_eq!(a.outcome, Outcome::Fail);
    assert_eq!(a.observed, Some(1));

    let eval = scan("#eval 1\n#eval io.Process.exit 0\n");
    let f = eval.forbid_eval_guarantee();
    assert_eq!(f.outcome, Outcome::Fail);
    assert_eq!(f.observed, Some(3)); // eval=2 + io_process=1
    assert!(f.reason.contains("eval=2"));
    assert!(f.reason.contains("io_process=1"));

    let multi = scan("theorem a : False := sorry\ntheorem b : False := sorry\n");
    assert_eq!(multi.assert_closure_bound(2).outcome, Outcome::Pass);
    assert_eq!(multi.assert_closure_bound(1).outcome, Outcome::Fail);
}

#[test]
fn policy_run_policy_and_summary() {
    let src = "#eval 1\n";
    let r = scan(src);
    let reqs = [
        PolicyRequest::NoPattern(String::from("sorry")),
        PolicyRequest::ForbidEval,
    ];
    let asn = r.run_policy(&reqs);
    assert_eq!(asn.len(), 2);
    assert_eq!(asn[0].outcome, Outcome::Pass);
    assert_eq!(asn[1].outcome, Outcome::Fail);
    let mut report = r;
    report.assertions = asn;
    assert_eq!(report.policy_summary(), Outcome::Fail);
    assert_eq!(report.assertions_failed(), 1);
    assert_eq!(report.assertions_unknown(), 0);
}

#[test]
fn assertions_serialize_in_json() {
    let src = "#eval 1\n";
    let mut r = scan(src);
    r.assertions = r.run_policy(&[PolicyRequest::ForbidEval]);
    let v = json::parse(&r.to_json()).unwrap();
    let arr = v.get("assertions").and_then(|x| x.as_array()).unwrap();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0].get("outcome").and_then(|x| x.as_str()), Some("fail"));
    assert_eq!(
        arr[0].get("policy").and_then(|x| x.as_str()),
        Some("forbid_eval_guarantee")
    );
}

// ---------------------------------------------------------------------------
// CLI gates
// ---------------------------------------------------------------------------

#[test]
fn cli_forbid_eval_and_assert_no_gate_exit_codes() {
    let io = fixture("io_process.lean");
    let clean = fixture("clean.lean");
    let hazards = fixture("hazards.lean");

    let out = run(&["scan", io.to_str().unwrap(), "--forbid-eval"]);
    assert_eq!(out.status.code(), Some(2));

    let out = run(&["scan", clean.to_str().unwrap(), "--forbid-eval"]);
    assert_eq!(out.status.code(), Some(0));

    let out = run(&["scan", clean.to_str().unwrap(), "--assert-no", "sorry"]);
    assert_eq!(out.status.code(), Some(0));

    let out = run(&["scan", hazards.to_str().unwrap(), "--assert-no", "axiom"]);
    assert_eq!(out.status.code(), Some(2));

    let out = run(&["scan", clean.to_str().unwrap(), "--closure-bound", "100"]);
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn cli_fail_on_empty_is_error() {
    let clean = fixture("clean.lean");
    let out = run(&["scan", clean.to_str().unwrap(), "--fail-on", ""]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--fail-on"));
}

#[test]
fn cli_deep_baseline_errors_cleanly_not_abort() {
    let dir = std::env::temp_dir().join(format!("lts-deep-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let baseline = dir.join("deep.json");
    let mut deep = String::from("{\"entries\":");
    for _ in 0..10_000 {
        deep.push('[');
    }
    for _ in 0..10_000 {
        deep.push(']');
    }
    deep.push('}');
    std::fs::write(&baseline, deep).unwrap();
    let clean = fixture("clean.lean");
    let out = run(&[
        "scan",
        "--baseline",
        baseline.to_str().unwrap(),
        clean.to_str().unwrap(),
        "--format",
        "json",
    ]);
    // Exit 1 (clean error), never a signal abort.
    assert_eq!(out.status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn cli_explicit_symlink_is_followed() {
    let dir = std::env::temp_dir().join(format!("lts-symlink-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let target = fixture("clean.lean");
    let link = dir.join("link.lean");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let out = run(&["scan", link.to_str().unwrap(), "--format", "json"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json::parse(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(v.get("files").and_then(|x| x.as_u64()), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}
