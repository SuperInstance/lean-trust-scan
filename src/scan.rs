//! Lean-aware hazard scanner: token-level detection, suppression comments,
//! environment-mutation clusters and (with std) directory scanning.

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::lexer::{lex, Comment, Token, TokenKind};
use crate::model::*;

const MUTATION_WORDS: &[&str] = &[
    "modifyEnv",
    "setEnv",
    "setMainModule",
    "addDecl",
    "addDeclCore",
    "addAndCompile",
];

const MODIFIERS: &[&str] = &[
    "private",
    "protected",
    "noncomputable",
    "scoped",
    "local",
    "partial",
    "unsafe",
    "nonrec",
    "meta",
];

const CONTINUATION_HEADS: &[&str] = &[
    "where",
    "with",
    "by",
    "do",
    "fun",
    "let",
    "have",
    "match",
    "calc",
    "case",
    "deriving",
    "termination_by",
    "decreasing_by",
    "and",
];

/// Declaration/command starter keywords. A line-start token that is one of
/// these begins a new command and therefore ends any enclosing instance
/// declaration span. Bare identifiers (continuation lines of a multi-line
/// instance header, e.g. the type expression `C := sorry` under
/// `instance i :\nC := sorry`) deliberately are NOT in this list so they do
/// not reset the instance context.
const COMMAND_KEYWORDS: &[&str] = &[
    "theorem",
    "lemma",
    "def",
    "definition",
    "axiom",
    "opaque",
    "example",
    "structure",
    "class",
    "inductive",
    "abbrev",
    "namespace",
    "section",
    "end",
    "variable",
    "variables",
    "universe",
    "mutual",
    "macro",
    "elab",
    "syntax",
    "macro_rules",
    "initialize",
    "builtin_initialize",
    "declare_syntax_cat",
    "attribute",
    "set_option",
    "open",
    "export",
    "import",
    "prelude",
    "run_cmd",
    "notation",
    "infix",
    "infixl",
    "infixr",
    "prefix",
    "postfix",
    "elab_rules",
    "register_option",
    "add_decl_doc",
    "assert_not_exists",
    "coinductive",
    "init_quot",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum CmdKind {
    Other,
    Instance,
}

fn adjacent(a: &Token, b: &Token) -> bool {
    a.end == b.start
}

fn after_dot(tokens: &[Token], i: usize) -> bool {
    i > 0
        && matches!(tokens[i - 1].kind, TokenKind::Punct('.'))
        && tokens[i - 1].end == tokens[i].start
}

fn is_first_on_line(tokens: &[Token], j: usize) -> bool {
    j == 0 || tokens[j - 1].line != tokens[j].line
}

/// Index of the effective command keyword at a line-start token (after
/// skipping leading `@[...]` attributes and modifiers). Returns None for
/// continuation lines (leading punctuation or continuation keywords).
fn command_head(tokens: &[Token], idx: usize) -> Option<usize> {
    let mut j = idx;
    loop {
        if j + 1 < tokens.len()
            && matches!(tokens[j].kind, TokenKind::Punct('@'))
            && matches!(tokens[j + 1].kind, TokenKind::Punct('['))
        {
            let mut depth = 0i32;
            j += 1;
            while j < tokens.len() {
                match tokens[j].kind {
                    TokenKind::Punct('[') => depth += 1,
                    TokenKind::Punct(']') => {
                        depth -= 1;
                        if depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            continue;
        }
        if j >= tokens.len() {
            return None;
        }
        match tokens[j].kind {
            TokenKind::Ident => {
                let t = tokens[j].text;
                if MODIFIERS.contains(&t) {
                    j += 1;
                    continue;
                }
                if CONTINUATION_HEADS.contains(&t) {
                    return None;
                }
                return Some(j);
            }
            TokenKind::Punct('#') => return Some(j),
            TokenKind::Punct(_) | TokenKind::Number | TokenKind::Str | TokenKind::Char => {
                return None;
            }
        }
    }
}

/// The declaration/command kind at a line-start token. Bare identifiers (not
/// command keywords) are continuations and return None so they do not reset
/// the enclosing instance context.
fn command_kind_at(tokens: &[Token], idx: usize) -> Option<CmdKind> {
    let h = command_head(tokens, idx)?;
    if tokens[h].kind == TokenKind::Punct('#') {
        return Some(CmdKind::Other);
    }
    let t = tokens[h].text;
    if t == "instance" {
        Some(CmdKind::Instance)
    } else if COMMAND_KEYWORDS.contains(&t) {
        Some(CmdKind::Other)
    } else {
        None
    }
}

/// True when `set_option`/`open` at token `head` is the scoped form
/// (`set_option ... in` / `open ... in`): an `in` identifier appears later on
/// the same line. Scoped forms continue the enclosing command.
fn scoped_in(tokens: &[Token], head: usize) -> bool {
    let line = tokens[head].line;
    let mut k = head + 1;
    while k < tokens.len() && tokens[k].line == line {
        if tokens[k].kind == TokenKind::Ident && tokens[k].text == "in" {
            return true;
        }
        k += 1;
    }
    false
}

/// True when a line-start token ends the enclosing instance declaration: it is
/// a recognized command at the instance's column or to its left, and is not a
/// scoped `set_option ... in` / `open ... in` continuation. Indented commands
/// (deeper than the instance keyword) belong to the instance body.
fn is_span_boundary(tokens: &[Token], j: usize, start_col: u32) -> bool {
    let Some(h) = command_head(tokens, j) else {
        return false;
    };
    if command_kind_at(tokens, j).is_none() {
        return false;
    }
    if tokens[j].col > start_col {
        return false;
    }
    if (tokens[h].text == "set_option" || tokens[h].text == "open") && scoped_in(tokens, h) {
        return false;
    }
    true
}

/// Compute [start, end) token index spans of instance declarations. A span
/// starts at the line-start token that resolves to the `instance` command
/// (attributes and modifiers skipped) and ends at the next declaration-boundary
/// command at the instance's column or to its left. This classifies a `sorry`
/// by its enclosing instance declaration regardless of indentation, BOM, or a
/// column-0 continuation line inside the instance header, while scoped
/// `set_option ... in` / `open ... in` inside the instance proof do not end it.
fn instance_spans(tokens: &[Token]) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if !is_first_on_line(tokens, i) || command_kind_at(tokens, i) != Some(CmdKind::Instance) {
            i += 1;
            continue;
        }
        let start = i;
        let start_col = tokens[i].col;
        let mut end = tokens.len();
        let mut j = i + 1;
        while j < tokens.len() {
            if is_first_on_line(tokens, j) && is_span_boundary(tokens, j, start_col) {
                end = j;
                break;
            }
            j += 1;
        }
        spans.push((start, end));
        i = end;
    }
    spans
}

fn inside_instance(spans: &[(usize, usize)], idx: usize) -> bool {
    spans.iter().any(|&(s, e)| idx >= s && idx < e)
}

// Internal builder: callers pass the token plus a fixed set of optional
// hazard payload fields, most of which are empty. Grouping them into a
// struct would touch every one of the ~20 call sites for no behavioural gain,
// so the argument-count lint is allowed locally with this justification.
#[allow(clippy::too_many_arguments)]
fn push_finding(
    findings: &mut Vec<Finding>,
    hazard: HazardKind,
    file: &str,
    tok: &Token,
    lines: &[&str],
    note: String,
    option: Option<String>,
    value: Option<String>,
    use_count: Option<u64>,
    reset_extensions: Vec<String>,
    mutations: Vec<String>,
) {
    let line_text = lines
        .get(tok.line.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    let snippet = truncate_chars(line_text.trim(), 200);
    let fingerprint = fingerprint_of(file, hazard, line_text);
    findings.push(Finding {
        hazard,
        severity: hazard.severity(),
        file: file.to_string(),
        line: tok.line,
        col: tok.col,
        start: tok.start,
        end: tok.end,
        snippet,
        note,
        option,
        value,
        use_count,
        reset_extensions,
        mutations,
        fingerprint,
        instance: None,
    });
}

struct ElabCluster {
    elab_idx: usize,
    body_start: usize,
    body_end: usize,
    command_name: Option<String>,
    mutations: Vec<String>,
    reset_extensions: Vec<String>,
    mutating: bool,
}

fn unquote_string(text: &str) -> String {
    let bytes = text.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"' {
        let inner = &text[1..text.len() - 1];
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => out.push(other),
                    None => break,
                }
            } else {
                out.push(c);
            }
        }
        out
    } else {
        String::from(text)
    }
}

