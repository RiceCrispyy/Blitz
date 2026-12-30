//! Zero-dependency declarative `macro_rules!` expander for Blitz.
//!
//! Runs as a token-tree preprocessing pass before `frontend::parse_program`.
//! Supports multi-arm `macro_rules!`, metavariable captures (`expr`, `ident`,
//! `ty`, `lit`, `stmt`, `block`, `tt`), repetition patterns & templates
//! (`$( ... ),*`, `$( ... ),+`, `$( ... );*`, `$( ... )*`), and recursive
//! macro invocations with `(...)`, `[...]`, or `{...}` delimiters.

use std::collections::HashMap;

const MAX_EXPANSION_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Lit(String),
    Punct(String),
    Group(char, Vec<Tok>), // '(', '[', or '{'
}

fn tokenize_tt(src: &str) -> Result<Vec<Tok>, String> {
    let b = src.as_bytes();
    let mut i = 0usize;
    parse_tt_until(src, b, &mut i, None)
}

fn parse_tt_until(src: &str, b: &[u8], i: &mut usize, close: Option<u8>) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    while *i < b.len() {
        // Skip whitespace and comments.
        while *i < b.len() {
            if b[*i].is_ascii_whitespace() {
                *i += 1;
            } else if b[*i..].starts_with(b"//") {
                while *i < b.len() && b[*i] != b'\n' { *i += 1; }
            } else if b[*i..].starts_with(b"/*") {
                *i += 2;
                let mut depth = 1usize;
                while *i < b.len() && depth > 0 {
                    if b[*i..].starts_with(b"/*") { depth += 1; *i += 2; }
                    else if b[*i..].starts_with(b"*/") { depth -= 1; *i += 2; }
                    else { *i += 1; }
                }
            } else {
                break;
            }
        }
        if *i >= b.len() { break; }
        if let Some(c) = close {
            if b[*i] == c {
                *i += 1;
                return Ok(out);
            }
        }
        let start = *i;
        let ch = b[*i];
        if matches!(ch, b'(' | b'[' | b'{') {
            let expected = match ch { b'(' => b')', b'[' => b']', _ => b'}' };
            *i += 1;
            let inner = parse_tt_until(src, b, i, Some(expected))?;
            out.push(Tok::Group(ch as char, inner));
        } else if (ch == b'r' || (ch == b'b' && b.get(*i + 1) == Some(&b'r'))) && { let j0 = if ch == b'b' { *i + 2 } else { *i + 1 }; b.get(j0) == Some(&b'"') || b.get(j0) == Some(&b'#') } {
            let mut j = if ch == b'b' { *i + 2 } else { *i + 1 };
            let mut hashes = 0usize;
            while b.get(j) == Some(&b'#') { hashes += 1; j += 1; }
            if b.get(j) == Some(&b'"') {
                j += 1;
                let mut found = false;
                while j < b.len() {
                    if b[j] == b'"' && b.get(j + 1..j + 1 + hashes).is_some_and(|s| s.iter().all(|&c| c == b'#')) {
                        j += 1 + hashes;
                        found = true;
                        break;
                    }
                    j += 1;
                }
                if !found { return Err("unterminated raw string literal".into()); }
                *i = j;
                out.push(Tok::Lit(src[start..*i].to_string()));
            } else {
                *i += 1;
                while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'_') { *i += 1; }
                out.push(Tok::Ident(src[start..*i].to_string()));
            }
        } else if ch == b'b' && b.get(*i + 1) == Some(&b'"') {
            *i += 2;
            while *i < b.len() {
                if b[*i] == b'\\' { *i += 2; continue; }
                if b[*i] == b'"' { *i += 1; break; }
                *i += 1;
            }
            out.push(Tok::Lit(src[start..*i].to_string()));
        } else if ch == b'"' {
            *i += 1;
            while *i < b.len() {
                if b[*i] == b'\\' { *i += 2; continue; }
                if b[*i] == b'"' { *i += 1; break; }
                *i += 1;
            }
            out.push(Tok::Lit(src[start..*i].to_string()));
        } else if ch == b'b' && b.get(*i + 1) == Some(&b'\'') {
            *i += 2;
            while *i < b.len() {
                if b[*i] == b'\\' { *i += 2; continue; }
                if b[*i] == b'\'' { *i += 1; break; }
                *i += 1;
            }
            out.push(Tok::Lit(src[start..*i].to_string()));
        } else if ch == b'\'' {
            // Distinguish char literal `'a'`, `'ä'`, `'\n'`, `'\x41'`, `'\u{1F600}'` from lifetime/label `'outer`.
            if b.get(*i + 1) == Some(&b'\\') {
                let mut j = *i + 2;
                if b.get(j) == Some(&b'u') && b.get(j + 1) == Some(&b'{') {
                    j += 2;
                    while j < b.len() && b[j] != b'}' { j += 1; }
                    if b.get(j) == Some(&b'}') { j += 1; }
                } else if b.get(j) == Some(&b'x') {
                    j += 3;
                } else {
                    j += 1;
                }
                if b.get(j) == Some(&b'\'') {
                    *i = j + 1;
                    out.push(Tok::Lit(src[start..*i].to_string()));
                } else {
                    return Err("macro_rules: unterminated char escape".into());
                }
            } else if let Some(c) = src.get(*i + 1..).and_then(|t| t.chars().next()).filter(|c| *c != '\'' && b.get(*i + 1 + c.len_utf8()) == Some(&b'\'')) {
                *i += 1 + c.len_utf8() + 1;
                out.push(Tok::Lit(src[start..*i].to_string()));
            } else {
                *i += 1;
                while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'_') { *i += 1; }
                out.push(Tok::Punct(src[start..*i].to_string()));
            }
        } else if ch.is_ascii_alphabetic() || ch == b'_' {
            *i += 1;
            while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'_') { *i += 1; }
            out.push(Tok::Ident(src[start..*i].to_string()));
        } else if ch.is_ascii_digit() {
            let radix = b[*i..].starts_with(b"0x") || b[*i..].starts_with(b"0b") || b[*i..].starts_with(b"0o");
            *i += 1;
            while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'_') { *i += 1; }
            if !radix && b.get(*i) == Some(&b'.') && b.get(*i + 1).is_some_and(u8::is_ascii_digit) {
                *i += 1;
                while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'_') { *i += 1; }
            }
            if !radix && !src[start..*i].ends_with("size") && matches!(b.get(i.wrapping_sub(1)), Some(b'e' | b'E')) && matches!(b.get(*i), Some(b'+' | b'-')) {
                *i += 1;
                while *i < b.len() && (b[*i].is_ascii_alphanumeric() || b[*i] == b'_') { *i += 1; }
            }
            out.push(Tok::Lit(src[start..*i].to_string()));
        } else {
            // Multi-char operators first.
            let mut matched_multi = false;
            for op in ["<<=", ">>=", "..=", "->", "=>", "::", "..", "&&", "||", "<<", ">>", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^="] {
                if b[*i..].starts_with(op.as_bytes()) {
                    *i += op.len();
                    out.push(Tok::Punct(op.to_string()));
                    matched_multi = true;
                    break;
                }
            }
            if !matched_multi {
                let c = src[*i..].chars().next().ok_or("macro_rules: invalid UTF-8")?;
                *i += c.len_utf8();
                out.push(Tok::Punct(c.to_string()));
            }
        }
    }
    if close.is_some() {
        return Err("macro_rules: unclosed delimiter".into());
    }
    Ok(out)
}

