# RESULTS — lean-trust-scan (Stage-3 prototype)

Labels used in this program: [proved] = ran/checked here with cited command/log;
[measured] = logged numeric measurement; [design] = design decision; [inferred] =
derived by reasoning; [unverified] = reported without confirmation; [speculation].
All claims below are about the local evidence copies, not about the full gln repository.

## Environment and inputs

[proved] rustc 1.99.1 (58cf8f9c3 2026-10-13), cargo 1.99.1 (5f94df478 2026-08-27),
Linux/WSL2. Crate path:
/home/proart/projects/tripartite-lfm/.research-cache/gln-crates/stage3/lean-trust-scan

[proved] Evidence read-only from
/home/proart/projects/tripartite-lfm/.research-cache/gln-crates/flash-scratch:
* Challenge.lean — 1,927,468 bytes, 37,779 lines (str::lines; wc -l agrees), sha256 not
  recomputed here (Stage-2 recorded 7192667d...).
* Results-Main.lean — 38,616 bytes, 294 lines, 105 import lines.
* Results-All.lean — 180 bytes, 6 lines.

No clone of constantterm/gln, no network, no export download, no Lean build/execution.

## Exact validation commands and observed results

Note (docs lock, 2026-12-30): the 14-test logs in this section are the initial
Stage-3 runs; later fix/re-verify rounds raised the final count to **46** tests
(see the final "Residual reverify fixes" section). Golden counts are unchanged.

[proved] Debug tests:
    cd /home/proart/projects/tripartite-lfm/.research-cache/gln-crates/stage3/lean-trust-scan
    cargo test --offline
Result: 14 tests passed, 0 failed (cli: 3, golden: 1, scan: 10); doc-tests: 0.
Golden test debug duration: 0.21 s (includes reading evidence files).

[proved] Release tests:
    cargo test --release --offline
Result: 14 tests passed, 0 failed (cli: 3, golden: 1, scan: 10).
Golden test release duration: 0.04 s.

[proved] no_std + alloc library build:
    cargo check --offline --no-default-features --lib
Result: Finished dev profile, no errors/warnings. (The CLI and tree scanner require std;
the bin target declares required-features = ["std"].)

[proved] Release build:
    cargo build --release --offline

[measured] Performance on Challenge.lean (CLI scan time printed by --timing, release):
    for i in 1 2 3 4 5; do
      ./target/release/lean-trust-scan scan ../../flash-scratch/Challenge.lean \
        --format json --timing > /dev/null
    done
Observed elapsed_ms: 41.543, 33.956, 32.396, 31.879, 33.106 (median 33.106 ms,
min 31.879 ms, max 41.543 ms). All 3 evidence files together: 33.720 ms.
Golden target: Challenge.lean 1.9 MB in < 1 s. [proved] met with ~30x margin.
Timing is scan-only (stdout redirected; --timing prints elapsed to stderr). CLI startup
and JSON serialization are included inside the measured window; file read is included.

## Golden checklist (golden text vs measured)

Command (single combined scan used for the counts below):
    ./target/release/lean-trust-scan scan \
      ../../flash-scratch/Challenge.lean \
      ../../flash-scratch/Results-Main.lean \
      ../../flash-scratch/Results-All.lean --format json --timing

Combined summary [proved]:
    files=3 bytes=1,966,264 lines=38,079 total_findings=1005 suppressed=0
    nonzero counts: sorry=429, sorry_in_instance=87, macro=1, elab=1,
                    set_option=486, env_mutation=1
    zero counts: admit, axiom, native_decide, implemented_by, extern, unsafe, run_cmd,
                 eval, guard_msgs, print_axioms, doc_comment_required, simp_panic,
                 sorry_ax
    per file: Challenge.lean 1005; Results-Main.lean 0; Results-All.lean 0

