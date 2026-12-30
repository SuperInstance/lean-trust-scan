//! Lean-aware lexical scanner.
//!
//! This is a hand-written lexer (no regex, no external deps). It understands
//! enough Lean 4 lexical structure to avoid scanning comments, strings, char
//! literals and guillemet-escaped identifiers:
//!
//! * line comments  -- ... (to end of line)
//! * block comments /- ... -/ (nestable, also /-- and /-! doc comments)
//! * string literals "..." with backslash escapes (and r"..." / r#"..."# raw strings)
//! * char literals 'a', '\n' (single quotes after identifiers are primes)
//! * guillemet identifiers «...» (kept opaque; «sorry» is not the keyword sorry)
//! * unicode identifiers and numeric literals
//!
//! Comments are returned separately so suppression directives can be parsed
//! without ever making comment text visible to hazard detection.

use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TokenKind {
    Ident,
    Number,
    Str,
    Char,
    Punct(char),
}

#[derive(Clone, Copy, Debug)]
pub struct Token<'a> {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
    pub line: u32,
    pub col: u32,
    pub text: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct Comment<'a> {
    pub start: usize,
    pub end: usize,
    pub line: u32,
    pub col: u32,
    pub text: &'a str,
    /// True when only whitespace precedes the comment on its start line.
    pub standalone: bool,
    pub is_block: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LexDiagKind {
    UnterminatedBlockComment,
    UnterminatedString,
    UnterminatedRawString,
    UnterminatedGuillemet,
}

impl LexDiagKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LexDiagKind::UnterminatedBlockComment => "unterminated block comment",
            LexDiagKind::UnterminatedString => "unterminated string literal",
            LexDiagKind::UnterminatedRawString => "unterminated raw string literal",
            LexDiagKind::UnterminatedGuillemet => "unterminated guillemet identifier",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct LexDiagnostic {
    pub kind: LexDiagKind,
    pub line: u32,
    pub col: u32,
}

#[derive(Debug, Default)]
pub struct LexOutput<'a> {
    pub tokens: Vec<Token<'a>>,
    pub comments: Vec<Comment<'a>>,
    /// Non-fatal lexical warnings (e.g. unterminated literals) that would
    /// otherwise silently swallow the rest of the file.
    pub diagnostics: Vec<LexDiagnostic>,
}

#[derive(Clone, Copy)]
struct Cursor<'a> {
    src: &'a str,
    pos: usize,
    line: u32,
    col: u32,
    line_start: usize,
}

