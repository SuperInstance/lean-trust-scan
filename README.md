# lean-trust-scan

**Heuristic triage only. A sorry-free file is NOT known to be sound. This is NOT a trust proof, and it makes NO semantic-adequacy verdict.**

lean-trust-scan is a zero-external-dependency Rust crate (library + CLI) that scans Lean 4
source text for trust and build hazards using a hand-written Lean-aware lexer. It is not
regex-based: comments, strings, char literals, raw strings and guillemet-escaped identifiers
are lexed, so hazard words inside them produce no findings.

It never builds Lean, never runs Lean code, and never reads .olean files. It only reads UTF-8
source. Findings are lexical signals for a human or downstream audit pipeline to triage; they
are not kernel-checked facts.

* 0 runtime dependencies (one dev-dependency: `lexer-conformance-corpus`, test-only),
  #![forbid(unsafe_code)]
* no_std + alloc capable library when the default std feature is disabled
* std-only CLI, tree scanner, baseline/diff and JSON/JSONL output
* tested on rustc/cargo 1.99.1 (Linux)

## What it detects

Lexer-level token findings (see HazardKind):

| Hazard | Severity | Notes |
|---|---|---|
| sorry | warning | sorry outside an instance declaration |
| sorry_in_instance | warning | sorry inside an instance declaration (context-aware: indentation, BOM, and multi-line headers handled; each finding carries `instance`: `in_instance` or `non_trailing` for the `; sorry` subset) |
| admit | warning | admit tactic |
| axiom | warning | axiom declaration keyword |
| native_decide | warning | native_decide tactic |
| implemented_by | warning | identifiable inside @[...] or attribute [...] brackets |
| extern | warning | identifiable inside @[...] or attribute [...] brackets |
| unsafe | warning | unsafe keyword |
| partial | warning | `partial` modifier/definition (opaque/non-terminating implementation trusted instead of kernel reduction; also catches `mutual partial`) |
| macro | info (report-only) | `macro` (and `macro_rules`) command; may be legitimate |
| elab | info (report-only) | `elab` (and `elab_rules`) command; may be legitimate |
| run_cmd | warning | run_cmd command (elaboration-time code) |
| eval | warning | #eval command (elaboration-time code) |
| guard_msgs | warning | #guard_msgs command |
| print_axioms | warning | #print axioms command |
| doc_comment_required | warning | add_decl_doc command (doc-comment build sensitivity) |
| simp_panic | warning | source-level panic / panic! marker (actual build-log simp panics are not lexically visible) |
| sorry_ax | warning | sorryAx term |
| set_option | info | trust/build-relevant set_option relaxation (curated; see below) |
| env_mutation | warning | environment-mutating elab cluster (modifyEnv/setEnv/setMainModule/addDecl..., cache-reset setState extensions) and the command's use-site count |
| io_process | info (report-only) | dotted IO/process identifier paths (`io.Process.exit`, `IO.FS.*`, `Process.spawn/exit/output`), case-insensitive namespace-boundary match |

SetOption default mode (relaxations) flags: maxSynthPendingDepth, maxHeartbeats,
synthInstance.maxHeartbeats, maxRecDepth, autoImplicit=true, linter.*=false, hygiene=false.
Tightening options such as autoImplicit=false are NOT findings. Every set_option occurrence
is still counted in option_counts in JSON output. Modes: --set-option-mode
relaxations|max-synth-only|all|off.

EnvMutation clusters are one finding per mutating elab command. The finding records:
mutations (e.g. modifyEnv, setMainModule), reset_extensions (dotted names before .setState,
e.g. auxLemmasExt, Match.matcherExt, sparseCasesOnCacheExt), and use_count. `use_count` is a
**lexical identifier count**: the number of identifier tokens equal to the elab command's
string-literal name (e.g. new_file), including tactic uses — it is not a count of
command-position use sites. modifyEnv/setEnv outside an elab body is reported as a
standalone EnvMutation.

## No-execution boundary and policy assertions

