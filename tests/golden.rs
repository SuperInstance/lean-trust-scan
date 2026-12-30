use lean_trust_scan::*;
use std::path::PathBuf;
use std::time::Instant;

fn evidence_dir() -> Option<PathBuf> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("flash-scratch");
    if p.join("Challenge.lean").is_file() {
        Some(p)
    } else {
        None
    }
}

#[test]
fn golden_challenge_results() {
    let dir = match evidence_dir() {
        Some(d) => d,
        None => {
            eprintln!(
                "SKIP golden_challenge_results: ../../flash-scratch/Challenge.lean not present"
            );
            return;
        }
    };
    let challenge_path = dir.join("Challenge.lean");
    let challenge = std::fs::read_to_string(&challenge_path).unwrap();
    let opts = ScanOptions::default();

    let start = Instant::now();
    let r = scan_source_named(&challenge, "Challenge.lean", &opts);
    let elapsed = start.elapsed();
    eprintln!("golden: Challenge.lean scan elapsed = {:?}", elapsed);
    assert!(
        elapsed.as_millis() < 1000,
        "Challenge.lean scan took {:?} (target < 1 s)",
        elapsed
    );

    // 516 sorry-family findings (M4: 516 sorry occurrences on 516 lines).
    let sorry_total = r.count_of(HazardKind::Sorry) + r.count_of(HazardKind::SorryInInstance);
    assert_eq!(sorry_total, 516, "sorry-family total mismatch");
    assert_eq!(r.count_of(HazardKind::SorryInInstance), 87);
    assert_eq!(r.count_of(HazardKind::Sorry), 429);

    // Discrepancy analysis for the golden's "3 SorryInInstance":
    // 87 instance declarations contain sorry; exactly 3 are non-trailing
    // have ...; sorry lines (1737, 15194, 16494), which is what M4 observed.
    let mut non_trailing = Vec::new();
    for f in r
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::SorryInInstance)
    {
        if !f.snippet.trim_end().ends_with(":= sorry") {
            non_trailing.push(f.line);
        }
    }
    non_trailing.sort();
    assert_eq!(non_trailing, vec![1737, 15194, 16494]);

    // Zero findings for the forbidden hazard tokens in Challenge.lean.
    for k in [
        HazardKind::Admit,
        HazardKind::Axiom,
        HazardKind::NativeDecide,
        HazardKind::ImplementedBy,
        HazardKind::Extern,
        HazardKind::Unsafe,
        HazardKind::RunCmd,
        HazardKind::Eval,
        HazardKind::GuardMsgs,
        HazardKind::PrintAxioms,
        HazardKind::DocCommentRequired,
        HazardKind::SimpPanic,
        HazardKind::SorryAx,
    ] {
        assert_eq!(r.count_of(k), 0, "expected zero {} findings", k.as_str());
    }

    // macro/elab: 1 + 1 (report-only).
    assert_eq!(r.count_of(HazardKind::Macro), 1);
    assert_eq!(r.count_of(HazardKind::Elab), 1);
    let macro_f = r
        .findings
        .iter()
        .find(|f| f.hazard == HazardKind::Macro)
        .unwrap();
    let elab_f = r
        .findings
        .iter()
        .find(|f| f.hazard == HazardKind::Elab)
        .unwrap();
    assert_eq!(macro_f.line, 10473);
    assert_eq!(elab_f.line, 14);

    // Exactly one EnvMutation cluster: elab "new_file", 643 uses, three resets.
    let env: Vec<&Finding> = r
        .findings
        .iter()
        .filter(|f| f.hazard == HazardKind::EnvMutation)
        .collect();
    assert_eq!(env.len(), 1);
    let e = env[0];
    assert_eq!(e.line, 14);
    assert_eq!(e.use_count, Some(643));
    assert_eq!(
        e.reset_extensions,
        vec![
            String::from("auxLemmasExt"),
            String::from("Match.matcherExt"),
            String::from("sparseCasesOnCacheExt")
        ]
    );
    assert!(e.mutations.iter().any(|m| m == "modifyEnv"));
    assert!(e.mutations.iter().any(|m| m == "setMainModule"));

    // set_option maxSynthPendingDepth: Stage-1 claimed 309; actual is 311
    // (309 value 1 + 2 value 3). Verify both raw counts and SetOption findings.
    assert_eq!(r.option_counts.get("maxSynthPendingDepth"), Some(&311));
    let ms_findings: Vec<&Finding> = r
        .findings
        .iter()
        .filter(|f| {
            f.hazard == HazardKind::SetOption && f.option.as_deref() == Some("maxSynthPendingDepth")
        })
        .collect();
    assert_eq!(ms_findings.len(), 311);
    let v1 = ms_findings
        .iter()
        .filter(|f| f.value.as_deref() == Some("1"))
        .count();
    let v3 = ms_findings
        .iter()
        .filter(|f| f.value.as_deref() == Some("3"))
        .count();
    assert_eq!(v1, 309);
    assert_eq!(v3, 2);

    // Results/Main.lean (294 lines, 105 imports) and Results/All.lean clean.
    let main_path = dir.join("Results-Main.lean");
    let main_src = std::fs::read_to_string(&main_path).unwrap();
    assert_eq!(main_src.lines().count(), 294);
    let main_imports = main_src
        .lines()
        .filter(|l| l.trim_start().starts_with("import "))
        .count();
    assert_eq!(main_imports, 105);
    let rm = scan_source_named(&main_src, "Results-Main.lean", &opts);
    assert_eq!(
        rm.total_findings(),
        0,
        "Results-Main.lean must be clean: {:#?}",
        rm.findings
    );
    assert_eq!(rm.suppressed.len(), 0);

    let all_path = dir.join("Results-All.lean");
    let all_src = std::fs::read_to_string(&all_path).unwrap();
    assert_eq!(all_src.lines().count(), 6);
    let ra = scan_source_named(&all_src, "Results-All.lean", &opts);
    assert_eq!(
        ra.total_findings(),
        0,
        "Results-All.lean must be clean: {:#?}",
        ra.findings
    );

    // Fold-in goldens: hazard closure (excluding set_option) and tri-state
    // policy assertions over the Challenge.lean result.
    assert_eq!(r.hazard_closure_lines(), 518);
    assert_eq!(r.count_of(HazardKind::IoProcess), 0);
    let forbid = r.forbid_eval_guarantee();
    assert_eq!(forbid.outcome, Outcome::Fail);
    assert_eq!(forbid.observed, Some(3)); // elab=1 + macro=1 + env_mutation=1
    assert!(forbid.reason.contains("elab=1"));
    assert!(forbid.reason.contains("macro=1"));
    assert!(forbid.reason.contains("env_mutation=1"));
    let sorry_policy = r.assert_no_pattern("sorry");
    assert_eq!(sorry_policy.outcome, Outcome::Fail);
    assert_eq!(sorry_policy.observed, Some(516));
    assert_eq!(r.assert_no_pattern("eval").outcome, Outcome::Pass);
    assert_eq!(r.assert_closure_bound(518).outcome, Outcome::Pass);
    assert_eq!(r.assert_closure_bound(517).outcome, Outcome::Fail);

    eprintln!(
        "golden: sorry={} sorry_in_instance={} macro={} elab={} env_mutations={} (uses={:?}) set_option={} maxSynthPendingDepth={} results_clean={}",
        r.count_of(HazardKind::Sorry),
        r.count_of(HazardKind::SorryInInstance),
        r.count_of(HazardKind::Macro),
        r.count_of(HazardKind::Elab),
        r.count_of(HazardKind::EnvMutation),
        e.use_count,
        r.count_of(HazardKind::SetOption),
        r.option_counts.get("maxSynthPendingDepth").copied().unwrap_or(0),
        rm.total_findings() + ra.total_findings()
    );
}