impl<'a> Cursor<'a> {
    fn new(src: &'a str) -> Self {
        Cursor {
            src,
            pos: 0,
            line: 1,
            col: 0,
            line_start: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.col = 0;
            self.line_start = self.pos;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn starts_with(&self, s: &str) -> bool {
        self.src[self.pos..].starts_with(s)
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn prefix_is_ws(&self, start: usize) -> bool {
        self.src[self.line_start..start]
            .chars()
            .all(|c| c == ' ' || c == '\t')
    }
}

pub fn is_ident_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

pub fn is_ident_continue(c: char) -> bool {
    c == '_' || c == '\'' || c == '!' || c == '?' || c.is_alphanumeric()
}

/// Lex Lean source into tokens and comments.
pub fn lex(src: &str) -> LexOutput<'_> {
    let mut cur = Cursor::new(src);
    let mut out = LexOutput::default();

    while let Some(c) = cur.peek() {
        // Whitespace
        if c.is_whitespace() {
            cur.bump();
            continue;
        }

        // Line comment -- ...
        if cur.starts_with("--") {
            let start = cur.pos;
            let line = cur.line;
            let col = cur.col;
            let standalone = cur.prefix_is_ws(start);
            while let Some(ch) = cur.peek() {
                if ch == '\n' {
                    break;
                }
                cur.bump();
            }
            let end = cur.pos;
            out.comments.push(Comment {
                start,
                end,
                line,
                col,
                text: &src[start..end],
                standalone,
                is_block: false,
            });
            continue;
        }

        // Nested block comment /- ... -/
        if cur.starts_with("/-") {
            let start = cur.pos;
            let line = cur.line;
            let col = cur.col;
            let standalone = cur.prefix_is_ws(start);
            cur.bump();
            cur.bump();
            let mut depth: u32 = 1;
            while depth > 0 {
                if cur.peek().is_none() {
                    break;
                }
                if cur.starts_with("/-") {
                    cur.bump();
                    cur.bump();
                    depth += 1;
                } else if cur.starts_with("-/") {
                    cur.bump();
                    cur.bump();
                    depth -= 1;
                } else {
                    cur.bump();
                }
            }
            let end = cur.pos;
            if depth > 0 {
                out.diagnostics.push(LexDiagnostic {
                    kind: LexDiagKind::UnterminatedBlockComment,
                    line,
                    col,
                });
            }
            out.comments.push(Comment {
                start,
                end,
                line,
                col,
                text: &src[start..end],
                standalone,
                is_block: true,
            });
            continue;
        }

        // Raw string literal: r"..." or r#"..."# (also r##"..."##)
        if c == 'r' {
            let rest = cur.rest();
            let after_r = &rest[1..];
            let hashes = after_r.bytes().take_while(|&b| b == b'#').count();
            if after_r[hashes..].starts_with('"') {
                let start = cur.pos;
                let line = cur.line;
                let col = cur.col;
                cur.bump(); // r
                for _ in 0..hashes {
                    cur.bump(); // #
                }
                cur.bump(); // opening "
                let mut closed = false;
                loop {
                    match cur.peek() {
                        None => break,
                        Some('"') => {
                            // Check for matching hash suffix.
                            let mut ok = true;
                            let bytes = cur.src.as_bytes();
                            let mut p = cur.pos + 1;
                            for _ in 0..hashes {
                                if p < bytes.len() && bytes[p] == b'#' {
                                    p += 1;
                                } else {
                                    ok = false;
                                    break;
                                }
                            }
                            if ok {
                                cur.bump(); // closing "
                                for _ in 0..hashes {
                                    cur.bump(); // #
                                }
                                closed = true;
                                break;
                            } else {
                                cur.bump();
                            }
                        }
                        Some(_) => {
                            cur.bump();
                        }
                    }
                }
                let end = cur.pos;
                if !closed {
                    out.diagnostics.push(LexDiagnostic {
                        kind: LexDiagKind::UnterminatedRawString,
                        line,
                        col,
                    });
                }
                out.tokens.push(Token {
                    kind: TokenKind::Str,
                    start,
                    end,
                    line,
                    col,
                    text: &src[start..end],
                });
                continue;
            }
        }

        // String literal "..." (and s!"...", m!"...", f!"..." where s!/m!/f! is an ident token)
        if c == '"' {
            let start = cur.pos;
            let line = cur.line;
            let col = cur.col;
            cur.bump(); // opening "
            let mut closed = false;
            loop {
                match cur.peek() {
                    None => break,
                    Some('\\') => {
                        cur.bump();
                        if cur.peek().is_some() {
                            cur.bump();
                        }
                    }
                    Some('"') => {
                        cur.bump();
                        closed = true;
                        break;
                    }
                    Some(_) => {
                        cur.bump();
                    }
                }
            }
            let end = cur.pos;
            if !closed {
                out.diagnostics.push(LexDiagnostic {
                    kind: LexDiagKind::UnterminatedString,
                    line,
                    col,
                });
            }
            out.tokens.push(Token {
                kind: TokenKind::Str,
                start,
                end,
                line,
                col,
                text: &src[start..end],
            });
            continue;
        }

        // Character literal: 'x', '\n', '\'', '\"', '\u{...}' (a single
        // character or escape). A malformed run like `' sorry '` is NOT treated
        // as a char literal so its tokens (e.g. `sorry`) remain visible.
        if c == '\'' {
            let start = cur.pos;
            let line = cur.line;
            let col = cur.col;
            let mut trial = cur;
            let mut ok = false;
            trial.bump(); // opening '
            match trial.peek() {
                Some('\\') => {
                    trial.bump(); // backslash
                    if trial.peek() == Some('u') {
                        // \u{XXXX}
                        trial.bump();
                        if trial.peek() == Some('{') {
                            trial.bump();
                            let mut digits = 0usize;
                            while let Some(h) = trial.peek() {
                                if h == '}' {
                                    break;
                                }
                                if !h.is_ascii_hexdigit() {
                                    break;
                                }
                                trial.bump();
                                digits += 1;
                            }
                            if digits > 0 && trial.peek() == Some('}') {
                                trial.bump();
                                if trial.peek() == Some('\'') {
                                    trial.bump();
                                    ok = true;
                                }
                            }
                        }
                    } else {
                        // \<single char> escape (e.g. \', \", \\, \n, \t)
                        trial.bump();
                        if trial.peek() == Some('\'') {
                            trial.bump();
                            ok = true;
                        }
                    }
                }
                Some(ch) if ch != '\n' && ch != '\'' => {
                    // single character, then the closing quote
                    trial.bump();
                    if trial.peek() == Some('\'') {
                        trial.bump();
                        ok = true;
                    }
                }
                _ => {}
            }
            if ok {
                cur = trial;
                let end = cur.pos;
                out.tokens.push(Token {
                    kind: TokenKind::Char,
                    start,
                    end,
                    line,
                    col,
                    text: &src[start..end],
                });
            } else {
                cur.bump();
                out.tokens.push(Token {
                    kind: TokenKind::Punct('\''),
                    start,
                    end: cur.pos,
                    line,
                    col,
                    text: &src[start..cur.pos],
                });
            }
            continue;
        }

        // Guillemet-escaped identifier: «anything until »»
        if c == '«' {
            let start = cur.pos;
            let line = cur.line;
            let col = cur.col;
            cur.bump();
            let mut closed = false;
            while let Some(ch) = cur.peek() {
                cur.bump();
                if ch == '»' {
                    closed = true;
                    break;
                }
            }
            let end = cur.pos;
            if !closed {
                out.diagnostics.push(LexDiagnostic {
                    kind: LexDiagKind::UnterminatedGuillemet,
                    line,
                    col,
                });
            }
            out.tokens.push(Token {
                kind: TokenKind::Ident,
                start,
                end,
                line,
                col,
                text: &src[start..end],
            });
            continue;
        }

        // Identifier / keyword
        if is_ident_start(c) {
            let start = cur.pos;
            let line = cur.line;
            let col = cur.col;
            cur.bump();
            while let Some(ch) = cur.peek() {
                if is_ident_continue(ch) {
                    cur.bump();
                } else {
                    break;
                }
            }
            let end = cur.pos;
            out.tokens.push(Token {
                kind: TokenKind::Ident,
                start,
                end,
                line,
                col,
                text: &src[start..end],
            });
            continue;
        }

        // Numeric literal (digits, underscores, hex digits; leave '.' as punct)
        if c.is_ascii_digit() {
            let start = cur.pos;
            let line = cur.line;
            let col = cur.col;
            cur.bump();
            while let Some(ch) = cur.peek() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    cur.bump();
                } else {
                    break;
                }
            }
            let end = cur.pos;
            out.tokens.push(Token {
                kind: TokenKind::Number,
                start,
                end,
                line,
                col,
                text: &src[start..end],
            });
            continue;
        }

        // Any other character: single-character punctuation/operator token.
        let start = cur.pos;
        let line = cur.line;
        let col = cur.col;
        cur.bump();
        let end = cur.pos;
        out.tokens.push(Token {
            kind: TokenKind::Punct(c),
            start,
            end,
            line,
            col,
            text: &src[start..end],
        });
    }

    out
}