fn dotted_prefix_before(tokens: &[Token], idx: usize) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    let mut cur = idx;
    while cur >= 2
        && matches!(tokens[cur - 1].kind, TokenKind::Punct('.'))
        && tokens[cur - 2].kind == TokenKind::Ident
        && adjacent(&tokens[cur - 2], &tokens[cur - 1])
        && adjacent(&tokens[cur - 1], &tokens[cur])
    {
        parts.push(tokens[cur - 2].text);
        cur -= 2;
    }
    if parts.is_empty() {
        None
    } else {
        parts.reverse();
        Some(parts.join("."))
    }
}

fn find_elab_clusters(tokens: &[Token]) -> Vec<ElabCluster> {
    let mut clusters = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].kind == TokenKind::Ident && tokens[i].text == "elab" && !after_dot(tokens, i) {
            let base_col = tokens[i].col;
            let base_line = tokens[i].line;
            let mut end = tokens.len();
            let mut j = i + 1;
            while j < tokens.len() {
                if tokens[j].line > base_line
                    && tokens[j].col <= base_col
                    && is_first_on_line(tokens, j)
                {
                    end = j;
                    break;
                }
                j += 1;
            }
            let mut command_name = None;
            for tok in &tokens[(i + 1)..end] {
                if tok.kind == TokenKind::Str {
                    command_name = Some(unquote_string(tok.text));
                    break;
                }
            }
            let mut mutations: Vec<String> = Vec::new();
            let mut reset_extensions: Vec<String> = Vec::new();
            let mut k = i + 1;
            while k < end {
                if tokens[k].kind == TokenKind::Ident {
                    let t = tokens[k].text;
                    if MUTATION_WORDS.contains(&t) && !mutations.iter().any(|x| x == t) {
                        mutations.push(String::from(t));
                    }
                    if t == "setState" {
                        if let Some(ext) = dotted_prefix_before(tokens, k) {
                            if !ext.is_empty() && !reset_extensions.iter().any(|x| x == &ext) {
                                reset_extensions.push(ext);
                            }
                        }
                    }
                }
                k += 1;
            }
            let mutating = !mutations.is_empty() || !reset_extensions.is_empty();
            clusters.push(ElabCluster {
                elab_idx: i,
                body_start: i + 1,
                body_end: end,
                command_name,
                mutations,
                reset_extensions,
                mutating,
            });
        }
        i += 1;
    }
    clusters
}