| # | Golden acceptance | Measured | Status |
|---|---|---|---|
| 1 | Challenge.lean: 516 sorry findings | 429 Sorry + 87 SorryInInstance = 516 | MATCH |
| 2 | ... with 3 classified SorryInInstance | 87 SorryInInstance | DISCREPANCY — see below |
| 3 | 0 findings for axiom/native_decide/implemented_by/@[extern]/unsafe/run_cmd/#guard_msgs/#print axioms/add_decl_doc/sorryAx across all 3 files | 0 for each across all 3 files (also 0 admit/#eval/panic) | MATCH |
| 4 | exactly ONE EnvMutation cluster (elab "new_file") | 1 finding, line 14, use_count=643, mutations [modifyEnv, setMainModule] | MATCH |
| 5 | ... reported with 643 use sites | use_count=643 | MATCH |
| 6 | ... three reset extensions named | reset_extensions = [auxLemmasExt, Match.matcherExt, sparseCasesOnCacheExt] | MATCH |
| 7 | Results/Main.lean (294 lines, 105 imports) clean | 294 lines, 105 imports, 0 findings; option_counts autoImplicit=1 (value false, not a relaxation) | MATCH |
| 8 | Results/All.lean clean (6 lines) | 6 lines, 0 findings | MATCH |
| 9 | new_file use count 643 | 643 identifier tokens (raw word count 644 includes the string literal in elab "new_file") | MATCH |
| 10 | macro/elab actual counts (expect 1+1) | Macro=1 (line 10473), Elab=1 (line 14) | MATCH |
| 11 | set_option maxSynthPendingDepth actual (Stage-1 claimed 309) | 311 occurrences = 309 x value 1 + 2 x value 3 (lines 4, 7192); 311 SetOption findings | DISCREPANCY — see below |
| 12 | adversarial fixture: hazards in comments/strings/identifiers -> 0 findings; real hazards -> findings | decoy fixture: 0 findings (test asserts >80 tokens and >=3 comments lexed); hazards fixture: 23 findings across all 19 HazardKinds | MATCH |
| 13 | suppression/baseline behavior tested | suppression fixture: 3 active, 4 suppressed, applied [1,1,1,0,1]; file-level: 0 active, 2 suppressed; baseline round-trip + diff tests pass | MATCH |
| 14 | CLI JSON output; JSONL output | tests parse CLI JSON and JSONL; JSONL = 23 finding lines + 1 summary line for hazards fixture | MATCH |
| 15 | tests pass debug+release | 14/14 debug, 14/14 release | MATCH |
| 16 | scan Challenge.lean < 1 s | 31.9–41.5 ms release (median 33.1 ms); debug whole tests 0.21 s | MATCH |

## Mismatch analysis (explicit, not fudged)

### M1. SorryInInstance: golden says 3; lexer-level classification gives 87

[proved] Our lexer-based classifier marks a sorry token as SorryInInstance when the enclosing
line-start command (after leading attributes and modifiers) is instance, including
multi-line instance declarations. Measured on Challenge.lean:
* 87 instance declarations contain a sorry token.
* Of those, exactly 3 are the non-trailing "have ...; sorry" sites M4 cited:
  line 1737  instance infPl : Infinite (Pl F) := have := ‹NumberField F›; sorry
  line 15194 instance instPrimeNumbers : PrimeNumbers := have := ‹ChargedBitModelsWithSwapsExist›; sorry
  line 16494 instance inst : Fibres c := have := ‹RegularDivisors L›; have := ‹PurePlaces c›; sorry
* The other 84 are ordinary "instance ... := sorry" sites: 78 on the instance line itself
  plus 6 on continuation lines of multi-line instance headers (lines 1706, 2746, 3658,
  6752, 7045, 7351).
* 516 = 429 Sorry + 87 SorryInInstance. The 3 in the golden are reproducible as the subset
  whose snippet does not end in ":= sorry" (the golden test asserts that subset equals
  exactly lines 1737, 15194, 16494).

Why the golden likely has 3 [inferred]: M4's divergence note started from the 513 lines
ending in ":= sorry"; the 3 remaining sorry lines happened to be instances, and the note
generalised "3 of 516 sites are typeclass instances". That counts only the non-trailing
ones, not all instance sites. We do not fudge classification to 3; we report 87 and expose
the 3-line subset. [proved by measured lists; inferred for the origin story]

