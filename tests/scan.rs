use lean_trust_scan::json::parse as parse_json;
use lean_trust_scan::*;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn scan_fixture(name: &str) -> ScanReport {
    let path = fixture(name);
    let src = std::fs::read_to_string(&path).expect("fixture readable");
    scan_source_named(&src, name, &ScanOptions::default())
}

fn active_lines(r: &ScanReport) -> Vec<u32> {
    r.findings.iter().map(|f| f.line).collect()
}

#[test]
fn adversarial_fixture_has_zero_findings() {
    let path = fixture("adversarial.lean");
    let src = std::fs::read_to_string(&path).unwrap();
    // Make sure the file is non-trivial and the lexer actually sees tokens/comments.
    let lexed = lex(&src);
    assert!(
        lexed.tokens.len() > 80,
        "expected many tokens, got {}",
        lexed.tokens.len()
    );
    assert!(
        lexed.comments.len() >= 3,
        "expected comments to be captured"
    );

    let r = scan_source_named(&src, "adversarial.lean", &ScanOptions::default());
    assert_eq!(
        r.total_findings(),
        0,
        "decoy fixture produced findings: {:#?}",
        r.findings
    );
    assert_eq!(r.suppressed.len(), 0);
    assert!(scan_str(&src).is_empty());
    // Option tracking must not see the set_option inside comments/strings either.
    assert!(
        r.option_counts.is_empty(),
        "unexpected option_counts: {:?}",
        r.option_counts
    );
}

#[test]
fn hazards_fixture_exact_counts_and_metadata() {
    let r = scan_fixture("hazards.lean");
    assert_eq!(r.total_findings(), 23);
    let expected: &[(HazardKind, usize)] = &[
        (HazardKind::Sorry, 1),
        (HazardKind::SorryInInstance, 1),
        (HazardKind::Admit, 1),
        (HazardKind::Axiom, 1),
        (HazardKind::NativeDecide, 1),
        (HazardKind::ImplementedBy, 1),
        (HazardKind::Extern, 1),
        (HazardKind::Unsafe, 1),
        (HazardKind::Macro, 1),
        (HazardKind::Elab, 2),
        (HazardKind::RunCmd, 1),
        (HazardKind::Eval, 1),
        (HazardKind::GuardMsgs, 1),
        (HazardKind::PrintAxioms, 1),
        (HazardKind::DocCommentRequired, 1),
        (HazardKind::SimpPanic, 1),
        (HazardKind::SorryAx, 1),
        (HazardKind::SetOption, 4),
        (HazardKind::EnvMutation, 1),
    ];
    for (k, n) in expected {
        assert_eq!(r.count_of(*k), *n, "count mismatch for {:?}", k);
    }
    for k in HazardKind::ALL {
        if !expected.iter().any(|(x, _)| x == k) {
            assert_eq!(r.count_of(*k), 0, "unexpected finding kind {:?}", k);
        }
    }

    let env: Vec<&Finding> = r
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::EnvMutation)
        .collect();
    assert_eq!(env.len(), 1);
    let e = env[0];
    assert_eq!(e.use_count, Some(3));
    assert_eq!(
        e.reset_extensions,
        vec![
            String::from("auxLemmasExt"),
            String::from("Match.matcherExt"),
            String::from("sparseCasesOnCacheExt")
        ]
    );
    assert_eq!(
        e.mutations,
        vec![String::from("modifyEnv"), String::from("setMainModule")]
    );
    assert!(e.note.contains("use site(s)"));

    // SetOption relaxations: only maxSynthPendingDepth, autoImplicit=true,
    // maxHeartbeats, linter.all=false. Tightening autoImplicit=false and
    // backward.* option must NOT be emitted.
    let opts: Vec<(String, String)> = r
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::SetOption)
        .map(|f| (f.option.clone().unwrap(), f.value.clone().unwrap()))
        .collect();
    assert!(opts.contains(&(String::from("maxSynthPendingDepth"), String::from("1"))));
    assert!(opts.contains(&(String::from("autoImplicit"), String::from("true"))));
    assert!(opts.contains(&(String::from("maxHeartbeats"), String::from("400000"))));
    assert!(opts.contains(&(String::from("linter.all"), String::from("false"))));
    assert!(!opts
        .iter()
        .any(|(k, v)| k == "autoImplicit" && v == "false"));
    assert!(!opts.iter().any(|(k, _)| k.starts_with("backward.")));
    // Raw option counts still see every set_option occurrence.
    assert_eq!(r.option_counts.get("autoImplicit"), Some(&2));
    assert_eq!(
        r.option_counts.get("backward.isDefEq.respectTransparency"),
        Some(&1)
    );
}