fn render_toks(toks: &[Tok], out: &mut String) {
    let mut prev_word = false;
    for t in toks {
        match t {
            Tok::Ident(s) => {
                if prev_word { out.push(' '); }
                out.push_str(s);
                prev_word = true;
            }
            Tok::Lit(s) => {
                if prev_word { out.push(' '); }
                out.push_str(s);
                prev_word = true;
            }
            Tok::Punct(s) => {
                // Separate labels/lifetimes or unary/binary punct cleanly when needed.
                if s.starts_with('\'') && prev_word { out.push(' '); }
                out.push_str(s);
                prev_word = s.starts_with('\'');
            }
            Tok::Group(open, inner) => {
                let close = match open { '(' => ')', '[' => ']', _ => '}' };
                out.push(*open);
                render_toks(inner, out);
                out.push(close);
                prev_word = false;
            }
        }
    }
}

#[derive(Clone, Debug)]
enum PatItem {
    Literal(Tok),
    Capture(String, String), // ($name, kind)
    Group(char, Vec<PatItem>),
    Repeat {
        items: Vec<PatItem>,
        sep: Option<Tok>,
        at_least_one: bool,
    },
}

#[derive(Clone, Debug)]
struct MacroRule {
    pattern: Vec<PatItem>,
    template: Vec<Tok>,
}