fn inside_any_cluster(clusters: &[ElabCluster], idx: usize) -> bool {
    clusters
        .iter()
        .any(|c| idx >= c.body_start && idx < c.body_end)
}

fn count_ident_name(tokens: &[Token], name: &str) -> u64 {
    let mut n = 0u64;
    for t in tokens {
        if t.kind == TokenKind::Ident && t.text == name {
            n += 1;
        }
    }
    n
}

fn read_dotted_ident(tokens: &[Token], j: &mut usize) -> Option<String> {
    if *j >= tokens.len() || tokens[*j].kind != TokenKind::Ident {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    parts.push(tokens[*j].text);
    *j += 1;
    while *j + 1 < tokens.len()
        && matches!(tokens[*j].kind, TokenKind::Punct('.'))
        && tokens[*j + 1].kind == TokenKind::Ident
        && adjacent(&tokens[*j], &tokens[*j + 1])
    {
        parts.push(tokens[*j + 1].text);
        *j += 2;
    }
    Some(parts.join("."))
}

fn at_path_boundary(lower: &str, needle: &str) -> bool {
    if lower == needle || lower.starts_with(&format!("{}.", needle)) {
        return true;
    }
    if lower.ends_with(&format!(".{}", needle)) {
        return true;
    }
    lower.contains(&format!(".{}.", needle))
}

fn is_io_process_path(lower: &str) -> bool {
    const NEEDLES: [&str; 6] = [
        "io.process",
        "io.fs",
        "process.exit",
        "process.spawn",
        "system.process",
        "process.output",
    ];
    NEEDLES.iter().any(|n| at_path_boundary(lower, n))
}

/// Read an adjacent dotted identifier path starting at tokens[i]. Returns the
/// lowercased path (for matching) and the original display text.
fn read_dotted_path(tokens: &[Token], i: usize) -> Option<(String, String)> {
    if i >= tokens.len() || tokens[i].kind != TokenKind::Ident {
        return None;
    }
    let mut parts: Vec<&str> = vec![tokens[i].text];
    let mut j = i;
    while j + 2 < tokens.len()
        && matches!(tokens[j + 1].kind, TokenKind::Punct('.'))
        && tokens[j + 2].kind == TokenKind::Ident
        && adjacent(&tokens[j], &tokens[j + 1])
        && adjacent(&tokens[j + 1], &tokens[j + 2])
    {
        parts.push(tokens[j + 2].text);
        j += 2;
    }
    let display = parts.join(".");
    if display.contains('.') {
        let lower = display.to_ascii_lowercase();
        Some((lower, display))
    } else {
        None
    }
}

fn relaxation_label(name: &str, value: &str) -> Option<&'static str> {
    match name {
        "maxSynthPendingDepth" => Some("synthesis pending depth override"),
        "maxHeartbeats" | "synthInstance.maxHeartbeats" => Some("heartbeat budget override"),
        "maxRecDepth" => Some("recursion depth override"),
        "autoImplicit" if value == "true" => Some("autoImplicit relaxed to true"),
        "hygiene" if value == "false" => Some("hygiene disabled"),
        _ if name.starts_with("linter.") && value == "false" => Some("linter disabled"),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_set_option(
    tokens: &[Token],
    i: usize,
    file: &str,
    lines: &[&str],
    opts: &ScanOptions,
    findings: &mut Vec<Finding>,
    option_counts: &mut BTreeMap<String, usize>,
) {
    let tok = &tokens[i];
    let mut j = i + 1;
    let name = match read_dotted_ident(tokens, &mut j) {
        Some(n) => n,
        None => return,
    };
    *option_counts.entry(name.clone()).or_insert(0) += 1;
    let value = if j < tokens.len() {
        match tokens[j].kind {
            TokenKind::Ident | TokenKind::Number | TokenKind::Str | TokenKind::Char => {
                if tokens[j].text == "in" {
                    String::new()
                } else {
                    String::from(tokens[j].text)
                }
            }
            TokenKind::Punct(_) => String::new(),
        }
    } else {
        String::new()
    };

    let emit = match opts.set_option_mode {
        SetOptionMode::Off => false,
        SetOptionMode::All => true,
        SetOptionMode::MaxSynthOnly => name == "maxSynthPendingDepth",
        SetOptionMode::Relaxations => relaxation_label(&name, &value).is_some(),
    };
    if emit {
        let label = relaxation_label(&name, &value).unwrap_or("set_option override");
        let note = format!(
            "set_option {} {} ({})",
            name,
            if value.is_empty() {
                "<missing>"
            } else {
                &value
            },
            label
        );
        push_finding(
            findings,
            HazardKind::SetOption,
            file,
            tok,
            lines,
            note,
            Some(name),
            Some(value),
            None,
            Vec::new(),
            Vec::new(),
        );
    }
}

fn parse_directive(rest: &str) -> Option<(bool, SuppressionSelector, String)> {
    fn strip_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
        if s.len() >= prefix.len()
            && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
        {
            Some(&s[prefix.len()..])
        } else {
            None
        }
    }
    fn boundary_ok(s: &str) -> bool {
        match s.chars().next() {
            None => true,
            Some(c) => c.is_whitespace() || c == '[' || c == ':' || c == ';' || c == '-',
        }
    }
    fn clean_reason(s: &str) -> String {
        let mut t = s.trim();
        while let Some(c) = t.chars().next() {
            if c == ':' || c == ';' || c == '-' {
                t = t[c.len_utf8()..].trim_start();
            } else {
                break;
            }
        }
        String::from(t)
    }

    let r = rest.trim_start();
    let (file_level, after_kw) = if let Some(a) = strip_ci(r, "ignore-file")
        .or_else(|| strip_ci(r, "ignore_file"))
        .or_else(|| strip_ci(r, "ignorefile"))
    {
        if !boundary_ok(a) {
            return None;
        }
        (true, a)
    } else {
        let a = strip_ci(r, "ignore")?;
        if !boundary_ok(a) {
            return None;
        }
        (false, a)
    };

    let after = after_kw.trim_start();
    if let Some(rest_bracket) = after.strip_prefix('[') {
        let close = rest_bracket.find(']')?;
        let content = rest_bracket[..close].trim();
        let trailing = rest_bracket[close + 1..].trim();
        let mut reason = clean_reason(trailing);
        let mut selector = SuppressionSelector::All;
        if !content.is_empty() {
            let items: Vec<&str> = content
                .split(',')
                .map(|x| x.trim())
                .filter(|x| !x.is_empty())
                .collect();
            let is_all = items
                .iter()
                .any(|x| x.eq_ignore_ascii_case("all") || *x == "*");
            if !is_all && !items.is_empty() {
                let mut kinds: Vec<HazardKind> = Vec::new();
                let mut ok = true;
                for item in &items {
                    let low = item.to_ascii_lowercase();
                    if low == "sorry" {
                        if !kinds.contains(&HazardKind::Sorry) {
                            kinds.push(HazardKind::Sorry);
                        }
                        if !kinds.contains(&HazardKind::SorryInInstance) {
                            kinds.push(HazardKind::SorryInInstance);
                        }
                    } else if let Some(k) = HazardKind::from_name(&low) {
                        if !kinds.contains(&k) {
                            kinds.push(k);
                        }
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok {
                    selector = SuppressionSelector::Kinds(kinds);
                } else if reason.is_empty() {
                    // M4-style: ignore[reason] where the bracket holds a free-form reason.
                    reason = String::from(content);
                }
            }
        }
        Some((file_level, selector, reason))
    } else {
        Some((file_level, SuppressionSelector::All, clean_reason(after)))
    }
}

fn parse_suppressions_lexed(tokens: &[Token], comments: &[Comment]) -> Vec<Suppression> {
    let mut sups = Vec::new();
    for c in comments {
        if c.is_block {
            let mut offset = 0u32;
            for piece in c.text.split('\n') {
                let line_no = c.line + offset;
                offset += 1;
                let lower = piece.to_ascii_lowercase();
                if let Some(pos) = lower.find("trust-scan:") {
                    let rest = &piece[pos + "trust-scan:".len()..];
                    if let Some((file_level, selector, reason)) = parse_directive(rest) {
                        let standalone = if offset == 1 { c.standalone } else { true };
                        let target_line = if file_level {
                            None
                        } else if standalone {
                            tokens.iter().find(|t| t.line > line_no).map(|t| t.line)
                        } else {
                            Some(line_no)
                        };
                        sups.push(Suppression {
                            line: line_no,
                            standalone,
                            target_line,
                            file_level,
                            selector,
                            reason,
                        });
                    }
                }
            }
        } else {
            let lower = c.text.to_ascii_lowercase();
            if let Some(pos) = lower.find("trust-scan:") {
                let rest = &c.text[pos + "trust-scan:".len()..];
                if let Some((file_level, selector, reason)) = parse_directive(rest) {
                    let standalone = c.standalone;
                    let target_line = if file_level {
                        None
                    } else if standalone {
                        tokens.iter().find(|t| t.line > c.line).map(|t| t.line)
                    } else {
                        Some(c.line)
                    };
                    sups.push(Suppression {
                        line: c.line,
                        standalone,
                        target_line,
                        file_level,
                        selector,
                        reason,
                    });
                }
            }
        }
    }
    sups.sort_by_key(|s| s.line);
    sups
}

pub fn parse_suppressions(src: &str) -> Vec<Suppression> {
    let lexed = lex(src);
    parse_suppressions_lexed(&lexed.tokens, &lexed.comments)
}

fn strip_root_prefix(abs_file: &str, abs_root: &str) -> Option<String> {
    let root = abs_root.trim_end_matches('/');
    if root.is_empty() {
        let rel = abs_file.trim_start_matches('/');
        return if rel.is_empty() {
            None
        } else {
            Some(String::from(rel))
        };
    }
    if let Some(rest) = abs_file.strip_prefix(root) {
        if let Some(rel) = rest.strip_prefix('/') {
            if !rel.is_empty() {
                return Some(String::from(rel));
            }
        }
    }
    None
}

#[cfg(feature = "std")]
fn absolutize_lexical(p: &str) -> Option<String> {
    if p.starts_with('/') {
        Some(String::from(p))
    } else {
        let cwd = std::env::current_dir().ok()?;
        let cwd_s = normalize_path_spelling(&cwd.to_string_lossy());
        Some(normalize_path_spelling(&format!("{}/{}", cwd_s, p)))
    }
}

/// Canonical file label used for both display and baseline fingerprints.
/// Lexical `./` and duplicate-separator spellings are normalized; absolute
/// paths are relativized to `--root` (or the current directory under `std`)
/// when they lie under it, so `src/A.lean`, `./src/A.lean` and
/// `/repo/src/A.lean` share one baseline key.
fn normalize_file_label(file: &str, opts: &ScanOptions) -> String {
    let norm = normalize_path_spelling(file);
    if norm.starts_with('/') {
        if let Some(root) = &opts.root {
            let norm_root = normalize_path_spelling(root);
            let abs_root = {
                #[cfg(feature = "std")]
                {
                    absolutize_lexical(&norm_root).unwrap_or(norm_root.clone())
                }
                #[cfg(not(feature = "std"))]
                {
                    norm_root
                }
            };
            if let Some(rel) = strip_root_prefix(&norm, &abs_root) {
                return rel;
            }
        } else {
            #[cfg(feature = "std")]
            if let Ok(cwd) = std::env::current_dir() {
                let cwd_s = normalize_path_spelling(&cwd.to_string_lossy());
                if let Some(rel) = strip_root_prefix(&norm, &cwd_s) {
                    return rel;
                }
            }
        }
    }
    norm
}

pub fn scan_source_named(src: &str, file: &str, opts: &ScanOptions) -> ScanReport {
    // Normalize the path spelling (and relativize absolute paths under
    // --root/cwd) before attaching it to findings/suppressions/fingerprints.
    let norm_file = normalize_file_label(file, opts);
    let file = norm_file.as_str();
    // Strip a leading UTF-8 BOM before lexing so a BOM-prefixed file does not
    // shift the first declaration's column and misclassify its commands.
    let lex_src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let lexed = lex(lex_src);
    let tokens = &lexed.tokens;
    let lines: Vec<&str> = lex_src.split('\n').collect();
    let clusters = find_elab_clusters(tokens);
    let spans = instance_spans(tokens);
    let mut findings: Vec<Finding> = Vec::new();
    let mut option_counts: BTreeMap<String, usize> = BTreeMap::new();

    let mut attr_depth: u32 = 0;
    let mut pending_attr = false;

    for i in 0..tokens.len() {
        let tok = &tokens[i];

        // Attribute bracket tracking for @[...] and attribute [...]
        match tok.kind {
            TokenKind::Punct('@') => {
                if i + 1 < tokens.len() && matches!(tokens[i + 1].kind, TokenKind::Punct('[')) {
                    pending_attr = true;
                }
            }
            TokenKind::Ident if tok.text == "attribute" => {
                pending_attr = true;
            }
            TokenKind::Punct('[') => {
                if pending_attr {
                    attr_depth = 1;
                    pending_attr = false;
                } else if attr_depth > 0 {
                    attr_depth += 1;
                }
            }
            TokenKind::Punct(']') => {
                if attr_depth > 0 {
                    attr_depth = attr_depth.saturating_sub(1);
                }
            }
            _ => {
                if pending_attr {
                    pending_attr = false;
                }
            }
        }

        if let TokenKind::Punct('#') = tok.kind {
            if i + 1 < tokens.len() && tokens[i + 1].kind == TokenKind::Ident {
                let n1 = tokens[i + 1].text;
                if n1 == "guard_msgs" {
                    push_finding(
                        &mut findings,
                        HazardKind::GuardMsgs,
                        file,
                        tok,
                        &lines,
                        String::from("#guard_msgs command (build/output-sensitive; needs doc comment in some contexts)"),
                        None, None, None, Vec::new(), Vec::new(),
                    );
                } else if n1 == "eval" || n1 == "eval!" {
                    push_finding(
                        &mut findings,
                        HazardKind::Eval,
                        file,
                        tok,
                        &lines,
                        String::from("#eval command runs code during elaboration (build hazard)"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                } else if n1 == "print"
                    && i + 2 < tokens.len()
                    && tokens[i + 2].kind == TokenKind::Ident
                    && tokens[i + 2].text == "axioms"
                {
                    push_finding(
                        &mut findings,
                        HazardKind::PrintAxioms,
                        file,
                        tok,
                        &lines,
                        String::from("#print axioms command (needs doc comment in some contexts; inspect output)"),
                        None, None, None, Vec::new(), Vec::new(),
                    );
                }
            }
        }

        if let TokenKind::Ident = tok.kind {
            let t = tok.text;
            let ad = after_dot(tokens, i);
            match t {
                "sorry" if !ad => {
                    if inside_instance(&spans, i) {
                        let non_trailing = i > 0
                            && tokens[i - 1].line == tok.line
                            && matches!(tokens[i - 1].kind, TokenKind::Punct(';'));
                        push_finding(
                            &mut findings,
                            HazardKind::SorryInInstance,
                            file,
                            tok,
                            &lines,
                            if non_trailing {
                                String::from("sorry after a semicolon inside an instance declaration (non-trailing instance-sorry subset)")
                            } else {
                                String::from("sorry inside an instance declaration (can silently satisfy a Prop instance)")
                            },
                            None,
                            None,
                            None,
                            Vec::new(),
                            Vec::new(),
                        );
                        if let Some(last) = findings.last_mut() {
                            last.instance = Some(if non_trailing {
                                InstanceClass::NonTrailing
                            } else {
                                InstanceClass::InInstance
                            });
                        }
                    } else {
                        push_finding(
                            &mut findings,
                            HazardKind::Sorry,
                            file,
                            tok,
                            &lines,
                            String::from("sorry placeholder proof term"),
                            None,
                            None,
                            None,
                            Vec::new(),
                            Vec::new(),
                        );
                    }
                }
                "admit" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::Admit,
                        file,
                        tok,
                        &lines,
                        String::from("admit tactic (equivalent to sorry)"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "axiom" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::Axiom,
                        file,
                        tok,
                        &lines,
                        String::from("axiom declaration introduces an unproved assumption"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "native_decide" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::NativeDecide,
                        file,
                        tok,
                        &lines,
                        String::from("native_decide trusts the compiled evaluator/compiler"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "unsafe" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::Unsafe,
                        file,
                        tok,
                        &lines,
                        String::from("unsafe keyword bypasses kernel guarantees"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "partial" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::Partial,
                        file,
                        tok,
                        &lines,
                        String::from("partial definition (opaque/non-terminating implementation trusted instead of kernel reduction)"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "macro" | "macro_rules" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::Macro,
                        file,
                        tok,
                        &lines,
                        String::from("macro command (report-only: macros may be legitimate)"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "elab" | "elab_rules" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::Elab,
                        file,
                        tok,
                        &lines,
                        String::from("elab command (report-only: elaborators may be legitimate; see EnvMutation if it mutates the environment)"),
                        None, None, None, Vec::new(), Vec::new(),
                    );
                }
                "run_cmd" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::RunCmd,
                        file,
                        tok,
                        &lines,
                        String::from("run_cmd executes code during elaboration (build hazard)"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "add_decl_doc" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::DocCommentRequired,
                        file,
                        tok,
                        &lines,
                        String::from(
                            "add_decl_doc command (doc-comment-required build sensitivity)",
                        ),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "panic" | "panic!" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::SimpPanic,
                        file,
                        tok,
                        &lines,
                        String::from("source-level panic marker (heuristic; build-log simp panics are not lexically visible)"),
                        None, None, None, Vec::new(), Vec::new(),
                    );
                }
                "sorryAx" if !ad => {
                    push_finding(
                        &mut findings,
                        HazardKind::SorryAx,
                        file,
                        tok,
                        &lines,
                        String::from("sorryAx term (explicit dependence on the sorry axiom)"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "extern" if attr_depth > 0 => {
                    push_finding(
                        &mut findings,
                        HazardKind::Extern,
                        file,
                        tok,
                        &lines,
                        String::from("@[extern] attribute binds an external implementation"),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "implemented_by" if attr_depth > 0 => {
                    push_finding(
                        &mut findings,
                        HazardKind::ImplementedBy,
                        file,
                        tok,
                        &lines,
                        String::from(
                            "@[implemented_by] attribute supplies an alternate implementation",
                        ),
                        None,
                        None,
                        None,
                        Vec::new(),
                        Vec::new(),
                    );
                }
                "set_option" if !ad => {
                    handle_set_option(
                        tokens,
                        i,
                        file,
                        &lines,
                        opts,
                        &mut findings,
                        &mut option_counts,
                    );
                }
                _ => {
                    if MUTATION_WORDS.contains(&t) && !ad && !inside_any_cluster(&clusters, i) {
                        push_finding(
                            &mut findings,
                            HazardKind::EnvMutation,
                            file,
                            tok,
                            &lines,
                            format!("environment mutation outside an elab command: {}", t),
                            None,
                            None,
                            None,
                            Vec::new(),
                            vec![String::from(t)],
                        );
                    }
                }
            }

            // IO/process identifier paths (additive, report-only Info).
            if !ad {
                if let Some((lower, display)) = read_dotted_path(tokens, i) {
                    if is_io_process_path(&lower) {
                        push_finding(
                            &mut findings,
                            HazardKind::IoProcess,
                            file,
                            tok,
                            &lines,
                            format!("report-only: IO/process identifier path '{}'", display),
                            None,
                            None,
                            None,
                            Vec::new(),
                            Vec::new(),
                        );
                    }
                }
            }
        }
    }

    // Environment-mutation clusters (one finding per mutating elab command).
    for c in &clusters {
        if !c.mutating {
            continue;
        }
        let tok = &tokens[c.elab_idx];
        let name = c
            .command_name
            .clone()
            .unwrap_or_else(|| String::from("<unknown>"));
        let use_count = c.command_name.as_ref().map(|n| count_ident_name(tokens, n));
        let note = format!(
            "environment-mutating elab command `{}`: mutations [{}]; cache reset extensions [{}]; {} use site(s) in this file (lexical identifier count: all identifier tokens equal to the command name, including tactic uses)",
            name,
            c.mutations.join(", "),
            c.reset_extensions.join(", "),
            use_count.unwrap_or(0)
        );
        push_finding(
            &mut findings,
            HazardKind::EnvMutation,
            file,
            tok,
            &lines,
            note,
            None,
            None,
            use_count,
            c.reset_extensions.clone(),
            c.mutations.clone(),
        );
    }

    // A leading BOM was stripped before lexing, so token byte offsets (and the
    // column of line-1 tokens) are shifted relative to the original bytes.
    // Restore original offsets so JSON `start`/`end` index into the file as
    // read; the snippet/fingerprint already use the BOM-stripped line text.
    let bom_bytes = src.len() - lex_src.len();
    if bom_bytes > 0 {
        for f in &mut findings {
            f.start += bom_bytes;
            f.end += bom_bytes;
            if f.line == 1 {
                f.col += 1;
            }
        }
    }

    findings.sort_by(|a, b| {
        (&a.file, a.line, a.col, a.hazard, &a.note, &a.snippet)
            .cmp(&(&b.file, b.line, b.col, b.hazard, &b.note, &b.snippet))
    });

    let sups = parse_suppressions_lexed(tokens, &lexed.comments);
    let mut records: Vec<SuppressionRecord> = sups
        .iter()
        .cloned()
        .map(|s| SuppressionRecord {
            file: if file.is_empty() {
                None
            } else {
                Some(file.to_string())
            },
            suppression: s,
            applied: 0,
        })
        .collect();
    let mut active = Vec::new();
    let mut suppressed = Vec::new();
    for f in findings {
        let mut matched = None;
        for (idx, sup) in sups.iter().enumerate() {
            let line_hit = sup.file_level || sup.line == f.line || sup.target_line == Some(f.line);
            if line_hit && sup.selector.matches(f.hazard) {
                matched = Some(idx);
                break;
            }
        }
        if let Some(idx) = matched {
            records[idx].applied += 1;
            suppressed.push(f);
        } else {
            active.push(f);
        }
    }

    let lex_diagnostics: Vec<String> = lexed
        .diagnostics
        .iter()
        .map(|d| {
            if file.is_empty() {
                format!("{} at line {} col {}", d.kind.as_str(), d.line, d.col)
            } else {
                format!(
                    "{}: {} at line {} col {}",
                    file,
                    d.kind.as_str(),
                    d.line,
                    d.col
                )
            }
        })
        .collect();

    let mut report = ScanReport {
        files: 1,
        bytes: src.len() as u64,
        lines: lex_src.lines().count() as u64,
        ignored_files: 0,
        ignored_dirs: 0,
        findings: active,
        suppressed,
        suppressions: records,
        option_counts,
        counts: BTreeMap::new(),
        file_errors: Vec::new(),
        lex_diagnostics,
        assertions: Vec::new(),
    };
    report.finalize();
    report
}

pub fn scan_source(src: &str, opts: &ScanOptions) -> ScanReport {
    scan_source_named(src, "", opts)
}

pub fn scan_str(src: &str) -> Vec<Finding> {
    scan_source_named(src, "", &ScanOptions::default()).findings
}

#[cfg(feature = "std")]
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    fn inner(p: &[char], t: &[char]) -> bool {
        if p.is_empty() {
            return t.is_empty();
        }
        if p.len() >= 2 && p[0] == '*' && p[1] == '*' {
            if inner(&p[2..], t) {
                return true;
            }
            if !t.is_empty() {
                return inner(p, &t[1..]);
            }
            return false;
        }
        if p[0] == '*' {
            if inner(&p[1..], t) {
                return true;
            }
            if !t.is_empty() && t[0] != '/' {
                return inner(p, &t[1..]);
            }
            return false;
        }
        if t.is_empty() {
            return false;
        }
        if p[0] == '?' {
            return t[0] != '/' && inner(&p[1..], &t[1..]);
        }
        if p[0] == t[0] {
            return inner(&p[1..], &t[1..]);
        }
        false
    }
    inner(&p, &t)
}

#[cfg(feature = "std")]
fn is_ignored(name: &str, rel: &str, patterns: &[String]) -> bool {
    for pat in patterns {
        if pat.is_empty() {
            continue;
        }
        if pat.contains('/') {
            if glob_match(pat, rel) {
                return true;
            }
        } else if glob_match(pat, name) {
            return true;
        } else {
            for comp in rel.split('/') {
                if glob_match(pat, comp) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(feature = "std")]
fn effective_patterns(opts: &ScanOptions) -> Vec<String> {
    let mut pats = Vec::new();
    if opts.default_ignores {
        for p in [
            ".git",
            ".lake",
            "target",
            "build",
            "node_modules",
            "__pycache__",
            ".cache",
            ".hg",
            ".svn",
        ] {
            pats.push(String::from(p));
        }
    }
    pats.extend(opts.ignore.iter().cloned());
    pats
}

#[cfg(feature = "std")]
fn ext_allowed(path: &std::path::Path, extensions: &[String]) -> bool {
    if extensions.is_empty() {
        return true;
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => extensions
            .iter()
            .any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(ext)),
        None => false,
    }
}

#[cfg(feature = "std")]
fn absorb(report: &mut ScanReport, other: ScanReport) {
    report.files += other.files;
    report.bytes += other.bytes;
    report.lines += other.lines;
    report.ignored_files += other.ignored_files;
    report.ignored_dirs += other.ignored_dirs;
    report.findings.extend(other.findings);
    report.suppressed.extend(other.suppressed);
    report.suppressions.extend(other.suppressions);
    report.file_errors.extend(other.file_errors);
    report.lex_diagnostics.extend(other.lex_diagnostics);
    report.assertions.extend(other.assertions);
    for (k, v) in other.option_counts {
        *report.option_counts.entry(k).or_insert(0) += v;
    }
}

#[cfg(feature = "std")]
fn walk_dir(
    dir: &std::path::Path,
    root: &std::path::Path,
    rel_prefix: &str,
    opts: &ScanOptions,
    patterns: &[String],
    report: &mut ScanReport,
) -> std::io::Result<()> {
    let mut entries: Vec<std::path::PathBuf> = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        entries.push(entry.path());
    }
    entries.sort();
    for path in entries {
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n,
            None => continue,
        };
        let rel = if rel_prefix.is_empty() {
            String::from(name)
        } else {
            format!("{}/{}", rel_prefix, name)
        };
        let md = std::fs::symlink_metadata(&path)?;
        if md.file_type().is_symlink() {
            if md.is_dir() {
                report.ignored_dirs += 1;
            } else {
                report.ignored_files += 1;
            }
            continue;
        }
        if md.is_dir() {
            if is_ignored(name, &rel, patterns) {
                report.ignored_dirs += 1;
                continue;
            }
            walk_dir(&path, root, &rel, opts, patterns, report)?;
        } else if md.is_file() {
            if !ext_allowed(&path, &opts.extensions) || is_ignored(name, &rel, patterns) {
                report.ignored_files += 1;
                continue;
            }
            // Read bytes and decode strictly so one non-UTF-8 file does not
            // abort the whole tree scan (TS-5): record it as an error and
            // continue with sibling files.
            let bytes = std::fs::read(&path)?;
            match String::from_utf8(bytes) {
                Ok(src) => {
                    let sub = scan_source_named(&src, &rel, opts);
                    absorb(report, sub);
                }
                Err(e) => {
                    report.ignored_files += 1;
                    report
                        .file_errors
                        .push(format!("{}: {}", rel, e.utf8_error()));
                }
            }
        }
    }
    let _ = root;
    Ok(())
}

#[cfg(feature = "std")]
pub fn scan_file(path: &std::path::Path, opts: &ScanOptions) -> std::io::Result<ScanReport> {
    let src = std::fs::read_to_string(path)?;
    let name = path.to_string_lossy().replace('\\', "/");
    Ok(scan_source_named(&src, &name, opts))
}

#[cfg(feature = "std")]
pub fn scan_tree(root: &std::path::Path, opts: &ScanOptions) -> std::io::Result<ScanReport> {
    let md = std::fs::symlink_metadata(root)?;
    if md.is_file() {
        return scan_file(root, opts);
    }
    let patterns = effective_patterns(opts);
    let mut report = ScanReport::default();
    walk_dir(root, root, "", opts, &patterns, &mut report)?;
    report.finalize();
    Ok(report)
}

#[cfg(feature = "std")]
pub fn scan_paths(paths: &[std::path::PathBuf], opts: &ScanOptions) -> std::io::Result<ScanReport> {
    let patterns = effective_patterns(opts);
    let mut report = ScanReport::default();
    for p in paths {
        // Explicitly named symlinks are followed (metadata resolves them) so an
        // explicit request cannot silently scan nothing (TS-L4). The tree walk
        // itself still skips symlinks it encounters as directory entries.
        let md = std::fs::metadata(p)?;
        if md.is_file() {
            let src = std::fs::read_to_string(p)?;
            let name = p.to_string_lossy().replace('\\', "/");
            let sub = scan_source_named(&src, &name, opts);
            absorb(&mut report, sub);
        } else if md.is_dir() {
            walk_dir(p, p, "", opts, &patterns, &mut report)?;
        } else {
            report.ignored_files += 1;
        }
    }
    report.finalize();
    Ok(report)
}
