//! Regression tests for the residual reverify findings (NF-1 .. NF-7).

use lean_trust_scan::*;
use std::path::PathBuf;
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn scan_fixture(name: &str) -> ScanReport {
    let src = std::fs::read_to_string(fixture(name)).expect("fixture readable");
    scan_source_named(&src, name, &ScanOptions::default())
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_lean-trust-scan")
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .output()
        .expect("binary runs")
}

// NF-1: non-empty lex_diagnostics must make absence policies Unknown (not Pass),
// and Fail keeps precedence when a finding is actually present.
#[test]
fn nf1_lex_diagnostics_make_policy_unknown() {
    let r = scan_fixture("trunc_unclosed_string.lean");
    assert_eq!(r.total_findings(), 0);
    assert!(!r.lex_diagnostics.is_empty());
    assert_eq!(r.assert_no_pattern("sorry").outcome, Outcome::Unknown);
    assert_eq!(r.assert_no_pattern("eval").outcome, Outcome::Unknown);
    assert_eq!(r.forbid_eval_guarantee().outcome, Outcome::Unknown);
    assert_eq!(r.assert_closure_bound(100).outcome, Outcome::Unknown);

    // Fail still wins when a finding is present alongside a diagnostic.
    let r2 = scan_source_named(
        "theorem t : False := sorry\ndef s := \"abc\n",
        "mixed.lean",
        &ScanOptions::default(),
    );
    assert_eq!(r2.count_of(HazardKind::Sorry), 1);
    assert!(!r2.lex_diagnostics.is_empty());
    assert_eq!(r2.assert_no_pattern("sorry").outcome, Outcome::Fail);
    // The unterminated string hides the remainder of the file, so absence of
    // eval-capable constructs cannot be asserted -> Unknown.
    assert_eq!(r2.forbid_eval_guarantee().outcome, Outcome::Unknown);
}

// NF-2: lex_diagnostics carry file attribution (and column) in tree scans.
#[test]
fn nf2_diagnostics_have_file_attribution() {
    let root = std::env::temp_dir().join(format!("lts-diag-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.lean"), "def a := \"unterminated string\n").unwrap();
    std::fs::write(root.join("b.lean"), "/- unterminated block\n#eval 1\n").unwrap();

    let r = scan_tree(&root, &ScanOptions::default()).unwrap();
    assert_eq!(r.lex_diagnostics.len(), 2);
    assert!(
        r.lex_diagnostics[0].contains("a.lean"),
        "{:?}",
        r.lex_diagnostics
    );
    assert!(
        r.lex_diagnostics[0].contains("line 1"),
        "{:?}",
        r.lex_diagnostics
    );
    assert!(
        r.lex_diagnostics[1].contains("b.lean"),
        "{:?}",
        r.lex_diagnostics
    );

    let _ = std::fs::remove_dir_all(&root);
}

// NF-3: BOM stripping no longer shifts `start`/`end` (or column) of findings.
#[test]
fn nf3_bom_offsets_index_original_bytes() {
    let raw = std::fs::read(fixture("bom.lean")).unwrap();
    let src = String::from_utf8(raw.clone()).unwrap();
    let r = scan_source_named(&src, "bom.lean", &ScanOptions::default());
    let f = r
        .findings
        .iter()
        .find(|f| f.hazard == HazardKind::SorryInInstance)
        .expect("BOM instance sorry classified");
    assert_eq!(&raw[f.start..f.end], b"sorry");
    assert_eq!(f.line, 1);
    // BOM is column 0; "instance i : C := " is 18 chars, so sorry starts at col 19.
    assert_eq!(f.col, 19);
}

// NF-4: scoped `set_option ... in` / `open ... in` inside an instance proof do
// not end the instance span.
#[test]
fn nf4_scoped_set_option_and_open_do_not_end_instance_span() {
    let r1 = scan_fixture("instance_setoption.lean");
    assert_eq!(r1.count_of(HazardKind::SorryInInstance), 1);
    assert_eq!(r1.count_of(HazardKind::Sorry), 0);
    assert_eq!(r1.count_of(HazardKind::SetOption), 1);
    assert!(r1
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::SorryInInstance)
        .all(|f| f.instance == Some(InstanceClass::InInstance)));

    let r2 = scan_fixture("instance_open.lean");
    assert_eq!(r2.count_of(HazardKind::SorryInInstance), 1);
    assert_eq!(r2.count_of(HazardKind::Sorry), 0);
}

// NF-5: unlisted command keywords (notation, elab_rules, add_decl_doc) end the
// instance span; their `sorry` is plain, not sorry_in_instance.
#[test]
fn nf5_unlisted_commands_end_instance_span() {
    let r1 = scan_fixture("instance_unlisted.lean");
    assert_eq!(r1.count_of(HazardKind::SorryInInstance), 1);
    assert_eq!(r1.count_of(HazardKind::Sorry), 2);
    let sii: Vec<u32> = r1
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::SorryInInstance)
        .map(|f| f.line)
        .collect();
    let sorry: Vec<u32> = r1
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::Sorry)
        .map(|f| f.line)
        .collect();
    assert_eq!(sii, vec![1]);
    assert_eq!(sorry, vec![2, 3]);

    let r2 = scan_fixture("instance_elab_rules.lean");
    assert_eq!(r2.count_of(HazardKind::SorryInInstance), 1);
    assert_eq!(r2.count_of(HazardKind::Sorry), 2);
    let sorry2: Vec<u32> = r2
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::Sorry)
        .map(|f| f.line)
        .collect();
    assert_eq!(sorry2, vec![3, 4]);

    let r3 = scan_fixture("instance_unlisted2.lean");
    assert_eq!(r3.count_of(HazardKind::SorryInInstance), 1);
    assert_eq!(r3.count_of(HazardKind::Sorry), 2);
    assert_eq!(r3.count_of(HazardKind::DocCommentRequired), 1);
}

// NF-6: policy flags combined with diff/--baseline are rejected cleanly.
#[test]
fn nf6_policy_flags_rejected_with_diff() {
    let clean = fixture("clean.lean");
    let out = run(&[
        "scan",
        clean.to_str().unwrap(),
        "--baseline",
        "/nonexistent/baseline.json",
        "--assert-no",
        "eval",
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot be combined"));
}

// NF-7 (documented): policy assertions observe the post-`--set-option-mode`
// report, so `--set-option-mode off` makes `assert_no_pattern(set_option)` Pass.
#[test]
fn nf7_policy_observes_set_option_mode() {
    let src = "set_option maxSynthPendingDepth 1\n";
    let opts = ScanOptions {
        set_option_mode: SetOptionMode::Off,
        ..ScanOptions::default()
    };
    let r = scan_source_named(src, "x.lean", &opts);
    assert_eq!(r.count_of(HazardKind::SetOption), 0);
    assert_eq!(r.assert_no_pattern("set_option").outcome, Outcome::Pass);
}
