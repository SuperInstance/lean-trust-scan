# Changelog

All notable changes to `lean-trust-scan` are recorded here. Format loosely
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Claims are
labelled `[proved]`, `[measured]`, `[design]`, `[inferred]`, `[unverified]`.

## [0.1.7] - 2027-01-01

### Changed
- RESULTS.md and FIX-NOTES.md: present-tense "not published" / "unpublished"
  claims are corrected. The crate was subsequently published on crates.io.
  Dated 0.1.0 changelog history is unchanged. No code change.

## [0.1.6] - 2026-12-30

### Added
- `tests/corpus_tests.rs`: lexer conformance against the published
  `lexer-conformance-corpus` crate (<https://crates.io/crates/lexer-conformance-corpus>,
  version 0.1.0). It drives this crate's real lexer
  (`lean_trust_scan::lexer::lex`) — not a transcription — over the corpus's ten
  curated Lean 4 snippets and compares against the hand-audited expected token
  streams with the corpus's token-diff harness. [proved; `tests/corpus_tests.rs`]
- Dev-dependency `lexer-conformance-corpus = "0.1.0"`. It is used only by the
  test target: `[dependencies]` remains empty and the library and CLI still ship
  with zero runtime dependencies. [proved; `tests/foldin.rs::self_audit_no_process_spawn_or_dynamic_loading_calls`]

### Result
- The shipped lexer matches 9 of the 10 corpus snippets. The one deviation is
  snippet `06_numerals.lean`: the number scanner accepts only ASCII
  alphanumerics and underscores, so `3.5` lexes as three tokens (`3`, `.`, `5`)
  rather than one. This is a real, documented per-crate difference, not
  something the harness normalizes away; the test pins the exact diff so a
  change to the scanner or the corpus fails loudly. [proved; `tests/corpus_tests.rs`]

## [0.1.3] - 2026-12-30

### Changed
- Metadata only: added `documentation = "https://docs.rs/lean-trust-scan"` to Cargo.toml so
  docs.rs is linked from crates.io (the 0.1.x crates were published before the
  documentation metadata convention). No code or behaviour change.

## [0.1.2] - 2026-12-30

Outside-builder triage fixes (lean-audit-gate ob-01; F1/F2/F5/F7/F8).
Challenge.lean goldens unchanged (0.1.2 adds no findings on the evidence copy:
0 partial, 0 macro_rules, 0 elab_rules).

### Added

- `HazardKind::Partial` (Warning): detects `partial` definitions including
  `mutual partial`. `macro_rules` maps to `Macro` and `elab_rules` maps to
  `Elab` (previously 0 findings). New additive `counts_by_hazard.partial` key.
  [proved; `tests/outside_triage.rs::f5_*`]
- `ScanReport::coverage_complete()` and additive top-level
  `coverage_complete:true|false` in scan/diff JSON and JSONL summaries.
  `--fail-closed` CLI flag exits 3 when lexical coverage is incomplete or a
  policy assertion is unknown; `fail` (exit 2) keeps precedence. The default
  tri-state exit convention (exit 2 only on fail, 0 on pass/unknown) is
  unchanged and now documented with this explicit opt-in. [proved; F1]
- `--fail-on warnings` (Warning-severity findings only). `--fail-on any` is
  documented as including info-level findings (`macro`, `elab`, `set_option`,
  `io_process`); its behaviour is unchanged. [proved; F7]
- `--root <dir>` CLI flag and `ScanOptions.root` to relativize absolute file
  paths for stable display/fingerprints. [proved; F2]
- `SuppressionRecord.file: Option<String>` (JSON `suppressions[].file`, text
  output) filled by `scan_source_named` and preserved by `ScanReport::merge`.
  [proved; F8]

### Fixed

- Baseline/finding fingerprints normalize path spellings:
  `normalize_path_spelling` strips `./`, collapses `//`/backslashes and folds
  `.`/`..`; absolute paths under `--root` or the current directory are
  relativized. `Baseline::from_json` canonicalizes legacy `./` fingerprints so
  `src/A.lean`, `./src/A.lean` and absolute paths no longer show a spurious
  regression + resolved pair. [proved; F2]
- `partial def`, `mutual partial def`, `macro_rules` and `elab_rules` are now
  detected; dotted members (`Foo.partial`) remain unreported. [proved; F5]

### Tests

- New `tests/outside_triage.rs` (5 tests). Total tests 46 -> 51 in debug and
  release. [proved]

### Limitations

- Path normalization is lexical and root/cwd-based; a path outside the root
  remains path-dependent (pass `--root` or scan a tree). Old baselines recorded
  with absolute paths outside the current root need a one-time re-baseline.
- `--fail-closed` is opt-in; without it an incomplete/unknown result still
  exits 0 as documented. JSON `coverage_complete` is always present.
- `partial` is a lexical token match (`partial` modifier/definition); it is a
  Warning trust/build signal, not an eval-capable construct, so
  `forbid_eval_guarantee` is unchanged.

## [0.1.1] - 2026-12-30

Release fix for the published 0.1.0 crate. No source or behavior changes.

### Fixed

- Shipped `Cargo.lock` regenerated as lockfile version 3 with cargo 1.70.0 so
  the declared `rust-version = "1.70"` floor can build the published tarball
  (v4 previously failed with `lock file version 4 was found`). [proved]
