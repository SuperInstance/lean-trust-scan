use lean_trust_scan::json::parse as parse_json;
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

#[test]
fn cli_json_text_and_jsonl() {
    let hazard = fixture("hazards.lean");
    let hazard_s = hazard.to_str().unwrap();

    let out = run(&["scan", hazard_s, "--format", "json"]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let v = parse_json(&stdout).expect("CLI JSON parses");
    assert_eq!(
        v.get("schema").and_then(|x| x.as_str()),
        Some("lean-trust-scan/scan/v1")
    );
    assert_eq!(v.get("total_findings").and_then(|x| x.as_u64()), Some(23));
    let disc = v.get("disclaimer").and_then(|x| x.as_str()).unwrap();
    assert!(disc.contains("sorry-free") && disc.contains("not a trust proof"));

    let out = run(&["scan", hazard_s, "--format", "jsonl"]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 24);
    assert_eq!(
        parse_json(lines[0])
            .unwrap()
            .get("type")
            .and_then(|x| x.as_str()),
        Some("finding")
    );
    let summary = parse_json(lines[23]).unwrap();
    assert_eq!(
        summary.get("type").and_then(|x| x.as_str()),
        Some("summary")
    );
    assert_eq!(
        summary.get("total_findings").and_then(|x| x.as_u64()),
        Some(23)
    );

    let out = run(&["scan", hazard_s]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("heuristic triage"));
    assert!(text.contains("sorry-free"));
    assert!(text.contains("not a trust proof"));
    assert!(text.contains("counts by hazard"));
    assert!(text.contains("env_mutation"));
}

#[test]
fn cli_clean_exit_and_fail_on() {
    let clean = fixture("clean.lean");
    let hazard = fixture("hazards.lean");
    let out = run(&["scan", clean.to_str().unwrap(), "--fail-on", "any"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "clean should pass --fail-on any"
    );

    let out = run(&["scan", hazard.to_str().unwrap(), "--fail-on", "sorry"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "hazards should gate on --fail-on sorry"
    );
    let out = run(&["scan", clean.to_str().unwrap(), "--fail-on", "axiom"]);
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn cli_baseline_and_diff_gate() {
    let dir = std::env::temp_dir().join(format!("lean-trust-scan-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let sample = dir.join("sample.lean");
    std::fs::write(&sample, "theorem a : False := sorry\n").unwrap();
    let baseline = dir.join("baseline.json");
    let sample_s = sample.to_str().unwrap();
    let baseline_s = baseline.to_str().unwrap();

    let out = run(&["baseline", sample_s, "-o", baseline_s]);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let btxt = std::fs::read_to_string(&baseline).unwrap();
    let bv = parse_json(&btxt).unwrap();
    assert_eq!(bv.get("total").and_then(|x| x.as_u64()), Some(1));

    // No change => clean, exit 0.
    let out = run(&[
        "diff",
        "--baseline",
        baseline_s,
        sample_s,
        "--format",
        "json",
    ]);
    assert_eq!(out.status.code(), Some(0));
    let dv = parse_json(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(dv.get("verdict").and_then(|x| x.as_str()), Some("clean"));
    assert_eq!(dv.get("regression_count").and_then(|x| x.as_u64()), Some(0));

    // Add a new sorry => regression, exit 2.
    std::fs::write(
        &sample,
        "theorem a : False := sorry\ntheorem b : False := sorry\n",
    )
    .unwrap();
    let out = run(&[
        "diff",
        "--baseline",
        baseline_s,
        sample_s,
        "--format",
        "json",
    ]);
    assert_eq!(out.status.code(), Some(2));
    let dv = parse_json(&String::from_utf8(out.stdout).unwrap()).unwrap();
    assert_eq!(
        dv.get("verdict").and_then(|x| x.as_str()),
        Some("regression")
    );
    assert_eq!(dv.get("regression_count").and_then(|x| x.as_u64()), Some(1));
    let regs = dv.get("regressions").and_then(|x| x.as_array()).unwrap();
    assert_eq!(regs.len(), 1);
    assert_eq!(regs[0].get("delta").and_then(|x| x.as_i64()), Some(1));

    // --no-fail still reports but exits 0.
    let out = run(&[
        "diff",
        "--baseline",
        baseline_s,
        sample_s,
        "--no-fail",
        "--format",
        "json",
    ]);
    assert_eq!(out.status.code(), Some(0));

    // scan --baseline is an alias for diff.
    let out = run(&[
        "scan",
        "--baseline",
        baseline_s,
        sample_s,
        "--format",
        "json",
    ]);
    assert_eq!(out.status.code(), Some(2));

    // scan --write-baseline writes a baseline while still showing findings.
    let wb = dir.join("wb.json");
    let out = run(&[
        "scan",
        sample_s,
        "--format",
        "json",
        "--write-baseline",
        wb.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0));
    let wbv = parse_json(&std::fs::read_to_string(&wb).unwrap()).unwrap();
    assert_eq!(wbv.get("total").and_then(|x| x.as_u64()), Some(2));

    let _ = std::fs::remove_dir_all(&dir);
}