#[derive(Clone, Debug)]
enum Binding {
    Single(Vec<Tok>),
    Repeated(Vec<Vec<Tok>>),
}

fn parse_pattern(toks: &[Tok]) -> Result<Vec<PatItem>, String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < toks.len() {
        if matches!(&toks[i], Tok::Punct(p) if p == "$") {
            if let Some(Tok::Group('(', inner)) = toks.get(i + 1) {
                let rep_items = parse_pattern(inner)?;
                i += 2;
                let (sep, rep_op) = match toks.get(i) {
                    Some(Tok::Punct(p)) if p == "*" || p == "+" || p == "?" => { i += 1; (None, p.as_str()) }
                    Some(sep_tok) => {
                        let op = match toks.get(i + 1) {
                            Some(Tok::Punct(p)) if p == "*" || p == "+" || p == "?" => p.as_str(),
                            _ => return Err("macro_rules: expected `*` or `+` after repetition".into()),
                        };
                        i += 2;
                        (Some(sep_tok.clone()), op)
                    }
                    None => return Err("macro_rules: unexpected end after repetition".into()),
                };
                out.push(PatItem::Repeat {
                    items: rep_items,
                    sep,
                    at_least_one: rep_op == "+",
                });
                continue;
            }
            let Some(Tok::Ident(var)) = toks.get(i + 1) else {
                return Err("macro_rules: expected metavariable name after `$`".into());
            };
            if !matches!(toks.get(i + 2), Some(Tok::Punct(p)) if p == ":") {
                return Err(format!("macro_rules: expected `:` after `${var}`"));
            }
            let Some(Tok::Ident(kind)) = toks.get(i + 3) else {
                return Err(format!("macro_rules: expected fragment specifier after `${var}:`"));
            };
            if !matches!(kind.as_str(), "expr" | "ident" | "ty" | "lit" | "literal" | "stmt" | "block" | "tt" | "meta" | "path" | "item" | "vis" | "lifetime") {
                return Err(format!("macro_rules: unsupported fragment specifier `:{kind}`"));
            }
            out.push(PatItem::Capture(var.clone(), kind.clone()));
            i += 4;
        } else if let Tok::Group(ch, inner) = &toks[i] {
            out.push(PatItem::Group(*ch, parse_pattern(inner)?));
            i += 1;
        } else {
            out.push(PatItem::Literal(toks[i].clone()));
            i += 1;
        }
    }
    Ok(out)
}

fn tok_eq(a: &Tok, b: &Tok) -> bool {
    a == b
}

fn match_pattern(
    pat: &[PatItem],
    input: &[Tok],
    bindings: &mut HashMap<String, Binding>,
) -> bool {
    match_pat_at(pat, 0, input, 0, bindings, true) == Some(input.len())
}

