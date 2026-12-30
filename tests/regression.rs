//! Regression tests for the Stage-3 review defects (TS-1/TS-3/TS-4/TS-5 and
//! the TS-L* lows) plus the folded-in io_process / non-trailing sorry features.

use lean_trust_scan::json;
use lean_trust_scan::*;
use std::path::PathBuf;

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

fn lines_of(r: &ScanReport, k: HazardKind) -> Vec<u32> {
    r.findings
        .iter()
        .filter(|f| f.hazard == k)
        .map(|f| f.line)
        .collect()
}

// TS-1: dotted member names must not produce findings.
#[test]
fn dotted_members_zero_findings() {
    let r = scan_fixture("dotted_members.lean");
    assert_eq!(r.total_findings(), 0, "{:#?}", r.findings);
    assert_eq!(r.count_of(HazardKind::SorryAx), 0);
    assert_eq!(r.count_of(HazardKind::SimpPanic), 0);
    assert_eq!(r.count_of(HazardKind::EnvMutation), 0);
}

// TS-3: instance-sorry classification is context-aware (indent, multiline
// col-0 continuation, attributes, modifiers) and does not leak stale state.
#[test]
fn instance_edges_classify_correctly() {
    let r = scan_fixture("instance_edges.lean");
    assert_eq!(r.count_of(HazardKind::SorryInInstance), 9);
    assert_eq!(r.count_of(HazardKind::Sorry), 1);
    assert_eq!(lines_of(&r, HazardKind::Sorry), vec![18]);

    let non_trailing: Vec<u32> = r
        .findings
        .iter()
        .filter(|f| {
            f.hazard == HazardKind::SorryInInstance
                && f.instance == Some(InstanceClass::NonTrailing)
        })
        .map(|f| f.line)
        .collect();
    assert_eq!(non_trailing, vec![13]);

    let in_instance: Vec<u32> = r
        .findings
        .iter()
        .filter(|f| {
            f.hazard == HazardKind::SorryInInstance && f.instance == Some(InstanceClass::InInstance)
        })
        .map(|f| f.line)
        .collect();
    assert_eq!(in_instance, vec![2, 4, 7, 9, 11, 16, 20, 23]);
}

#[test]
fn indented_instance_after_theorem() {
    let r = scan_fixture("instance_edges2.lean");
    assert_eq!(r.count_of(HazardKind::SorryInInstance), 1);
    assert_eq!(r.count_of(HazardKind::Sorry), 0);
    assert_eq!(lines_of(&r, HazardKind::SorryInInstance), vec![2]);
}

#[test]
fn indented_instance_as_first_construct() {
    let r = scan_fixture("instance_edges3.lean");
    assert_eq!(r.count_of(HazardKind::SorryInInstance), 1);
    assert_eq!(r.count_of(HazardKind::Sorry), 0);
}

#[test]
fn bom_prefixed_instance_classifies() {
    let r = scan_fixture("bom.lean");
    assert_eq!(r.count_of(HazardKind::SorryInInstance), 1);
    assert_eq!(r.count_of(HazardKind::Sorry), 0);
    assert_eq!(r.count_of(HazardKind::Eval), 1);
    assert_eq!(lines_of(&r, HazardKind::SorryInInstance), vec![1]);
}

#[test]
fn commented_trailing_sorry_is_not_non_trailing() {
    // `:= sorry -- comment` and `by sorry` are broad InInstance sites, not the
    // non-trailing (`; sorry` on the same line) subset.
    let r = scan_fixture("instance_comment.lean");
    assert_eq!(r.count_of(HazardKind::SorryInInstance), 2);
    assert!(r
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::SorryInInstance)
        .all(|f| f.instance == Some(InstanceClass::InInstance)));
}

// TS-L1: `#eval!` is detected.
#[test]
fn eval_bang_detected() {
    let r = scan_fixture("eval_variants.lean");
    assert_eq!(r.count_of(HazardKind::Eval), 4);
    assert_eq!(lines_of(&r, HazardKind::Eval), vec![1, 2, 3, 4]);
}

// TS-L2: `' sorry '` is not swallowed as a char literal; unterminated literals
// produce a lexical diagnostic instead of silently hiding the rest of the file.
#[test]
fn quote_swallow_finds_sorry() {
    let r = scan_fixture("quote_swallow.lean");
    assert_eq!(r.count_of(HazardKind::Sorry), 1);
    assert_eq!(lines_of(&r, HazardKind::Sorry), vec![1]);
}