`lean-trust-scan guarantee` prints a machine-readable descriptor
(schema `lean-trust-scan/guarantee/v1`) stating, by construction, that the
scanner executes no artifact code, invokes no compiler/shell/macro-expander,
loads no dynamic libraries, and declares zero runtime dependencies (`[dependencies]`
is empty; the only dev-dependency, `lexer-conformance-corpus`, is used solely by
`tests/corpus_tests.rs` and is not linked into the library or the CLI). The only
`std::process` call in the crate is `std::process::exit` in `main()`. A
self-audit test scans `src/` for process-spawn/dynamic-loader API names and
asserts zero runtime Cargo dependencies. This is a source-level design guarantee
about this crate, not a formal proof about the scanned artifact.

Tri-state policy assertions (`pass` / `fail` / `unknown`) are available both as
library methods (`assert_no_pattern`, `assert_closure_bound`,
`forbid_eval_guarantee`, `run_policy`, `policy_summary`) and CLI flags
(`--assert-no <pattern>`, `--closure-bound <n>`, `--forbid-eval`). `unknown`
means the property cannot be decided (unrecognized pattern, or incomplete
coverage because some files failed to decode **or contain unterminated
literals** — both surface in `lex_diagnostics`) and is never turned into
`pass`. Policy assertions observe the post-`--set-option-mode` report: with
`--set-option-mode off`, `assert_no_pattern("set_option")` passes because
SetOption findings are suppressed by that mode. Policy flags cannot be
combined with `diff`/`--baseline` (a clean usage error).
The closure bound is a lexical hazard-line review
surface (distinct source lines with >= 1 active finding, **excluding the
report-only `set_option` relaxation flood**), not a semantic dependency
closure.

**Coverage / exit-code contract:** the default exit code is still **2 only on
`fail`, 0 on `pass` or `unknown`** (unchanged documented tri-state behaviour).
Because a lex-incomplete file (e.g. an unterminated block comment hiding a
`sorry`) produces no finding and an `unknown` assertion yet exits 0, CI must
opt into fail-closed behaviour explicitly:

* Every scan JSON / JSONL summary carries top-level `"coverage_complete":true|false`
  (false when `file_errors` or `lex_diagnostics` is non-empty); diff JSON/JSONL
  and text output carry the same field/line for the current scan.
* `--fail-closed` makes the CLI exit **3** when lexical coverage is incomplete
  OR any policy assertion is `unknown`, while `fail` (exit 2) keeps precedence.
  This flag is opt-in so existing exit-code behaviour is not silently changed.

## Output is explicitly not a verdict

Every text output, JSON report, JSONL summary and baseline/diff JSON carries a disclaimer:
heuristic static triage, sorry-free is not soundness, not a trust proof, no semantic
adequacy verdict. See DISCLAIMER in src/model.rs.

## Install / build / test

    cargo build --release --offline
    cargo test --offline              # debug
    cargo test --release --offline    # release
    cargo check --offline --no-default-features --lib   # no_std + alloc library

The CLI binary is target/release/lean-trust-scan.

`tests/corpus_tests.rs` pulls `lexer-conformance-corpus` from crates.io, so the
first run needs network access (or a pre-populated cargo cache); `--offline`
works once the crate is cached. It is a dev-dependency only: the library and the
CLI still ship with zero runtime dependencies.

## Lexer conformance corpus