fn match_pat_at(
    pat: &[PatItem],
    pi: usize,
    input: &[Tok],
    ii: usize,
    bindings: &mut HashMap<String, Binding>,
    must_reach_end: bool,
) -> Option<usize> {
    if pi == pat.len() {
        return if !must_reach_end || ii == input.len() { Some(ii) } else { None };
    }
    match &pat[pi] {
        PatItem::Literal(expected) => {
            if input.get(ii).is_some_and(|t| tok_eq(t, expected)) {
                match_pat_at(pat, pi + 1, input, ii + 1, bindings, must_reach_end)
            } else {
                None
            }
        }
        PatItem::Group(ch, inner_pat) => {
            if let Some(Tok::Group(ich, inner_in)) = input.get(ii) {
                if ich == ch && match_pattern(inner_pat, inner_in, bindings) {
                    return match_pat_at(pat, pi + 1, input, ii + 1, bindings, must_reach_end);
                }
            }
            None
        }
        PatItem::Capture(var, kind) => {
            match kind.as_str() {
                "ident" => {
                    if let Some(t @ Tok::Ident(_)) = input.get(ii) {
                        let saved = bindings.clone();
                        bindings.insert(var.clone(), Binding::Single(vec![t.clone()]));
                        if let Some(end) = match_pat_at(pat, pi + 1, input, ii + 1, bindings, must_reach_end) {
                            return Some(end);
                        }
                        *bindings = saved;
                    }
                    None
                }
                "lit" | "literal" => {
                    if let Some(t) = input.get(ii) {
                        let is_lit = matches!(t, Tok::Lit(_))
                            || matches!(t, Tok::Ident(w) if w == "true" || w == "false");
                        if is_lit {
                            let saved = bindings.clone();
                            bindings.insert(var.clone(), Binding::Single(vec![t.clone()]));
                            if let Some(end) = match_pat_at(pat, pi + 1, input, ii + 1, bindings, must_reach_end) {
                                return Some(end);
                            }
                            *bindings = saved;
                        }
                    }
                    None
                }
                "block" => {
                    if let Some(t @ Tok::Group('{', _)) = input.get(ii) {
                        let saved = bindings.clone();
                        bindings.insert(var.clone(), Binding::Single(vec![t.clone()]));
                        if let Some(end) = match_pat_at(pat, pi + 1, input, ii + 1, bindings, must_reach_end) {
                            return Some(end);
                        }
                        *bindings = saved;
                    }
                    None
                }
                "tt" => {
                    if let Some(t) = input.get(ii) {
                        let saved = bindings.clone();
                        bindings.insert(var.clone(), Binding::Single(vec![t.clone()]));
                        if let Some(end) = match_pat_at(pat, pi + 1, input, ii + 1, bindings, must_reach_end) {
                            return Some(end);
                        }
                        *bindings = saved;
                    }
                    None
                }
                // `expr`, `ty`, `stmt`: capture minimal valid non-empty slice up to the next pattern delimiter.
                _ => {
                    let stop_tok = match pat.get(pi + 1) {
                        Some(PatItem::Literal(t)) => Some(t),
                        _ => None,
                    };
                    if ii >= input.len() { return None; }
                    // Find earliest end index >= ii+1 matching the remainder of the pattern.
                    for end in (ii + 1)..=input.len() {
                        if matches!(kind.as_str(), "expr" | "ty")
                            && matches!(&input[end - 1], Tok::Punct(p) if p == "," || p == ";" || p == "=>")
                        {
                            break;
                        }
                        if let Some(st) = stop_tok {
                            if input.get(end).is_none_or(|t| !tok_eq(t, st)) {
                                continue;
                            }
                        } else if end < input.len() && pi + 1 == pat.len() && must_reach_end {
                            continue;
                        }
                        let saved = bindings.clone();
                        bindings.insert(var.clone(), Binding::Single(input[ii..end].to_vec()));
                        if let Some(final_pos) = match_pat_at(pat, pi + 1, input, end, bindings, must_reach_end) {
                            return Some(final_pos);
                        }
                        *bindings = saved;
                    }
                    None
                }
            }
        }
        PatItem::Repeat { items, sep, at_least_one } => {
            // Collect captured variable names inside this repetition.
            let mut rep_vars = Vec::new();
            collect_pat_vars(items, &mut rep_vars);
            let mut collected: HashMap<String, Vec<Vec<Tok>>> =
                rep_vars.iter().map(|v| (v.clone(), Vec::new())).collect();

            let mut cur = ii;
            let mut count = 0usize;
            loop {
                // First, try matching the rest of the pattern if count satisfies `at_least_one`.
                if !at_least_one || count >= 1 {
                    let saved = bindings.clone();
                    for (k, vs) in &collected {
                        bindings.insert(k.clone(), Binding::Repeated(vs.clone()));
                    }
                    if let Some(end) = match_pat_at(pat, pi + 1, input, cur, bindings, must_reach_end) {
                        return Some(end);
                    }
                    *bindings = saved;
                }
                // Try matching one more iteration (preceded by `sep` if count > 0).
                let iter_start = if count > 0 {
                    if let Some(s) = sep {
                        if input.get(cur).is_some_and(|t| tok_eq(t, s)) {
                            // Allow optional trailing separator before end of pattern.
                            if cur + 1 == input.len() && pi + 1 == pat.len() {
                                for (k, vs) in &collected {
                                    bindings.insert(k.clone(), Binding::Repeated(vs.clone()));
                                }
                                return Some(cur + 1);
                            }
                            cur + 1
                        } else {
                            return None;
                        }
                    } else {
                        cur
                    }
                } else {
                    cur
                };
                if iter_start >= input.len() {
                    return None;
                }
                // Slice this iteration's tokens up to the next `sep` (if any) or run recursive match.
                let iter_end = if let Some(s) = sep {
                    let mut p = iter_start;
                    while p < input.len() && !tok_eq(&input[p], s) { p += 1; }
                    p
                } else {
                    input.len()
                };
                let mut iter_bindings = HashMap::new();
                let next_pos = if sep.is_some() {
                    if match_pattern(items, &input[iter_start..iter_end], &mut iter_bindings) {
                        iter_end
                    } else {
                        return None;
                    }
                } else if let Some(np) = match_pat_at(items, 0, input, iter_start, &mut iter_bindings, false) {
                    if np <= iter_start { return None; }
                    np
                } else {
                    return None;
                };
                for v in &rep_vars {
                    if let Some(Binding::Single(toks)) = iter_bindings.get(v) {
                        collected.get_mut(v).unwrap().push(toks.clone());
                    }
                }
                cur = next_pos;
                count += 1;
            }
        }
    }
}

