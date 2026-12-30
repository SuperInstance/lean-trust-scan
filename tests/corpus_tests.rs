//! Conformance integration: run lean-trust-scan's REAL lexer against the
//! published `lexer-conformance-corpus` golden corpus.
//!
//! The corpus (crates.io: `lexer-conformance-corpus`) ships ten curated Lean 4
//! snippets with hand-audited expected token streams, plus a token-diff
//! conformance harness (`lexer_conformance_corpus::harness`) with explicit,
//! named normalization profiles.
//!
//! Unlike the corpus crate's own in-crate integration tests (which use
//! read-only transcriptions of each project lexer), this file drives the
//! actual `lean_trust_scan::lexer::lex` function. Nothing here is transcribed:
//! the tokens compared are the ones the shipped scanner produces.
//!
//! Profile: `primitive` — lean-trust-scan emits single-character punctuation,
//! does not classify keywords, and emits comments as separate records. The
//! harness normalizes the golden side accordingly (collapse_keywords,
//! split_hash_commands, ungroup_attrs, split_symbols).
//!
//! Known deviation: lean-trust-scan's number scanner accepts only ASCII
//! alphanumerics and underscores, so `3.5` lexes as three tokens
//! (`3`, `.`, `5`) rather than one. This is a real, documented per-crate
//! difference (see the corpus crate's RESULTS.md), not something the harness
//! normalizes away. The test pins it exactly, so a future change to the
//! number scanner (or to the corpus) shows up as a test failure rather than
//! silently drifting.

use lean_trust_scan::lexer::{lex, TokenKind};
use lexer_conformance_corpus::harness::{self, LexerAdapter, Profile, Row, Token};
use lexer_conformance_corpus::Kind;

/// Adapts lean-trust-scan's real lexer to the corpus harness.
///
/// The scanner returns tokens and comments as separate collections; the corpus
/// schema treats comments as ordinary tokens in source order, so the two
/// streams are merged and sorted by source position here.
struct LeanTrustScanAdapter;

impl LexerAdapter for LeanTrustScanAdapter {
    fn tokenize(&mut self, src: &str) -> Vec<Token> {
        let out = lex(src);
        let mut items: Vec<(usize, Kind, String)> = Vec::new();
        for t in &out.tokens {
            let kind = match t.kind {
                TokenKind::Ident => Kind::Ident,
                TokenKind::Number => Kind::Num,
                TokenKind::Str => Kind::Str,
                TokenKind::Char => Kind::Char,
                TokenKind::Punct(_) => Kind::Sym,
            };
            items.push((t.start, kind, t.text.to_string()));
        }
        for c in &out.comments {
            items.push((c.start, Kind::Comment, c.text.to_string()));
        }
        items.sort_by_key(|x| x.0);
        items
            .into_iter()
            .map(|(_, kind, text)| (kind, text))
            .collect()
    }
}

fn run_corpus() -> harness::Summary {
    let mut adapter = LeanTrustScanAdapter;
    harness::run_all(&mut adapter, &Profile::primitive("lean-trust-scan"))
}

#[test]
fn corpus_snippets_are_all_discovered() {
    assert_eq!(lexer_conformance_corpus::corpus::len(), 10);
    assert!(!lexer_conformance_corpus::corpus::is_empty());
}

#[test]
fn lean_trust_scan_lexer_matches_corpus_except_documented_fractional_numeral() {
    let summary = run_corpus();

    assert_eq!(summary.total, 10);
    assert_eq!(
        summary.passed,
        9,
        "expected 9/10 snippets to pass; the only tolerated deviation is \
         lean-trust-scan's missing fractional-numeral support in \
         06_numerals.lean\n{}",
        summary.render()
    );

    let failures: Vec<&harness::RunReport> = summary.failures().collect();
    assert_eq!(
        failures.len(),
        1,
        "expected exactly one failing snippet\n{}",
        summary.render()
    );
    assert_eq!(
        failures[0].snippet_name,
        "06_numerals.lean",
        "the only tolerated failure is the fractional numeral\n{}",
        failures[0].render()
    );

    // The failure must be exactly the 3.5 -> 3 . 5 split, nothing else.
    let mut saw_delete_35 = false;
    let mut saw_insert_3 = false;
    let mut saw_insert_dot = false;
    let mut saw_insert_5 = false;
    for row in &failures[0].report.rows {
        match row {
            Row::Delete { token } => {
                if token.0 == Kind::Num && token.1 == "3.5" {
                    saw_delete_35 = true;
                }
            }
            Row::Insert { token } => {
                if token.0 == Kind::Num && token.1 == "3" {
                    saw_insert_3 = true;
                }
                if token.0 == Kind::Sym && token.1 == "." {
                    saw_insert_dot = true;
                }
                if token.0 == Kind::Num && token.1 == "5" {
                    saw_insert_5 = true;
                }
            }
            Row::Equal { .. } => {}
        }
    }
    assert!(
        saw_delete_35 && saw_insert_3 && saw_insert_dot && saw_insert_5,
        "unexpected diff for 06_numerals.lean\n{}",
        failures[0].render()
    );
}

#[test]
fn lean_trust_scan_lexer_emits_no_diagnostics_on_corpus_snippets() {
    for snippet in lexer_conformance_corpus::corpus::snippets() {
        let out = lex(snippet.source);
        assert!(
            out.diagnostics.is_empty(),
            "unexpected lexical diagnostics for {}: {:?}",
            snippet.name,
            out.diagnostics
        );
    }
}