#[test]
fn set_option_modes() {
    let path = fixture("hazards.lean");
    let src = std::fs::read_to_string(&path).unwrap();
    let mut opts = ScanOptions {
        set_option_mode: SetOptionMode::MaxSynthOnly,
        ..ScanOptions::default()
    };
    let r = scan_source_named(&src, "hazards.lean", &opts);
    assert_eq!(r.count_of(HazardKind::SetOption), 1);
    assert_eq!(r.option_counts.get("maxSynthPendingDepth"), Some(&1));

    opts.set_option_mode = SetOptionMode::Off;
    let r = scan_source_named(&src, "hazards.lean", &opts);
    assert_eq!(r.count_of(HazardKind::SetOption), 0);
    assert_eq!(r.option_counts.get("maxSynthPendingDepth"), Some(&1));

    opts.set_option_mode = SetOptionMode::All;
    let r = scan_source_named(&src, "hazards.lean", &opts);
    assert_eq!(r.count_of(HazardKind::SetOption), 6);
}

#[test]
fn suppression_fixture_behavior() {
    let r = scan_fixture("suppression.lean");
    assert_eq!(r.total_findings(), 3);
    assert_eq!(r.suppressed.len(), 4);
    assert_eq!(active_lines(&r), vec![2, 7, 8]);
    assert_eq!(r.count_of(HazardKind::Sorry), 2);
    assert_eq!(r.count_of(HazardKind::Axiom), 1);
    assert_eq!(r.suppressions.len(), 5);
    let applied: Vec<usize> = r.suppressions.iter().map(|s| s.applied).collect();
    assert_eq!(applied, vec![1, 1, 1, 0, 1]);
    assert_eq!(r.suppressions[0].suppression.target_line, Some(1));
    assert_eq!(r.suppressions[1].suppression.target_line, Some(4));
    assert_eq!(
        r.suppressions[2].suppression.selector,
        SuppressionSelector::Kinds(vec![HazardKind::Axiom])
    );
    assert_eq!(
        r.suppressions[4].suppression.selector,
        SuppressionSelector::All
    );
    assert_eq!(r.suppressions[4].suppression.reason, "free-form reason");

    let rf = scan_fixture("suppression_file.lean");
    assert_eq!(rf.total_findings(), 0);
    assert_eq!(rf.suppressed.len(), 2);
    assert_eq!(rf.suppressions.len(), 1);
    assert!(rf.suppressions[0].suppression.file_level);
    assert_eq!(rf.suppressions[0].applied, 2);
}

#[test]
fn clean_fixture_and_tightening_option() {
    let r = scan_fixture("clean.lean");
    assert_eq!(r.total_findings(), 0);
    assert_eq!(r.option_counts.get("autoImplicit"), Some(&1));
}

