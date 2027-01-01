# FIX-NOTES — lean-trust-scan Stage-3 review fixes + Stage-4 fold-in

Date: 2026-12-29. That session held publication (nothing published then). The crate
was subsequently published on crates.io. Scope: only
`gln-crates/stage3/lean-trust-scan/`. Review sources: `stage3/review/TRIAGE.md`,
`stage3/review/rev-nonexec-static.md` (primary). Stage-4 donor (read-only):
`stage4/no-exec-assert/`.

## Per-finding status

| ID | Sev | Status | Before -> After |
|---|---|---|---|
| TS-1 | Med | FIXED | `Foo.sorryAx/panic/panic!/modifyEnv/setEnv/addDecl/addDeclCore/setMainModule/addAndCompile` produced 9 findings -> 0. Added `if !ad` guards to `panic`/`panic!`, `sorryAx`, and the mutation-word fallback arm (scan.rs). |
| TS-3 | Med | FIXED | Instance-sorry classified by col-0 + single `current_cmd` state; BOM/indented/multiline-col-0-continuation misclassified and stale state leaked -> replaced with context-aware `instance_spans` (per-token enclosing-instance ranges) plus BOM stripping before lexing. |
| TS-4 | Med | FIXED | 100k-deep baseline JSON -> SIGABRT (-6) stack overflow -> `json::parse` returns `Err("nesting too deep (limit 128)")`; CLI exits 1 cleanly. |
| TS-5 | Med | FIXED | One non-UTF-8 `.lean` in a tree aborts the whole scan (exit 1, empty stdout) -> per-file byte read + strict UTF-8 decode; the bad file is counted in `ignored_files` and recorded in the new `file_errors` list; siblings are still scanned. |
| TS-L1 | Low | FIXED | `#eval!` not reported -> `#eval!` is detected (accepts `eval` or `eval!` after adjacent `#`). Lean-syntax validity still unverified (documented). |
| TS-L2 | Low | FIXED | Unterminated block/string/raw/guillemet literals and `' sorry '` silently swallowed the rest of the file -> char literals tightened to a single char/escape (`'x'`, `'\n'`, `'\''`, `'"'`, `'\u{...}'`), so `' sorry '` is no longer a char literal and `sorry` is found; unterminated literals emit a `LexDiagnostic` surfaced in `lex_diagnostics` (text + JSON). |
| TS-L3 | Low | FIXED (documented) | `env_mutation` `use_count` conflates tactic uses for common names (`elab "simp"` -> 2) -> documented as a *lexical identifier count* (all identifier tokens equal to the command name, including tactic uses). Keeping this semantic preserves the Challenge golden `use_count=643`; the finding note now says so explicitly. |
| TS-L4 | Low | FIXED | Explicit symlink file -> `files=0` silently; `--fail-on ""` silent no-op -> explicitly named paths now follow symlinks (`fs::metadata` resolves them; tree-walk still skips symlinks); `--fail-on ""` (and all-empty lists) is a usage error (exit 1). |

## Fold-in from `no-exec-assert` (per rev-nonexec-static.md §6)

Implemented as modules/fields inside lean-trust-scan (source-only scanner;
the export header/decl-kind classifier stays OUT — it belongs with
lean-export-index).

1. **Guarantee descriptor + self-audit.** `SCHEMA_GUARANTEE =
   "lean-trust-scan/guarantee/v1"`, `NO_EXECUTION_JSON` const, and
   `json::guarantee_json()`. CLI `guarantee` subcommand prints the
   machine-readable descriptor. `tests/foldin.rs::self_audit_*` scans `src/`
   for process-spawn/dynamic-loader API markers, asserts
   `#![forbid(unsafe_code)]`, and asserts Cargo.toml declares zero
   dependencies. The scanner never invokes Lean/compiler/shell/evaluator; the
   only `std::process` call in the crate is `std::process::exit` in `main()`.