#[test]
fn unterminated_literals_emit_diagnostics() {
    for name in [
        "trunc_unclosed_block.lean",
        "trunc_unclosed_string.lean",
        "trunc_unclosed_raw.lean",
        "trunc_unclosed_guillemet.lean",
    ] {
        let r = scan_fixture(name);
        assert_eq!(r.total_findings(), 0, "{}: {:#?}", name, r.findings);
        assert_eq!(
            r.lex_diagnostics.len(),
            1,
            "{} expected exactly one lexical diagnostic, got {:?}",
            name,
            r.lex_diagnostics
        );
    }
}

// TS-L3: env_mutation use_count is documented as a lexical identifier count.
#[test]
fn env_common_name_use_count_is_lexical() {
    let r = scan_fixture("env_common_name.lean");
    assert_eq!(r.count_of(HazardKind::EnvMutation), 1);
    let e = r
        .findings
        .iter()
        .find(|f| f.hazard == HazardKind::EnvMutation)
        .unwrap();
    assert_eq!(e.use_count, Some(2));
    assert!(e.note.contains("lexical identifier count"));
}

// TS-4: deeply nested JSON returns a clean error instead of overflowing the stack.
#[test]
fn json_deep_nesting_errors_cleanly() {
    let mut s = String::new();
    for _ in 0..10_000 {
        s.push('[');
    }
    for _ in 0..10_000 {
        s.push(']');
    }
    let err = json::parse(&s).expect_err("deep nesting must error");
    assert!(err.contains("nesting too deep"), "got: {}", err);

    // The same guard protects the baseline parser (deep entries object).
    let mut deep = String::from("{\"entries\":");
    for _ in 0..10_000 {
        deep.push('[');
    }
    for _ in 0..10_000 {
        deep.push(']');
    }
    deep.push('}');
    assert!(Baseline::from_json(&deep).is_err());
}

// Fold-in: io_process is an additive report-only Info hazard kind.
#[test]
fn io_process_report_only() {
    let r = scan_fixture("io_process.lean");
    assert_eq!(r.count_of(HazardKind::Eval), 2);
    assert_eq!(r.count_of(HazardKind::IoProcess), 3);
    assert_eq!(lines_of(&r, HazardKind::IoProcess), vec![1, 2, 3]);
    assert!(r
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::IoProcess)
        .all(|f| f.severity == Severity::Info));
}

// Shared lexical fixtures: char '"', comments containing /-, end -- comment,
// attributes, raw strings, and guillemet identifiers must be clean.
#[test]
fn shared_lexical_fixture_zero_findings() {
    let r = scan_fixture("shared_lexical.lean");
    assert_eq!(r.total_findings(), 0, "{:#?}", r.findings);
    assert!(r.lex_diagnostics.is_empty());
}

#[test]
fn hostile_clean_zero_findings() {
    let r = scan_fixture("hostile_clean.lean");
    assert_eq!(r.total_findings(), 0, "{:#?}", r.findings);
    assert!(r.lex_diagnostics.is_empty());
}

#[test]
fn crlf_line_endings_do_not_break_scan() {
    let r = scan_fixture("crlf.lean");
    assert_eq!(r.count_of(HazardKind::Sorry), 2);
    assert_eq!(lines_of(&r, HazardKind::Sorry), vec![1, 3]);
}

// TS-5: one invalid-UTF-8 file in a tree is skipped (recorded) and siblings
// are still scanned.
#[test]
fn invalid_utf8_file_does_not_abort_tree_scan() {
    let root = std::env::temp_dir().join(format!("lts-invalid-utf8-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("good.lean"), "theorem good : False := sorry\n").unwrap();
    std::fs::write(root.join("bad.lean"), b"\xff\xfe\x00sorry\n").unwrap();

    let r = scan_tree(&root, &ScanOptions::default()).unwrap();
    assert_eq!(r.files, 1);
    assert_eq!(r.total_findings(), 1);
    assert_eq!(r.findings[0].file, "good.lean");
    assert_eq!(r.ignored_files, 1);
    assert_eq!(r.file_errors.len(), 1);
    assert!(r.file_errors[0].contains("bad.lean"), "{:?}", r.file_errors);

    let _ = std::fs::remove_dir_all(&root);
}