#[test]
fn json_and_jsonl_output() {
    let path = fixture("clean.lean");
    let clean_src = std::fs::read_to_string(&path).unwrap();
    assert_eq!(scan_str(&clean_src).len(), 0);

    let src = "theorem a : False := sorry\naxiom b : False\n";
    let report = scan_source_named(src, "sample.lean", &ScanOptions::default());
    assert_eq!(report.total_findings(), 2);
    let js = report.to_json();
    let v = parse_json(&js).expect("report JSON parses");
    assert_eq!(v.get("schema").and_then(|x| x.as_str()), Some(SCHEMA_SCAN));
    let disc = v.get("disclaimer").and_then(|x| x.as_str()).unwrap();
    assert!(disc.contains("sorry-free"));
    assert!(disc.contains("not a trust proof"));
    assert_eq!(v.get("total_findings").and_then(|x| x.as_u64()), Some(2));
    let counts = v.get("counts_by_hazard").unwrap();
    for k in HazardKind::ALL {
        assert!(
            counts.get(k.as_str()).is_some(),
            "missing count key {}",
            k.as_str()
        );
    }
    assert_eq!(counts.get("sorry").and_then(|x| x.as_u64()), Some(1));
    assert_eq!(counts.get("axiom").and_then(|x| x.as_u64()), Some(1));
    let findings = v.get("findings").and_then(|x| x.as_array()).unwrap();
    assert_eq!(findings.len(), 2);

    let jsonl = report.to_jsonl();
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 3);
    let first = parse_json(lines[0]).unwrap();
    assert_eq!(first.get("type").and_then(|x| x.as_str()), Some("finding"));
    assert_eq!(first.get("hazard").and_then(|x| x.as_str()), Some("sorry"));
    let last = parse_json(lines[2]).unwrap();
    assert_eq!(last.get("type").and_then(|x| x.as_str()), Some("summary"));
    assert_eq!(last.get("total_findings").and_then(|x| x.as_u64()), Some(2));
}

#[test]
fn baseline_roundtrip_and_diff() {
    let src = "theorem a : False := sorry\naxiom b : False\n";
    let report = scan_source_named(src, "synthetic.lean", &ScanOptions::default());
    let base = Baseline::from_report(&report);
    assert_eq!(base.total, 2);
    let js = base.to_json();
    let v = parse_json(&js).unwrap();
    assert_eq!(
        v.get("schema").and_then(|x| x.as_str()),
        Some(SCHEMA_BASELINE)
    );
    let parsed = Baseline::from_json(&js).expect("baseline round-trips");
    assert_eq!(parsed.total, 2);
    assert_eq!(parsed.entries.len(), base.entries.len());

    // Same report => clean.
    let d = diff_against(&parsed, &report);
    assert!(!d.is_regression());
    assert!(d.regressions.is_empty());
    assert!(d.resolved.is_empty());

    // New sorry added => one regression.
    let src2 = "theorem a : False := sorry\naxiom b : False\ntheorem c : False := sorry\n";
    let report2 = scan_source_named(src2, "synthetic.lean", &ScanOptions::default());
    let d2 = diff_against(&parsed, &report2);
    assert!(d2.is_regression());
    assert_eq!(d2.regressions.len(), 1);
    assert_eq!(d2.regressions[0].hazard, Some(HazardKind::Sorry));
    assert_eq!(d2.regressions[0].baseline_count, 0);
    assert_eq!(d2.regressions[0].current_count, 1);
    assert_eq!(d2.regressions[0].delta, 1);
    let dv = parse_json(&d2.to_json()).unwrap();
    assert_eq!(
        dv.get("verdict").and_then(|x| x.as_str()),
        Some("regression")
    );
    assert_eq!(dv.get("schema").and_then(|x| x.as_str()), Some(SCHEMA_DIFF));

    // Removing everything => all resolved, no regression.
    let empty = scan_source_named("-- clean\n", "synthetic.lean", &ScanOptions::default());
    let d3 = diff_against(&parsed, &empty);
    assert!(!d3.is_regression());
    assert_eq!(d3.resolved.len(), 2);
}