fn collect_pat_vars(items: &[PatItem], out: &mut Vec<String>) {
    for it in items {
        match it {
            PatItem::Capture(v, _) => if !out.contains(v) { out.push(v.clone()); },
            PatItem::Group(_, inner) | PatItem::Repeat { items: inner, .. } => collect_pat_vars(inner, out),
            PatItem::Literal(_) => {}
        }
    }
}

fn substitute_template(
    tpl: &[Tok],
    bindings: &HashMap<String, Binding>,
    rep_index: Option<usize>,
) -> Result<Vec<Tok>, String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < tpl.len() {
        if matches!(&tpl[i], Tok::Punct(p) if p == "$") {
            if let Some(Tok::Group('(', inner)) = tpl.get(i + 1) {
                i += 2;
                let (sep, _op) = match tpl.get(i) {
                    Some(Tok::Punct(p)) if p == "*" || p == "+" || p == "?" => { i += 1; (None, p.as_str()) }
                    Some(sep_tok) => {
                        let op = match tpl.get(i + 1) {
                            Some(Tok::Punct(p)) if p == "*" || p == "+" || p == "?" => p.as_str(),
                            _ => return Err("macro_rules: expected `*` or `+` in template repetition".into()),
                        };
                        i += 2;
                        (Some(sep_tok.clone()), op)
                    }
                    None => return Err("macro_rules: unexpected end in template repetition".into()),
                };
                let count = find_rep_len(inner, bindings)
                    .ok_or("macro_rules: template repetition references no repeated metavariable")?;
                for idx in 0..count {
                    if idx > 0 {
                        if let Some(ref s) = sep { out.push(s.clone()); }
                    }
                    out.extend(substitute_template(inner, bindings, Some(idx))?);
                }
                continue;
            }
            if let Some(Tok::Ident(var)) = tpl.get(i + 1) {
                if var == "crate" {
                    i += 2;
                    if matches!(tpl.get(i), Some(Tok::Punct(p)) if p == "::") {
                        i += 1;
                    }
                    continue;
                }
                if let Some(b) = bindings.get(var) {
                    match b {
                        Binding::Single(ts) => out.extend(ts.clone()),
                        Binding::Repeated(list) => {
                            let idx = rep_index.ok_or_else(|| format!("macro_rules: `${var}` used outside repetition"))?;
                            if let Some(ts) = list.get(idx) {
                                out.extend(ts.clone());
                            }
                        }
                    }
                    i += 2;
                    continue;
                }
            }
        }
        if let Tok::Group(ch, inner) = &tpl[i] {
            out.push(Tok::Group(*ch, substitute_template(inner, bindings, rep_index)?));
        } else {
            out.push(tpl[i].clone());
        }
        i += 1;
    }
    Ok(out)
}