`tests/corpus_tests.rs` runs this crate's real lexer (`lean_trust_scan::lexer::lex`,
not a transcription) against the published `lexer-conformance-corpus`
(<https://crates.io/crates/lexer-conformance-corpus>): ten curated Lean 4 snippets
with hand-audited expected token streams, compared by that crate's token-diff
harness.

The corpus normalizes only the golden side, via explicit named rules
(`collapse_keywords`, `split_hash_commands`, `ungroup_attrs`, `split_symbols`), so
no expectation is weakened to make the lexer pass. lean-trust-scan matches 9 of
the 10 snippets. The one documented deviation is snippet `06_numerals.lean`:
this crate's number scanner accepts only ASCII alphanumerics and underscores, so
`3.5` lexes as three tokens (`3`, `.`, `5`) instead of one. The test pins that
diff exactly, so a change to the number scanner or to the corpus surfaces as a
test failure rather than silent drift.

## CLI examples

Scan one file or a tree as text, JSON or JSONL:

    lean-trust-scan scan path/to/File.lean
    lean-trust-scan scan path/to/File.lean --format json
    lean-trust-scan scan path/to/File.lean --format jsonl
    lean-trust-scan scan SomeDir --ignore 'build' --ignore '*.generated.lean' --ext lean

Gate CI on new findings (baseline JSON):

    lean-trust-scan baseline src/ -o baseline.json
    lean-trust-scan diff --baseline baseline.json src/ --format json
    # exit 0 = clean, exit 2 = regressions (unless --no-fail), exit 1 = usage/IO error

One-step scan + write baseline / diff:

    lean-trust-scan scan src/ --write-baseline baseline.json --format json
    lean-trust-scan scan src/ --baseline baseline.json --format json

Fail directly on hazard kinds:

    lean-trust-scan scan src/ --fail-on sorry,axiom
    lean-trust-scan scan src/ --fail-on warnings   # Warning-severity findings only
    lean-trust-scan scan src/ --fail-on any        # ALL findings, including info kinds

`--fail-on any` gates on every finding regardless of severity: info-level
report-only hazards (`macro`, `elab`, `set_option`, `io_process`) also exit 2.
A `set_option`-only file therefore fails under `--fail-on any`. Use
`--fail-on warnings` to gate only Warning-severity hazards (or list explicit
hazard names). `--fail-on sorry` expands to `sorry` + `sorry_in_instance`.

Tri-state policy gates (exit 2 on fail, 0 on pass/unknown; add `--fail-closed`
for exit 3 on unknown/incomplete coverage):

    lean-trust-scan scan src/ --assert-no eval --assert-no run_cmd
    lean-trust-scan scan src/ --forbid-eval
    lean-trust-scan scan src/ --closure-bound 12
    lean-trust-scan scan src/ --fail-on sorry --fail-closed
    lean-trust-scan baseline src/ --root . -o baseline.json
    lean-trust-scan diff --baseline baseline.json ./src/ --root .

`--root <dir>` relativizes absolute file paths to `dir` for stable display and
fingerprints; without it, absolute paths under the current directory are
relativized to that directory.

Machine-readable no-execution guarantee descriptor:

    lean-trust-scan guarantee

Timing:

    lean-trust-scan scan Challenge.lean --format json --timing > /dev/null
    # elapsed_ms=... is printed to stderr (scan time only)

Default directory ignores: .git, .lake, target, build, node_modules, __pycache__, .cache,
.hg, .svn. Pattern matching supports name globs and /-containing globs with * ? **.
Symlinks are skipped during tree walks; an explicitly named symlink is followed (resolved)
so an explicit request cannot silently scan nothing. Only .lean files are scanned in
directory walks by default (explicitly named files are always scanned). A non-UTF-8 file
encountered in a tree is skipped and recorded in `file_errors` (the rest of the tree is
still scanned); a non-UTF-8 explicitly named file is an error (exit 1).

## Suppression comments

Suppressions are read from comments only (comments are never hazard-scanned):

    theorem t : False := sorry -- trust-scan: ignore[sorry]
    -- trust-scan: ignore[axiom] reason: audited external assumption
    axiom a : False
    -- trust-scan: ignore-file[accepted for this fixture]
    theorem b : False := sorry

Rules:

* A directive on a line suppresses matching findings on that same line (inline use).
* A standalone directive comment line suppresses matching findings on the next code line.
* ignore-file suppresses all matching findings in the file.
* Selector is comma-separated hazard names; sorry expands to sorry + sorry_in_instance;
  all or * matches everything.
* If the bracketed text is not a recognised selector list, it is treated as a free-form
  reason and the selector is all (compatibility with ignore[reason]). Document this
  ambiguity when using reason text that looks like a hazard name.
* Suppressed findings are counted separately; JSON includes suppressions with applied counts,
  `file` attribution (preserved across `ScanReport::merge`, `null` for unnamed in-memory scans)
  and suppressed_findings.

## Baseline and diff JSON

Baseline fingerprints are normalized file + hazard + FNV-1a hash of the whitespace-normalised
source line. The file component is lexically normalized (`\\` → `/`, duplicate `/` collapsed,
leading `./` and `.` segments removed) and absolute paths under `--root` (or under the current
working directory when `--root` is unset) are relativized, so `src/A.lean`, `./src/A.lean` and
`/repo/src/A.lean` produce one key. `Baseline::from_json` also canonicalizes legacy fingerprint
spellings on load (lexical normalization only; an old baseline recorded with an absolute path
outside the current root still needs a re-baseline). Line numbers are deliberately excluded, so
inserting or deleting lines does not create spurious regressions. Duplicate identical lines are
tracked as a multiset count. Diff reports regressions (current count > baseline count per
fingerprint) and resolved entries, plus a per-hazard delta and verdict regression|clean.

Schemas: lean-trust-scan/scan/v1, lean-trust-scan/baseline/v1, lean-trust-scan/diff/v1.
JSONL scan output has one {"type":"finding",...} object per line and a final
{"type":"summary",...} object. JSONL diff output has diff-summary, regression and resolved
lines.

## Library API sketch

    use lean_trust_scan::{scan_str, scan_source_named, ScanOptions, HazardKind,
                          Baseline, diff_against, scan_tree};

    let findings = scan_str("theorem t : False := sorry");
    assert_eq!(findings.len(), 1);

    let report = scan_source_named(src, "Challenge.lean", &ScanOptions::default());
    let base = Baseline::from_report(&report);
    let base_json = base.to_json();
    let parsed = Baseline::from_json(&base_json).unwrap();
    let d = diff_against(&parsed, &report);

    let tree = scan_tree(std::path::Path::new("src"), &ScanOptions::default())?;

Public items include lex, scan_str, scan_source, scan_source_named, scan_file/scan_tree/
scan_paths (std), parse_suppressions, Baseline, diff_against, ScanReport, Finding,
HazardKind, Severity, ScanOptions, SetOptionMode, Suppression, json::parse and json
serialization helpers. See src/lib.rs and src/model.rs.

## Evidence snapshot (Challenge.lean, 2026-12-29 evidence copy)

Measured in RESULTS.md with golden acceptance numbers and discrepancy analysis:

* 516 sorry-family findings = 429 Sorry + 87 SorryInInstance (golden text said 3
  SorryInInstance; the 3 are only the non-trailing have ...; sorry lines; see RESULTS.md)
* 0 axiom / native_decide / implemented_by / @[extern] / unsafe / run_cmd / #guard_msgs /
  #print axioms / add_decl_doc / sorryAx / admit / #eval / panic findings
* exactly 1 EnvMutation cluster (elab "new_file", line 14) with 643 use sites and reset
  extensions auxLemmasExt, Match.matcherExt, sparseCasesOnCacheExt
* macro=1 (line 10473), elab=1 (line 14)
* set_option maxSynthPendingDepth occurrences = 311 (309 x value 1, 2 x value 3;
  Stage-1 claimed 309)
* Results/Main.lean (294 lines, 105 imports) and Results/All.lean (6 lines) clean
* Challenge.lean 1.9 MB scanned in ~32-42 ms release (target < 1 s)

## Deliberate limits

This is not a Lean parser or typechecker, and not a proof checker. False negatives and false
positives are possible:

* Hazards generated by macros/elaborators/reflection at elaboration time (not present as
  literal source tokens) are not seen.
* Interpolated strings s!"..."/m!"..."/f!"..." are lexed as opaque string tokens; code inside
  {...} interpolation is not scanned (conservative false-negative risk).
* implemented_by / extern are only flagged inside @[...] or attribute [...] brackets. A
  variable literally named implemented_by is not flagged.
* SetOption findings are a curated relaxation list; option_counts records all set_option
  occurrences. Add more options in relax_label if needed.
* EnvMutation detection is heuristic: mutation and .setState extension names, plus an
  indentation-based elab command body. Unusual formatting or aliased helpers can be missed.
* SimpPanic only sees source panic/panic! markers; the 942 build-log simp panics described
  by the audit are a runtime phenomenon outside lexical scope.
* Suppressions apply by line; block-comment directive targeting is approximate. Free-form
  ignore[...] reason brackets are ambiguous with selectors.
* Fingerprints use the source line; simultaneous identical-line count changes are tracked by
  multiset counts, not by source position.
* UTF-8 source (a leading BOM is stripped before lexing; finding byte offsets are
  restored to index into the original file). Unterminated block/string/raw/guillemet
  literals emit a file-attributed `lex_diagnostics` warning instead of silently
  swallowing the rest of the file; policies treat non-empty `lex_diagnostics` as
  incomplete coverage (`unknown`, never `pass`), JSON reports
  `coverage_complete:false`, and `--fail-closed` turns that into exit 3. Without
  `--fail-closed`, `unknown` still exits 0 as documented above, so a CI gate
  that wants fail-closed coverage must pass the flag or inspect the JSON field.
  `' sorry '` is not treated as a char literal (char literals are a single char
  or escape).
* Dotted-member suppression trade-off (TS-1): `Foo.sorryAx`/`Foo.panic`/`Foo.modifyEnv`
  are ignored to avoid false positives, so qualified real hazards such as `Lean.sorryAx`
  or `_root_.modifyEnv` are also not reported (bare forms are). Documented limit.
* Schema identifier remains `lean-trust-scan/scan/v1` with backward-compatible additive
  fields (`file_errors`, `lex_diagnostics`, `assertions`, `io_process`, `instance`,
  `coverage_complete`, `partial` hazard key, and suppression `file`).
* No .olean or Lean execution.
* Instance-span detection is lexical: an unusual declaration keyword inside a
  `where`-style instance body could end the span early.
* Path normalization is lexical: `./`, duplicate separators and absolute
  paths under `--root`/cwd are canonicalized, so the same file scanned as
  `src/A.lean`, `./src/A.lean` or an absolute path under the root shares one
  `file`/fingerprint. A path outside the root (or an absolute path scanned from
  a different root without `--root`) remains path-dependent; pass `--root` or
  scan a tree to make labels portable. Output is deterministic for a fixed
  command. [measured]

## Layout

    Cargo.toml
    src/lib.rs       re-exports, crate docs, forbid(unsafe_code)
    src/lexer.rs     Lean-aware lexer (comments, strings, chars, guillemets, raw strings)
    src/model.rs     hazard kinds, findings, suppressions, reports, baseline, diff
    src/scan.rs      scanner, suppression matching, tree walker (std-gated)
    src/json.rs      minimal JSON writer + parser (no serde)
    src/main.rs      std CLI
    tests/scan.rs    fixtures, suppression, baseline, JSON/JSONL, tree tests
    tests/cli.rs     CLI JSON/JSONL, baseline/diff exit codes, fail-on tests
    tests/golden.rs  evidence golden test (skips cleanly if evidence absent)
    tests/corpus_tests.rs  lexer conformance against the lexer-conformance-corpus
                        golden corpus (dev-dependency; see "Lexer conformance corpus")
    tests/fixtures/  adversarial/decoys, hazards, clean, suppression, tree
    scripts/golden.sh
    RESULTS.md

## License

MIT OR Apache-2.0 — see [`LICENSE-MIT`](LICENSE-MIT) and
[`LICENSE-APACHE`](LICENSE-APACHE). Copyright (c) 2026 Casey DiGennaro /
SuperInstance.