2. **Tri-state policy assertions** (new `src/policy.rs`):
   `assert_no_pattern`, `assert_closure_bound`, `forbid_eval_guarantee` over a
   `ScanReport`, returning `Pass`/`Fail`/`Unknown`. `Unknown` is never turned
   into Pass (unrecognized pattern, or incomplete coverage because some files
   failed to decode -> `file_errors` non-empty).
   - **Closure bound** is a *lexical hazard-line review surface*, NOT a
     semantic dependency closure. It counts distinct source lines with >= 1
     active finding and **excludes the report-only `set_option` relaxation
     flood**. Challenge closure = 518 (516 sorry lines + 1 macro line + 1
     elab/env line).
   - **`forbid_eval_guarantee` set** = Eval, RunCmd, Macro, Elab,
     NativeDecide, ImplementedBy, Extern, Unsafe, EnvMutation, IoProcess.
     SetOption is excluded (report-only build-trust relaxation, not an
     eval-capable construct). Challenge observed = 3 (elab=1 + macro=1 +
     env_mutation=1).
   - `sorry` in `assert_no_pattern("sorry")` sums Sorry + SorryInInstance
     (same as `--fail-on sorry` and the suppression selector).

3. **`io_process` additive report-only Info kind** (20th `HazardKind`).
   Dotted identifier paths matched case-insensitively with namespace-boundary
   checks: `io.process`, `io.fs`, `process.exit`, `process.spawn`,
   `system.process`, `process.output` (e.g. `io.Process.exit`, `IO.FS.*`).
   `--fail-on any` now includes it (consistent with the other Info kinds
   macro/elab/set_option). Challenge count = 0 (totals stay 516 / 1005).

4. **Non-trailing instance-sorry** as an additive `Finding` field, not a new
   kind: `Finding.instance: Option<InstanceClass>`
   (`in_instance` | `non_trailing`). `non_trailing` = a `sorry` preceded by a
   `;` on the same line inside an instance command (3 sites on Challenge at
   1737 / 15194 / 16494). Canonical owner = lean-trust-scan. The field is NOT
   part of the baseline fingerprint, so old baselines remain compatible.

### Sorry aggregation rule (documented)

trust-scan splits the sorry family into two hazard kinds: `sorry` (429) and
`sorry_in_instance` (87), summing to 516. `--fail-on sorry`, the suppression
selector `sorry`, and `assert_no_pattern("sorry")` all sum the two kinds.
`--fail-on any` gates on any finding regardless of kind (Info kinds included).

## Schema changes (clean v2-style additions; crate later published)

`scan/v1` JSON gains (all additive, always present):

- `counts_by_hazard` gains the `io_process` key.
- New top-level arrays: `file_errors` (per-file decode failures), `lex_diagnostics`
  (unterminated-literal warnings), `assertions` (tri-state policy results).
- Each SorryInInstance finding may carry `"instance":"in_instance"|"non_trailing"`.
- New `lean-trust-scan/guarantee/v1` descriptor schema.

Baseline/diff schemas are unchanged except for the additive `io_process` key
in their `counts_by_hazard*` maps. `Baseline::from_json` ignores unknown keys
and recomputes counts from entries, so old baselines load.

## Challenge.lean golden confirmation

Golden test (`tests/golden.rs`) still passes unchanged core numbers and now
additionally locks the fold-in: 516 sorry (429 + 87), 3 non-trailing at
1737/15194/16494, 1 macro + 1 elab, 1 env_mutation cluster with use_count 643,
486 set_option, 0 io_process; `hazard_closure_lines() == 518`;
`forbid_eval_guarantee()` Fail observed 3; `assert_no_pattern("sorry")` Fail
observed 516; `assert_no_pattern("eval")` Pass. Results-Main.lean / Results-All.lean
remain clean. No intentional change altered any golden number, so no old->new
re-baseline was needed.

## New regression fixtures / tests

Fixtures added under `tests/fixtures/`: `dotted_members.lean`,
`instance_edges{,.2,.3}.lean`, `instance_comment.lean`, `bom.lean` (UTF-8 BOM),
`eval_variants.lean`, `env_common_name.lean`, `quote_swallow.lean`,
`trunc_unclosed_{block,string,raw,guillemet}.lean`, `io_process.lean`,
`shared_lexical.lean` (char `'"'`, `/-` in comments/strings, `end A -- comment`,
attributes, raw strings, guillemets), `hostile_clean.lean`, `crlf.lean` (CRLF
line endings).

Tests added: `tests/regression.rs` (16 tests), `tests/foldin.rs` (9 tests),
plus 3 fold-in assertions in `tests/golden.rs`. All previously existing tests
are unchanged in intent and still pass.

## Validation run