fn find_rep_len(tpl: &[Tok], bindings: &HashMap<String, Binding>) -> Option<usize> {
    let mut i = 0usize;
    while i < tpl.len() {
        if matches!(&tpl[i], Tok::Punct(p) if p == "$") {
            if let Some(Tok::Ident(var)) = tpl.get(i + 1) {
                if let Some(Binding::Repeated(list)) = bindings.get(var) {
                    return Some(list.len());
                }
            }
        } else if let Tok::Group(_, inner) = &tpl[i] {
            if let Some(n) = find_rep_len(inner, bindings) { return Some(n); }
        }
        i += 1;
    }
    None
}

fn parse_macro_rules_def(body: &[Tok]) -> Result<Vec<MacroRule>, String> {
    let mut rules = Vec::new();
    let mut i = 0usize;
    while i < body.len() {
        let Some(Tok::Group(_, pat_toks)) = body.get(i) else {
            return Err("macro_rules: expected pattern group `( ... )`".into());
        };
        i += 1;
        if !matches!(body.get(i), Some(Tok::Punct(p)) if p == "=>") {
            return Err("macro_rules: expected `=>` after pattern".into());
        }
        i += 1;
        let Some(Tok::Group(_, tpl_toks)) = body.get(i) else {
            return Err("macro_rules: expected expansion template `{ ... }`".into());
        };
        i += 1;
        if matches!(body.get(i), Some(Tok::Punct(p)) if p == ";") {
            i += 1;
        }
        rules.push(MacroRule {
            pattern: parse_pattern(pat_toks)?,
            template: tpl_toks.clone(),
        });
    }
    if rules.is_empty() {
        return Err("macro_rules: requires at least one rule arm".into());
    }
    Ok(rules)
}

fn render_quote_toks(toks: &[Tok], fmt: &mut String, args: &mut Vec<String>) {
    let mut i = 0usize;
    while i < toks.len() {
        if i > 0 { fmt.push(' '); }
        if matches!(&toks[i], Tok::Punct(p) if p == "#") {
            if let Some(Tok::Ident(var)) = toks.get(i + 1) {
                fmt.push_str("{}");
                args.push(var.clone());
                i += 2;
                continue;
            }
        }
        match &toks[i] {
            Tok::Ident(s) => fmt.push_str(s),
            Tok::Lit(s) => fmt.push_str(&s.replace('\\', "\\\\").replace('"', "\\\"")),
            Tok::Punct(s) => fmt.push_str(s),
            Tok::Group(ch, inner) => {
                let (open, close) = match ch {
                    '(' => ("(", ")"),
                    '[' => ("[", "]"),
                    _ => ("{{", "}}"),
                };
                fmt.push_str(open);
                render_quote_toks(inner, fmt, args);
                fmt.push_str(close);
            }
        }
        i += 1;
    }
}

