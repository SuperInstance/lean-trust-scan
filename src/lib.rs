//! # lean-trust-scan
//!
//! A zero-dependency, Lean-aware, lexer-level static scanner for trust and
//! build hazards in Lean 4 source files.
//!
//! **This is heuristic triage, not a proof.** A sorry-free scan does not mean
//! a development is sound, and this crate makes no semantic-adequacy verdict.
//! It never executes Lean code and never builds `.olean` files; it only reads
//! UTF-8 source text through a hand-written Lean lexer (no regex).
//!
//! The library is `no_std` + `alloc` capable when the default `std` feature
//! is disabled; file-system and directory scanning are gated behind `std`.

#![forbid(unsafe_code)]
#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod json;
pub mod lexer;
mod model;
pub mod policy;
mod scan;

pub use lexer::{lex, Comment, LexDiagKind, LexDiagnostic, LexOutput, Token, TokenKind};
pub use model::*;
pub use scan::{parse_suppressions, scan_source, scan_source_named, scan_str};

#[cfg(feature = "std")]
pub use scan::{scan_file, scan_paths, scan_tree};