### M2. set_option maxSynthPendingDepth: Stage-1 claimed 309; actual 311

[proved] Raw option_counts and SetOption findings both give 311:
* 309 occurrences of "set_option maxSynthPendingDepth 1"
* 2 occurrences of "set_option maxSynthPendingDepth 3" at lines 4 and 7192.
Stage-1/PRO's 309 equals the value-1 count; M4 pass1's maxSynthPendingDepth1 = 309 also
counted only value 1. Total occurrences are 311. We report 311 and the 309/2 split.

### M3. Challenge line count: 37,779 (str::lines / wc -l) vs M4 pass1 37,780

[proved] Challenge.lean ends with a trailing newline; str::lines() yields 37,779 lines,
matching the brief's 37,779 and wc -l. M4's split("\n")-style parser counted 37,780.
Not a finding discrepancy; noted for reproducibility.

## Additional measured details (Challenge.lean)

[proved] SetOption relaxations total 486 (default relaxations mode), broken down as:
* maxSynthPendingDepth: 311 (309 value 1, 2 value 3)
* autoImplicit=true: 115 (autoImplicit=false 195 not flagged)
* linter.*=false: 53 (unusedSectionVars 36, unusedVariables 14, dupNamespace 2, all 1)
* heartbeat overrides: 5 (maxHeartbeats 3 values 4000000/1200000/200000;
  synthInstance.maxHeartbeats 400000 x2)
* hygiene=false: 2
Total findings Challenge.lean = 516 sorry-family + 1 macro + 1 elab + 486 set_option
+ 1 env_mutation = 1005. Macro/Elab/SetOption are info severity; sorry/env are warning.

[proved] option_counts detects all 13 distinct set_option names in Challenge.lean:
Elab.async 1, autoImplicit 310, backward.defeqAttrib.useBackward 1,
backward.isDefEq.respectTransparency 21, backward.isDefEq.respectTransparency.types 2,
hygiene 2, linter.all 1, linter.dupNamespace 2, linter.unusedSectionVars 36,
linter.unusedVariables 14, maxHeartbeats 3, maxSynthPendingDepth 311,
synthInstance.maxHeartbeats 2.

[proved] EnvMutation cluster finding details:
line=14, use_count=643, mutation list [modifyEnv, setMainModule],
reset_extensions [auxLemmasExt, Match.matcherExt, sparseCasesOnCacheExt].
elab definition line 14 is "elab \"new_file\" ..."; use sites are 643 identifier tokens
"new_file" (the raw substring count 644 includes the string literal "new_file" on line 14;
the lexer keeps that as a Str token, so it is not counted as a use). [proved]

[proved] 0 findings in Results-Main.lean and Results-All.lean. Results-Main.lean has one
set_option autoImplicit false at line 107; it is tightening, recorded in option_counts
({autoImplicit: 1}) but not emitted as a SetOption finding, so the file is clean. The golden
requirement "Results/Main.lean clean" is therefore met under the documented relaxation
policy; if someone used --set-option-mode all they would see 1 SetOption finding.

## Fixture and behavioural test evidence