fn expand_toks(
    toks: &[Tok],
    macros: &HashMap<String, Vec<MacroRule>>,
    depth: usize,
) -> Result<Vec<Tok>, String> {
    if depth > MAX_EXPANSION_DEPTH {
        return Err("macro_rules: recursion limit exceeded".into());
    }
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0usize;
    while i < toks.len() {
        if let Tok::Ident(name) = &toks[i] {
            if matches!(toks.get(i + 1), Some(Tok::Punct(p)) if p == "!") {
                if let Some(Tok::Group(_, args)) = toks.get(i + 2) {
                    if name == "quote" && !macros.contains_key("quote") {
                        let mut fmt = String::new();
                        let mut qargs = Vec::new();
                        render_quote_toks(args, &mut fmt, &mut qargs);
                        let args_str = if qargs.is_empty() {
                            String::new()
                        } else {
                            format!(", {}", qargs.join(", "))
                        };
                        let code = format!("TokenStream::from_str(format!(\"{fmt}\"{args_str}).as_str()).unwrap()");
                        out.extend(tokenize_tt(&code)?);
                        i += 3;
                        continue;
                    }
                    if name == "thread_local" {
                        let mut k = 0usize;
                        let mut tls_code = String::new();
                        while k < args.len() {
                            if matches!(args.get(k), Some(Tok::Ident(w)) if w == "pub") { k += 1; }
                            if !matches!(args.get(k), Some(Tok::Ident(w)) if w == "static") { break; }
                            k += 1;
                            let Some(Tok::Ident(vname)) = args.get(k) else { break; };
                            k += 1;
                            if !matches!(args.get(k), Some(Tok::Punct(p)) if p == ":") { break; }
                            k += 1;
                            let ty_start = k;
                            while k < args.len() && !matches!(args.get(k), Some(Tok::Punct(p)) if p == "=") { k += 1; }
                            let mut ty_str = String::new();
                            render_toks(&args[ty_start..k], &mut ty_str);
                            if !matches!(args.get(k), Some(Tok::Punct(p)) if p == "=") { break; }
                            k += 1;
                            let init_start = k;
                            while k < args.len() && !matches!(args.get(k), Some(Tok::Punct(p)) if p == ";") { k += 1; }
                            let mut init_str = String::new();
                            render_toks(&args[init_start..k], &mut init_str);
                            if matches!(args.get(k), Some(Tok::Punct(p)) if p == ";") { k += 1; }
                            let struct_name = format!("__BlitzTls_{vname}");
                            tls_code.push_str(&format!(
                                "struct {struct_name} {{ _u: i32 }} \
                                 impl {struct_name} {{ fn with<R, F: FnOnce(&{ty_str}) -> R>(&self, f: F) -> R {{ let __v: {ty_str} = {init_str}; f(&__v) }} }} \
                                 const {vname}: {struct_name} = {struct_name} {{ _u: 0i32 }}; "
                            ));
                        }
                        if !tls_code.is_empty() {
                            out.extend(tokenize_tt(&tls_code)?);
                            i += 3;
                            continue;
                        }
                    }
fn collect_let_locals(toks: &[Tok], out: &mut std::collections::HashSet<String>) {
    let mut i = 0usize;
    while i < toks.len() {
        if matches!(&toks[i], Tok::Ident(w) if w == "let") {
            let mut j = i + 1;
            if matches!(toks.get(j), Some(Tok::Ident(w)) if w == "mut") { j += 1; }
            if let Some(Tok::Ident(name)) = toks.get(j) {
                if !matches!(toks.get(j.saturating_sub(1)), Some(Tok::Punct(p)) if p == "$") {
                    out.insert(name.clone());
                }
            }
        } else if let Tok::Group(_, inner) = &toks[i] {
            collect_let_locals(inner, out);
        }
        i += 1;
    }
}

fn hygienize_toks(toks: &[Tok], locals: &std::collections::HashSet<String>, hid: usize) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0usize;
    while i < toks.len() {
        let prev_is_dollar_or_dot = i > 0 && matches!(&toks[i - 1], Tok::Punct(p) if p == "$" || p == "." || p == "::");
        match &toks[i] {
            Tok::Ident(w) if !prev_is_dollar_or_dot && locals.contains(w) => {
                out.push(Tok::Ident(format!("__mac_{hid}_{w}")));
            }
            Tok::Group(ch, inner) => {
                out.push(Tok::Group(*ch, hygienize_toks(inner, locals, hid)));
            }
            other => out.push(other.clone()),
        }
        i += 1;
    }
    out
}

                    if let Some(rules) = macros.get(name) {
                        let mut expanded = None;
                        for rule in rules {
                            let mut bindings = HashMap::new();
                            if match_pattern(&rule.pattern, args, &mut bindings) {
                                static HYGIENE_SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
                                let mut locals = std::collections::HashSet::new();
                                collect_let_locals(&rule.template, &mut locals);
                                let tpl = if locals.is_empty() {
                                    rule.template.clone()
                                } else {
                                    let hid = HYGIENE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                    hygienize_toks(&rule.template, &locals, hid)
                                };
                                let sub = substitute_template(&tpl, &bindings, None)?;
                                expanded = Some(expand_toks(&sub, macros, depth + 1)?);
                                break;
                            }
                        }
                        let Some(res) = expanded else {
                            return Err(format!("macro_rules: no arm matched invocation `{name}!`"));
                        };
                        let is_braced_item = matches!(
                            res.first(),
                            Some(Tok::Ident(w)) if matches!(w.as_str(), "fn" | "struct" | "enum" | "impl" | "trait" | "mod" | "pub" | "extern")
                        ) && matches!(res.last(), Some(Tok::Group('{', _)));
                        out.extend(res);
                        i += 3;
                        if is_braced_item && matches!(toks.get(i), Some(Tok::Punct(p)) if p == ";") {
                            i += 1;
                        }
                        continue;
                    }
                }
            }
        }
        if let Tok::Group(ch, inner) = &toks[i] {
            out.push(Tok::Group(*ch, expand_toks(inner, macros, depth)?));
        } else {
            out.push(toks[i].clone());
        }
        i += 1;
    }
    Ok(out)
}