- `cargo test --offline` (debug): **39 passed, 0 failed** (cli 3, foldin 9,
  golden 1, regression 16, scan 10).
- `cargo test --offline --release`: **39 passed, 0 failed**.
- `cargo fmt --check`: clean (after `cargo fmt`).
- `cargo clippy --offline --all-targets -- -D warnings`: clean.
- `cargo check --offline --no-default-features --lib`: clean (no_std + alloc).
- Determinism: two CLI runs over `instance_edges.lean` byte-identical (`cmp`).
- Direct CLI repros re-verified: TS-1 -> 0 findings; TS-3 -> 9 sii + 1 sorry;
  TS-5 -> files=1 ignored_files=1 file_errors=["bad.lean: invalid utf-8…"];
  io_process -> eval=2 io_process=3; `guarantee` -> correct schema.

## Remaining risks / limits

- Instance-span detection is lexical: a command keyword (e.g. an indented
  `theorem`) inside an unusual `where`-style instance body would end the span
  early; bare-identifier continuation lines never reset context, matching the
  review fixtures. Challenge goldens unaffected.
- `use_count` remains a lexical identifier count (documented), not a
  command-position count; changing it would break the 643 golden.
- `#eval!` Lean-syntax validity is still unverified locally (documented).
- `io_process` is heuristic identifier-path matching; plain string literals
  containing the text stay opaque and are not flagged (intended).
- Explicit-file non-UTF-8 still exits 1 (acceptable per review); only the
  tree walk degrades to per-file skip + `file_errors`.
- BOM-prefixed files: the earlier 3-byte shift of `start`/`end` was fixed in
  NF-3 (`bom_bytes` is added back and line-1 `col` incremented; see above).
  Snippet/fingerprint still use the stripped line text; the bytes field
  reports the original size. No residual offset shift remains.

## Files changed (all under gln-crates/stage3/lean-trust-scan/)

- src/json.rs (depth limit; `as_bool`; `guarantee_json`)
- src/lexer.rs (unterminated-literal diagnostics; tightened char literals)
- src/model.rs (IoProcess kind; InstanceClass; Finding.instance; file_errors /
  lex_diagnostics / assertions fields; Outcome/Assertion/PolicyRequest; policy
  methods; `is_eval_capable`; guarantee consts)
- src/policy.rs (NEW; tri-state assertions)
- src/scan.rs (TS-1/TS-L1/TS-3/TS-5/TS-L2/TS-L4; io_process; non-trailing
  field; use_count note)
- src/lib.rs (policy module + re-exports)
- src/main.rs (guarantee subcommand; policy flags; --fail-on "" validation;
  text output for errors/diagnostics/assertions)