- Reconciled `FIX-NOTES.md`: the residual-risk bullet listing a BOM byte-offset
  shift (fixed by NF-3) now records the fix instead of contradicting it; the
  earlier discrepancy record is retained. [proved]

## [0.1.0] - 2026-12-30

Stage-3 release candidate after review fixes, independent re-verification (G1
PASS with Low residuals only), Stage-4 `no-exec-assert` fold-in, and G2
independent checks PASS. Heuristic triage only — not a trust proof and no
semantic-adequacy verdict. Publication remains held pending G4 user go.

### Added

- Machine-readable no-execution descriptor via `lean-trust-scan guarantee`
  (schema `lean-trust-scan/guarantee/v1`) plus self-audit tests over `src/` and
  `Cargo.toml` (folded from `no-exec-assert`). The only `std::process` call is
  `std::process::exit` in `main()`. [proved; `tests/foldin.rs`]
- Tri-state policy assertions (`pass` / `fail` / `unknown`) as library methods
  (`assert_no_pattern`, `assert_closure_bound`, `forbid_eval_guarantee`,
  `run_policy`, `policy_summary`) and CLI flags (`--assert-no <pattern>`,
  `--closure-bound <n>`, `--forbid-eval`); exit 2 only on `fail`. [proved]
- `io_process` additive report-only Info hazard kind (20th `HazardKind`) for
  dotted IO/process identifier paths; Challenge count 0. [measured]
- Additive `Finding.instance` field (`in_instance` | `non_trailing`) for
  `sorry_in_instance` findings; additive schema arrays `file_errors`,
  `lex_diagnostics`, `assertions`; `counts_by_hazard.io_process`. Schema id
  remains `lean-trust-scan/scan/v1`. [design]
- `#eval!` detection and new regression/fold-in/re-verify fixtures and tests;
  tests grew from 14 to **46** (cli 3, foldin 9, golden 1, regression 16,
  reverify 7, scan 10), debug and release. [proved]

### Fixed

- TS-1: dotted-member false positives (`Foo.sorryAx`/`Foo.panic`/`Foo.modifyEnv`
  etc., 9 findings → 0) via `!after_dot` guards. [measured]
- TS-3: instance-sorry classification rewritten to context-aware instance spans,
  handling indentation, multi-line headers and BOM; stale-state leaks removed.
  [measured]
- TS-4: deeply nested baseline JSON now returns a clean `nesting too deep`
  error (exit 1) instead of aborting with stack overflow. [measured]
- TS-5: a non-UTF-8 file in a tree is skipped per-file and recorded in
  `file_errors`; sibling files are still scanned. [measured]
- TS-L1 `#eval!` detection; TS-L2 unterminated block/string/raw/guillemet
  literals emit `lex_diagnostics` and `' sorry '` is no longer treated as a char
  literal; TS-L3 `use_count` documented as lexical identifier count; TS-L4
  explicitly named symlinks followed and `--fail-on ""` rejected. [measured]
- Residual re-verify fixes NF-1..NF-10: policies return `unknown` (never
  `pass`) when `lex_diagnostics` is non-empty (NF-1); file/column attribution on
  lex diagnostics (NF-2); BOM byte-offset restoration (NF-3); `set_option ... in`
  / `open ... in` no longer end an instance span (NF-4); expanded command
  keywords end spans (NF-5); policy flags rejected with `diff`/`--baseline`
  (NF-6); NF-7..NF-10 documented/decided. [measured]

### Changed

- **No wire-schema break:** schema identifier stays `lean-trust-scan/scan/v1`
  with backward-compatible additive fields; baseline/diff schemas gain only the
  additive `io_process` count key and old baselines load. [design; NF-10]
- `--fail-on any` now includes `io_process`, consistent with the other Info
  kinds. [design]
- Policy assertions observe the post-`--set-option-mode` report (e.g.
  `--set-option-mode off --assert-no set_option` passes); `--assert-no ""`
  returns `unknown` (exit 0). [design; NF-7/NF-9]
- Qualified real hazards such as `Lean.sorryAx` / `_root_.modifyEnv` remain
  unreported while bare forms are caught (TS-1 `!after_dot` trade-off, NF-8).
  [design]

### Baselines

Challenge.lean goldens unchanged by the fix passes (evidence G2 s3-04;
RESULTS.md):

- total findings **1,005** = 429 `sorry` + 87 `sorry_in_instance` + 1 macro
  (line 10473) + 1 elab (line 14) + 1 env_mutation (use_count 643) + 486
  `set_option`; `io_process` = 0; hazard closure (excluding `set_option`) = 518.
- Non-trailing sorry sites = 3 (lines 1737 / 15194 / 16494); broad
  `sorry_in_instance` = 87 (84 `in_instance` + 3 `non_trailing`). The Stage-2
  golden “3” is the non-trailing subset — both values recorded.
- `maxSynthPendingDepth` = 311 (309×value 1 + 2×value 3); Stage-1 claimed 309 =
  the value-1 subset — both recorded.
- Tests: 14 → 46; goldens unchanged.

### Limitations

Heuristic lexical triage only; `#eval!` Lean-syntax validity is unverified
[unverified]; `env_mutation` `use_count` is a lexical identifier count; qualified
hazards are suppressed by the dotted-member guard; instance-span detection is
lexical; scan output embeds the absolute input path (deterministic for a fixed
command but not path-independent); no .olean reading or Lean execution.