[proved] tests/fixtures/adversarial.lean: decoy hazards in line comments, nested block
comments, doc comments, ordinary strings with escapes, raw strings r"..." and r#"..."#,
char literals, guillemet identifiers, and identifiers with hazard substrings/dotted fields
(Foo.sorry, Foo.axiom, sorry_free, sorry', sorryAx_extra, my_sorryAx, ...). Scanner report:
total 0, suppressed 0, option_counts empty.

[proved] tests/fixtures/hazards.lean: exact counts 23 total:
sorry 1, sorry_in_instance 1, admit 1, axiom 1, native_decide 1, implemented_by 1,
extern 1, unsafe 1, macro 1, elab 2, run_cmd 1, eval 1, guard_msgs 1, print_axioms 1,
doc_comment_required 1, simp_panic 1, sorry_ax 1, set_option 4, env_mutation 1.
EnvMutation finding has use_count 3, reset_extensions three names, mutations
[modifyEnv, setMainModule]. SetOption findings: maxSynthPendingDepth=1,
autoImplicit=true, maxHeartbeats=400000, linter.all=false; autoImplicit=false and
backward.isDefEq.respectTransparency=false produce no findings. option_counts still
records autoImplicit=2 and the backward option=1. SetOption mode tests: MaxSynthOnly -> 1;
Off -> 0 findings with option_counts preserved; All -> 6.

[proved] Suppression fixture: 3 active findings at lines 2, 7, 8; 4 suppressed; 5
suppression directives with applied counts [1,1,1,0,1]. File-level fixture: 0 active,
2 suppressed, applied 2. Baseline: round-trip JSON; same report clean; added sorry -> 1
regression (delta 1); removed all -> 2 resolved; line-shift insertion preserves
fingerprints and yields no regression.

[proved] CLI: scan --format json parses with schema lean-trust-scan/scan/v1, disclaimer
contains "sorry-free" and "not a trust proof"; --format jsonl emits 23 finding lines plus
1 summary line; text output contains "heuristic triage", "sorry-free", "not a trust proof",
"counts by hazard". baseline/diff: clean exit 0; added finding exit 2 with verdict
regression; --no-fail exit 0; scan --baseline alias exit 2; scan --write-baseline writes
baseline; --fail-on sorry on hazards fixture exits 2, on clean fixture exits 0.

[proved] Tree scan fixture (tests/fixtures/tree): default ignores .git and target, ignores
notes.txt by extension; 4 files scanned, 4 findings, ignored_files=1, ignored_dirs=2. With
extra ignore patterns sub/skipme.lean and ignored_dir: 2 files scanned, 2 findings,
ignored_files=2, ignored_dirs=3. Relative file names are deterministic and sorted.

## Limits, non-claims, and unresolved risks

[design] This crate is heuristic triage, not a lean parser/kernel checker. "sorry-free" is
not soundness; a clean scan proves nothing about theorem statements or the kernel. There is
no semantic-adequacy verdict anywhere in the output.

[design] Known lexical false-negative classes:
* macro/elaborator/reflection-generated hazards not present as source tokens;
* interpolated string expressions s!"{...}" treated as opaque strings;
* SetOption curated option list (option_counts records all options for external filtering);
* implemented_by/extern only recognised in attribute brackets;
* EnvMutation relies on known mutation names and an indentation-based elab body heuristic;
* SimpPanic only sees source panic/panic! markers, not build-log simp panics;
* suppressions are line-oriented; block-comment target lines approximate.

[design] Fingerprint limits: file + hazard + whitespace-normalised source-line FNV-1a hash.
Line shifts are tolerated; two different files are distinct; identical lines in the same
file are tracked by multiset count. Hash collisions are theoretically possible (64-bit FNV,
non-cryptographic); adequate for CI triage, not for adversarial collision resistance.

[inferred] A full-library scan of the real gln repository would be needed to locate the
audit's "5 deleted lines" (add_decl_doc / #guard_msgs in #print axioms). M4's note says they
are not in Challenge.lean or the Results entrypoints; those files are clean here. This
prototype scanned only the three evidence files in scope.

[unverified] Upstream crates.io name availability and overlap were not re-checked in this
session (Stage-2 recorded availability; no network used). That session left the crate
unpublished. The crate was subsequently published on crates.io; max version at this
prose correction is 0.1.6. [verified-by-fetch]

[speculation] Extending the hazard vocabulary to other provers (Coq Admitted, Isabelle
sorry) or to other languages' unsafe/FFI review is plausible but not implemented or tested.

## Files written (only inside stage3/lean-trust-scan)

    Cargo.toml, .gitignore
    src/lib.rs, src/lexer.rs, src/model.rs, src/scan.rs, src/json.rs, src/main.rs
    tests/scan.rs, tests/cli.rs, tests/golden.rs
    tests/fixtures/{adversarial,hazards,clean,suppression,suppression_file}.lean
    tests/fixtures/tree/{a.lean,notes.txt,sub/b.lean,sub/skipme.lean,
                         ignored_dir/c.lean,.git/hidden.lean,target/gen.lean}
    scripts/golden.sh
    README.md, RESULTS.md

## Stage-3 fix pass + no-exec-assert fold-in (2026-12-29)

[proved] Review defects fixed and folded deltas implemented; full detail and
before/after repros in FIX-NOTES.md. Summary:

* TS-1 dotted-member false positives -> 0 (added `!after_dot` guards).
* TS-3 instance-sorry classification -> context-aware instance spans + BOM
  stripping; 9 SorryInInstance + 1 Sorry on the review fixture.
* TS-4 deep baseline JSON -> clean `nesting too deep` error, exit 1 (no SIGABRT).
* TS-5 non-UTF-8 tree file -> per-file skip + `file_errors`, siblings still
  scanned (files=1, ignored_files=1 on the review tree).
* TS-L1 `#eval!` detected; TS-L2 unterminated literals -> `lex_diagnostics` +
  tightened char literals (`' sorry '` now yields a sorry finding); TS-L3
  `use_count` documented as lexical identifier count; TS-L4 symlinks followed
  when explicitly named, `--fail-on ""` rejected.
* Fold-in: guarantee descriptor (`lean-trust-scan/guarantee/v1`) + self-audit;
  tri-state policy assertions (`assert_no_pattern` / `assert_closure_bound` /
  `forbid_eval_guarantee`) with closure bound excluding set_option;
  `io_process` additive Info kind; non-trailing sorry as a `Finding.instance`
  field. Export classifier NOT folded in (stays with lean-export-index).

[proved] Challenge.lean goldens unchanged and extended: 516 sorry (429 + 87),
3 non-trailing (1737/15194/16494), 1 macro + 1 elab, 1 env_mutation (643
uses), 486 set_option, 0 io_process; hazard closure (excluding set_option) =
518; forbid_eval_guarantee Fail observed 3 (elab=1 macro=1 env_mutation=1);
assert_no_pattern("sorry") Fail observed 516; assert_no_pattern("eval") Pass.

[proved] Test counts: 39 passed / 0 failed in BOTH debug and release
(cli 3, foldin 9, golden 1, regression 16, scan 10). `cargo fmt --check` clean;
`cargo clippy --all-targets -- -D warnings` clean; `cargo check
--no-default-features --lib` (no_std + alloc) clean; repeated CLI runs
byte-identical.

Schema additions (identifier stays `lean-trust-scan/scan/v1`
— backward-compatible additive fields): `counts_by_hazard` gains `io_process`;
new top-level `file_errors`, `lex_diagnostics`, `assertions` arrays; optional
`instance` field on sorry_in_instance findings; new guarantee descriptor schema.

## Residual reverify fixes (2026-12-29, rev-nonexec-static-reverify.md)

[proved] Independent reverify passed all TS findings and confirmed the
Challenge recount; residual items NF-1..NF-10 fixed/documented (see FIX-NOTES.md
"Residual reverify fixes"). Key behavior changes:

* Policies now return `unknown` (not `pass`) when `lex_diagnostics` is non-empty
  (incomplete lexical coverage); `fail` keeps precedence.
* `lex_diagnostics` entries carry file + column attribution.
* BOM stripping no longer shifts finding `start`/`end`/`col`.
* Instance-span boundary is indentation-aware with a scoped
  `set_option ... in` / `open ... in` exemption, and the command-keyword list
  was expanded (notation, elab_rules, add_decl_doc, ...).
* Policy flags + `diff`/`--baseline` are rejected cleanly (exit 1).
* Documented: policy observes `--set-option-mode`; dotted-member `!ad` trade-off;
  schema identifier stays v1.

[proved] Test count updated to 46 passed / 0 failed in debug and release
(cli 3, foldin 9, golden 1, regression 16, reverify 7, scan 10). fmt, clippy
`-D warnings`, and no_std check all clean. Challenge.lean goldens unchanged
(1005 total; 429+87 sorry; 3 non-trailing; 486 set_option; 0 io_process;
closure 518).