- tests/regression.rs (NEW), tests/foldin.rs (NEW), tests/golden.rs (extended)
- tests/fixtures/* (15 new fixtures)
- README.md, RESULTS.md (updated)

## Outside-builder triage fixes (2026-12-30, ob-01 lean-audit-gate)

Source: `outside-builders/CRITIQUE-ROLLUP.md` entry ob-01 and
`outside-builders/lean-audit-gate/FINDINGS.md`. Full repro/observed/collected
table in `stage3/review/TRIAGE-OUTSIDE.md`. Version 0.1.1 -> 0.1.2.

| ID | Sev | Status | Change |
|---|---|---|---|
| F1 | High | FIXED (opt-in fail-closed + JSON field) | Added `ScanReport::coverage_complete()`, additive `coverage_complete` in scan/diff JSON + JSONL summaries, and `--fail-closed` exit 3 when coverage is incomplete or a policy assertion is unknown (fail exit 2 keeps precedence). Default documented exit (0 on pass/unknown) is NOT silently changed. README + USAGE updated. |
| F2 | High | FIXED | `fingerprint_of` / `scan_source_named` normalize paths: new `normalize_path_spelling` (backslash, duplicate `/`, `.`/`..`), absolute paths relativized to `--root` or cwd under std; `Baseline::from_json` canonicalizes legacy `./` fingerprints. `src/A.lean`, `./src/A.lean`, abs all one key. |
| F5 | Med | FIXED | New `HazardKind::Partial` (Warning) matching `partial` (incl. `mutual partial`); `macro_rules` -> Macro, `elab_rules` -> Elab. Dotted members still ignored. |
| F7 | Low | BY-DESIGN + DOCUMENTED + ADDED MODE | `--fail-on any` still includes Info kinds (unchanged); README/USAGE now state this explicitly and define `--fail-on warnings` (Warning severity only). |
| F8 | Low | FIXED | `SuppressionRecord.file: Option<String>` filled by `scan_source_named`, emitted in JSON/text, preserved across `merge`. |

New tests: `tests/outside_triage.rs` (5 tests: F1, F2, F5, F7, F8).
Validation: 51 tests debug/release; clippy/fmt clean; Challenge golden unchanged
(no partial/macro_rules/elab_rules in the evidence copy).

## Residual reverify fixes (2026-12-29, rev-nonexec-static-reverify.md)

Independent reverify confirmed all TS findings PASS and the Challenge recount
unchanged, then raised residual items. Status:

| ID | Sev | Status | Change |
|---|---|---|---|
| NF-1 | Med | FIXED | Policy Pass now becomes Unknown whenever `lex_diagnostics` is non-empty (incomplete lexical coverage), in all three policy functions via `coverage_incomplete(report) = file_errors non-empty OR lex_diagnostics non-empty`; Fail keeps precedence. |
| NF-2 | Low-Med | FIXED | `lex_diagnostics` entries now carry file attribution and column (`a.lean: unterminated string literal at line 1 col 9`); empty file label omits the `file:` prefix. |
| NF-3 | Low | FIXED | BOM stripping no longer shifts finding `start`/`end`/`col`: `bom_bytes = src.len() - lex_src.len()` is added back to `start`/`end`, and `col += 1` for line-1 findings. `bom.lean` finding now `start=21 end=26 col=19` (`&raw[21..26] == b"sorry"`). |
| NF-4 | Low-Med | FIXED | Instance span boundary is now indentation-aware: only a recognized command at the instance's column or to its left ends the span, and scoped `set_option ... in` / `open ... in` (an `in` on the same line) never ends it. `instance_setoption.lean` / `instance_open.lean` now `sorry_in_instance=1`. |
| NF-5 | Low-Med | FIXED | Added missing command keywords (`notation`, `infix`, `infixl`, `infixr`, `prefix`, `postfix`, `elab_rules`, `register_option`, `add_decl_doc`, `assert_not_exists`, `coinductive`, `init_quot`) so unlisted commands end the instance span; their `sorry` is plain again. |
| NF-6 | Low | FIXED | Combining `--assert-no/--closure-bound/--forbid-eval` with `diff`/`--baseline` is now rejected with a clean usage error (exit 1) instead of silently dropping assertions from diff output. |
| NF-7 | Info | DOCUMENTED | Policy assertions observe the post-`--set-option-mode` report, so `--set-option-mode off --assert-no set_option` passes (SetOption findings suppressed). Documented in README; locked by `tests/reverify.rs::nf7_*`. |
| NF-8 | Info | DECIDED | Kept the `!ad` guards (TS-1 fix). Qualified real hazards (`Lean.sorryAx`, `_root_.sorryModifyEnv`, `Lean.modifyEnv`) are not reported while bare forms are. Optional refinement (allow `Lean`/`Lean.Elab`/`_root_` receivers) noted but not implemented (scope). |
| NF-9 | Info | DOCUMENTED | `--assert-no ""` returns Unknown (policy semantics, exit 0); `guarantee <path>` ignores extra path args (minor). |
| NF-10 | Decision | DECIDED | Schema identifier stays `lean-trust-scan/scan/v1` (additive, backward-compatible fields; no consumers; bumping would churn baseline/diff/golden schemas needlessly). Wording "v2-style" removed from docs in favor of "additive v1 additions". |

New fixtures: `instance_setoption.lean`, `instance_open.lean`, `instance_unlisted.lean`,
`instance_elab_rules.lean`, `instance_unlisted2.lean`. New tests: `tests/reverify.rs` (7 tests).

Validation: 46 tests pass debug AND release (cli 3, foldin 9, golden 1, regression 16,
reverify 7, scan 10); `cargo fmt --check` clean; `cargo clippy --all-targets -- -D
warnings` clean; `cargo check --no-default-features --lib` clean. Challenge.lean goldens
unchanged (1005 total, 429+87 sorry, 3 non-trailing, 486 set_option, 0 io_process,
closure 518).