#[test]
fn fingerprints_stable_under_line_shift() {
    let src1 = "theorem a : False := sorry\n";
    let src2 = "-- added comment line\n\n-- another\ntheorem a : False := sorry\n";
    let r1 = scan_source_named(src1, "shift.lean", &ScanOptions::default());
    let r2 = scan_source_named(src2, "shift.lean", &ScanOptions::default());
    assert_eq!(r1.findings.len(), 1);
    assert_eq!(r2.findings.len(), 1);
    assert_eq!(r1.findings[0].fingerprint, r2.findings[0].fingerprint);
    let base = Baseline::from_report(&r1);
    let d = diff_against(&base, &r2);
    assert!(!d.is_regression());
    assert!(d.regressions.is_empty());
    assert!(d.resolved.is_empty());
}

#[test]
fn lexer_edge_cases() {
    let src = r##"
-- line comment with sorry
/- outer /- inner sorry -/ still comment axiom -/
/-- doc comment sorry -/
def a := "string with \" escaped sorry and \\ trailing"
def b := r#"raw "sorry" axiom"#
def c := 'x'
def «sorry» := 1
def sorry_free := 2
def Foo.sorry := 3
"##;
    let r = scan_source_named(src, "edges.lean", &ScanOptions::default());
    assert_eq!(r.total_findings(), 0, "{:#?}", r.findings);
    assert!(scan_str(src).is_empty());

    // Real tokens after all that must still be detected.
    let src2 = "theorem t : False := sorry -- sorry in comment\n";
    let r2 = scan_source_named(src2, "edges2.lean", &ScanOptions::default());
    assert_eq!(r2.findings.len(), 1);
    assert_eq!(r2.findings[0].hazard, HazardKind::Sorry);
}

// Build the tree fixture at runtime instead of relying on reserved-name
// directories inside tests/fixtures/: cargo strips nested .git/ directories
// (and may omit nested target/ directories) from a published .crate, so the
// packaged crate must be able to recreate the same tree from scratch.
fn build_tree_fixture() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("tree-fixture-{}", std::process::id()));
    if root.exists() {
        std::fs::remove_dir_all(&root).expect("clear tree fixture");
    }
    let files: &[(&str, &str)] = &[
        ("a.lean", "theorem a : False := sorry\n"),
        ("sub/b.lean", "axiom b : False\n"),
        ("sub/skipme.lean", "theorem s : False := sorry\n"),
        ("ignored_dir/c.lean", "theorem c : False := sorry\n"),
        ("notes.txt", "sorry\n"),
        (".git/hidden.lean", "theorem h : False := sorry\n"),
        ("target/gen.lean", "theorem g : False := sorry\n"),
    ];
    for &(rel, content) in files {
        let p = root.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).expect("create fixture dir");
        }
        std::fs::write(&p, content).expect("write fixture file");
    }
    root
}

#[test]
fn tree_scan_ignore_patterns() {
    let root = build_tree_fixture();
    let r = scan_tree(&root, &ScanOptions::default()).unwrap();
    assert_eq!(r.files, 4, "files: {:?}", r.findings);
    assert_eq!(r.total_findings(), 4);
    assert_eq!(r.ignored_files, 1); // notes.txt
    assert_eq!(r.ignored_dirs, 2); // .git, target
    assert!(r.findings.iter().any(|f| f.file == "a.lean"));
    assert!(r.findings.iter().any(|f| f.file == "sub/b.lean"));
    assert!(r.findings.iter().all(|f| !f.file.contains(".git")));
    assert!(r.findings.iter().all(|f| !f.file.contains("target")));

    let mut opts = ScanOptions::default();
    opts.ignore.push(String::from("sub/skipme.lean"));
    opts.ignore.push(String::from("ignored_dir"));
    let r2 = scan_tree(&root, &opts).unwrap();
    assert_eq!(r2.files, 2);
    assert_eq!(r2.total_findings(), 2);
    assert_eq!(r2.ignored_files, 2); // notes.txt + skipme
    assert_eq!(r2.ignored_dirs, 3); // .git, target, ignored_dir
    let files: Vec<&str> = r2.findings.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(files, vec!["a.lean", "sub/b.lean"]);
}