fn is_macro_export_or_allow(toks: &[Tok], idx: usize) -> bool {
    matches!(toks.get(idx), Some(Tok::Punct(p)) if p == "#")
        && matches!(toks.get(idx + 1), Some(Tok::Group('[', inner)) if matches!(inner.first(), Some(Tok::Ident(w)) if w == "macro_export" || w == "allow"))
}

fn extract_macros_toks(
    toks: &[Tok],
    macros: &mut HashMap<String, Vec<MacroRule>>,
) -> Result<Vec<Tok>, String> {
    let mut remaining = Vec::with_capacity(toks.len());
    let mut i = 0usize;
    while i < toks.len() {
        let mut attr_end = i;
        while is_macro_export_or_allow(toks, attr_end) {
            attr_end += 2;
        }
        if matches!(toks.get(attr_end), Some(Tok::Ident(w)) if w == "macro_rules")
            && matches!(toks.get(attr_end + 1), Some(Tok::Punct(p)) if p == "!")
        {
            let Some(Tok::Ident(name)) = toks.get(attr_end + 2) else {
                return Err("macro_rules: expected macro name".into());
            };
            let Some(Tok::Group(delim, body)) = toks.get(attr_end + 3) else {
                return Err("macro_rules: expected `{ ... }`, `( ... )`, or `[ ... ]` body".into());
            };
            let rules = parse_macro_rules_def(body)?;
            macros.insert(name.clone(), rules);
            i = attr_end + 4;
            if (*delim == '(' || *delim == '[') && matches!(toks.get(i), Some(Tok::Punct(p)) if p == ";") {
                i += 1;
            }
            continue;
        }
        if let Tok::Group(ch, inner) = &toks[i] {
            remaining.push(Tok::Group(*ch, extract_macros_toks(inner, macros)?));
        } else {
            remaining.push(toks[i].clone());
        }
        i += 1;
    }
    Ok(remaining)
}

/// Expand all `macro_rules!` definitions and invocations in `source`.
/// Fast-paths immediately with zero allocation when `macro_rules` is absent.
pub fn expand_source(source: &str) -> Result<String, String> {
    if !source.contains("macro_rules") && !source.contains("quote") && !source.contains("thread_local") {
        return Ok(source.to_string());
    }
    let toks = tokenize_tt(source)?;
    let mut macros = HashMap::<String, Vec<MacroRule>>::new();
    let remaining = extract_macros_toks(&toks, &mut macros)?;
    if macros.is_empty() && !source.contains("quote") && !source.contains("thread_local") {
        return Ok(source.to_string());
    }
    let expanded = expand_toks(&remaining, &macros, 0)?;
    let mut out = String::new();
    render_toks(&expanded, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_multi_arm_and_repeated_macro_rules() {
        let src = r#"
            macro_rules! sum_all {
                ($x:expr) => { $x };
                ($first:expr, $($rest:expr),+) => { ($first) + sum_all!($($rest),+) };
            }
            macro_rules! make_fn {
                ($name:ident, $val:expr) => {
                    fn $name() -> i32 { $val }
                };
            }
            make_fn!(ten, 10);
            fn main() -> i32 {
                sum_all!(ten(), 20, 12)
            }
        "#;
        let expanded = expand_source(src).unwrap();
        let m = crate::ir::compile_source(&expanded).unwrap();
        let elf = crate::arm_codegen::executable(&m).unwrap();
        assert_eq!(crate::arm64::Cpu::default().run_elf(&elf, 100_000), Ok(42));
    }
}
