//! High-level Rust desugaring pass executed before type inference and IR lowering.
//!
//! Resolves and lowers:
//! - Unit enums (`i32` discriminants with nominal type safety)
//! - Tagged data enums (`enum E { A, B(T), C { x: T, y: U } }` lowered to typed
//!   `$enum_E` records with `__tag` + per-variant payload fields)
//! - `match` expressions & statements, `if let`, and `while let` (with
//!   destructuring, exhaustiveness checks, and OR-patterns)
//! - `impl` method calls (`x.method(...)` with auto-ref `&self`/`&mut self` and `Box<T>` auto-deref)
//! - Qualified paths (`Enum::Variant`, `module::CONST`) and temporary borrows (`&expr`)

use crate::frontend::{EnumDef, EnumVariant, Expr, Function, MatchPat, Program, Record, RecordRepr, Stmt};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SelfMode {
    Value,
    Ref,
    MutRef,
}

#[derive(Clone)]
struct EnumInfo {
    variants: Vec<EnumVariant>,
    has_data: bool,
    record_name: String,
    /// `(variant_index, field_name) -> record_field_name`
    field_map: HashMap<(usize, String), String>,
    /// All fields of the synthesized `$enum_E` record (excluding `__tag`).
    payload_fields: Vec<(String, String)>,
}

struct DesugarCtx {
    enums: HashMap<String, EnumInfo>,
    /// Declared records (original + synthesized data-enum records), with rewritten field types.
    record_fields: HashMap<String, Vec<(String, String)>>,
    /// Map `(target_type, method_name) -> (full_fn_name, self_mode, return_type)`
    methods: HashMap<(String, String), (String, SelfMode, Option<String>)>,
    /// Map `fn_name -> return_type`
    fn_returns: HashMap<String, Option<String>>,
    /// Map `const_or_static_name -> declared_type`
    const_types: HashMap<String, String>,
    /// Concrete owned types that have a `T::drop(&mut self)` method.
    droppable: HashSet<String>,
    /// Current function's declared return type (for `?` operator).
    current_return_type: Option<String>,
    /// Lexical drop scopes: each frame holds `(var_name, type_name)` in declaration order.
    drop_scopes: Vec<Vec<(String, String)>>,
    /// Scope depth at entry to each enclosing loop (for `break`/`continue` drops).
    loop_scope_depths: Vec<usize>,
    /// Active enclosing labeled loops: `(label, brk_flag_var, cont_flag_var, loop_stack_index)`.
    labeled_loops: Vec<(String, String, String, usize)>,
    /// Variables whose ownership was moved (returned or passed by value) and must not be dropped.
    moved_vars: HashSet<String>,
    counter: usize,
    uses_str: Cell<bool>,
}

impl DesugarCtx {
    fn fresh(&mut self, prefix: &str) -> String {
        self.counter += 1;
        format!("${prefix}_{}", self.counter)
    }

    fn emit_drops_from(&self, min_depth: usize) -> Vec<Stmt> {
        let mut drops = Vec::new();
        for scope in self.drop_scopes[min_depth..].iter().rev() {
            for (var, ty) in scope.iter().rev() {
                if !self.moved_vars.contains(var) {
                    drops.push(Stmt::Expr(Expr::Call(
                        format!("{ty}::drop"),
                        vec![Expr::Borrow(var.clone(), true)],
                    )));
                }
            }
        }
        drops
    }

    fn mark_moved_by_value(&mut self, e: &Expr) {
        match e {
            Expr::Name(n) => {
                if self.drop_scopes.iter().any(|sc| sc.iter().any(|(v, _)| v == n)) {
                    self.moved_vars.insert(n.clone());
                }
            }
            Expr::Call(_, args) => {
                for a in args { self.mark_moved_by_value(a); }
            }
            Expr::Record(_, fields) => {
                for (_, v) in fields { self.mark_moved_by_value(v); }
            }
            Expr::If(_, a, b) => {
                self.mark_moved_by_value(a);
                self.mark_moved_by_value(b);
            }
            _ => {}
        }
    }

    fn is_enum(&self, ty: &str) -> bool {
        self.enums.contains_key(ty)
    }

    fn is_data_enum(&self, ty: &str) -> bool {
        self.enums.get(ty).is_some_and(|e| e.has_data)
    }

    fn enum_variant(&self, name: &str, variant: &str) -> Result<(usize, &EnumVariant), String> {
        let info = self.enums.get(name)
            .ok_or_else(|| format!("unknown enum '{name}'"))?;
        info.variants.iter().enumerate()
            .find(|(_, v)| v.name == variant)
            .ok_or_else(|| format!("unknown variant '{name}::{variant}'"))
    }

    fn rewrite_type(&self, ty: &str) -> String {
        if ty == "&str" || ty == "&'static str" {
            self.uses_str.set(true);
            return "$str".into();
        }
        if let Some(info) = self.enums.get(ty) {
            if info.has_data { info.record_name.clone() } else { "i32".into() }
        } else if let Some(rest) = ty.strip_prefix("&'static ") {
            format!("&'static {}", self.rewrite_type(rest))
        } else if let Some(rest) = ty.strip_prefix("&mut ") {
            format!("&mut {}", self.rewrite_type(rest))
        } else if let Some(rest) = ty.strip_prefix('&') {
            format!("&{}", self.rewrite_type(rest))
        } else if let Some(rest) = ty.strip_prefix("*mut ") {
            format!("*mut {}", self.rewrite_type(rest))
        } else if let Some(rest) = ty.strip_prefix("*const ") {
            format!("*const {}", self.rewrite_type(rest))
        } else if let Some(inner) = ty.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) {
            format!("Box<{}>", self.rewrite_type(inner))
        } else if let Some(inner) = ty.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if let Some((elem, len)) = inner.rsplit_once(';') {
                format!("[{};{len}]", self.rewrite_type(elem))
            } else {
                ty.into()
            }
        } else {
            ty.into()
        }
    }

    fn zero_default(&self, raw_ty: &str, depth: usize) -> Result<Expr, String> {
        if depth > 32 { return Err("recursive enum/struct payload depth limit".into()); }
        let ty = self.rewrite_type(raw_ty);
        match ty.as_str() {
            "bool" => Ok(Expr::Bool(false)),
            "f32" => Ok(Expr::Integer("0.0f32".into())),
            "f64" => Ok(Expr::Integer("0.0f64".into())),
            "i8" | "u8" | "i16" | "u16" | "i32" | "u32" | "i64" | "u64" | "isize" | "usize" | "i128" | "u128" => {
                Ok(Expr::Integer(format!("0{ty}")))
            }
            _ if ty.starts_with('&') || ty.starts_with("*mut ") || ty.starts_with("*const ") => {
                Ok(Expr::Integer("0usize".into()))
            }
            _ => {
                let fields = self.record_fields.get(&ty)
                    .ok_or_else(|| format!("unsupported payload type '{raw_ty}' in data enum"))?;
                let mut init = Vec::with_capacity(fields.len());
                for (fname, fty) in fields {
                    init.push((fname.clone(), self.zero_default(fty, depth + 1)?));
                }
                Ok(Expr::Record(ty, init))
            }
        }
    }

    fn build_data_variant(
        &self,
        ename: &str,
        v_idx: usize,
        provided: Vec<(String, Expr)>,
    ) -> Result<Expr, String> {
        let info = &self.enums[ename];
        let disc = info.variants[v_idx].discriminant;
        let disc_expr = if disc < 0 {
            Expr::Neg(Box::new(Expr::Integer(format!("{}i32", disc.unsigned_abs()))))
        } else {
            Expr::Integer(format!("{disc}i32"))
        };
        let mut active: HashMap<String, Expr> = HashMap::new();
        for (fname, val) in provided {
            let rec_field = info.field_map.get(&(v_idx, fname.clone()))
                .ok_or_else(|| format!("unknown field '{fname}' in variant '{ename}::{}'", info.variants[v_idx].name))?;
            if active.insert(rec_field.clone(), val).is_some() {
                return Err(format!("duplicate field '{fname}' in enum variant"));
            }
        }
        let mut fields = Vec::with_capacity(1 + info.payload_fields.len());
        fields.push(("__tag".into(), disc_expr));
        for (rec_field, raw_ty) in &info.payload_fields {
            let val = if let Some(v) = active.remove(rec_field) {
                v
            } else {
                self.zero_default(raw_ty, 0)?
            };
            fields.push((rec_field.clone(), val));
        }
        Ok(Expr::Record(info.record_name.clone(), fields))
    }

    #[inline(never)]
    fn expr_type_block(&self, stmts: &[Stmt], tail: Option<&Expr>, env: &HashMap<String, String>) -> Option<String> {
        let t = tail?;
        let mut inner = env.clone();
        for s in stmts {
            if let Stmt::Let(n, ty, e) | Stmt::LetMut(n, ty, e) = s {
                if let Some(et) = ty.clone().or_else(|| self.expr_type(e, &inner)) {
                    inner.insert(n.clone(), et);
                }
            }
        }
        self.expr_type(t, &inner)
    }

    fn strip_ref_box<'a>(ty: &'a str) -> &'a str {
        if ty == "&str" || ty == "&'static str" { return "$str"; }
        if let Some(r) = ty.strip_prefix("&'static ") { return Self::strip_ref_box(r); }
        if let Some(r) = ty.strip_prefix("&mut ") { return Self::strip_ref_box(r); }
        if let Some(r) = ty.strip_prefix('&') { return Self::strip_ref_box(r); }
        if let Some(r) = ty.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')) { return Self::strip_ref_box(r); }
        ty
    }

    fn expr_type(&self, e: &Expr, env: &HashMap<String, String>) -> Option<String> {
        match e {
            Expr::Name(n) => env.get(n).or_else(|| self.const_types.get(n)).cloned(),
            Expr::Path(head, member) => {
                if self.is_enum(head) {
                    Some(head.clone())
                } else {
                    self.const_types.get(&format!("{head}::{member}")).cloned()
                }
            }
            Expr::Record(name, _) => {
                if let Some((ename, _)) = name.rsplit_once("::") {
                    if self.is_enum(ename) { return Some(ename.to_string()); }
                }
                Some(name.clone())
            }
            Expr::Bool(_) | Expr::Compare(..) | Expr::Logical(..) => Some("bool".into()),
            Expr::StringLit(_) => Some("$str".into()),
            Expr::Format(..) => Some("String".into()),
            Expr::Try(inner) => {
                let ity = self.expr_type(inner, env)?;
                let base = Self::strip_ref_box(&ity);
                self.enums.get(base)
                    .and_then(|info| info.variants.first())
                    .and_then(|v| v.fields.first())
                    .map(|(_, t)| t.clone())
            }
            Expr::Index(name, _) => {
                let ty = env.get(name)?;
                let base = Self::strip_ref_box(ty);
                if base.starts_with("Vec__") || base.starts_with("Slice__") {
                    return self.methods.get(&(base.to_string(), "at".into())).and_then(|m| m.2.clone());
                }
                if let Some(inner) = base.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                    if let Some((el, _)) = inner.rsplit_once(';') {
                        return Some(el.to_string());
                    }
                }
                None
            }
            Expr::Integer(s) => {
                for t in ["f32", "f64", "i128", "u128", "usize", "isize", "i64", "u64", "u32", "i32", "i16", "u16", "i8", "u8"] {
                    if s.ends_with(t) { return Some(t.to_string()); }
                }
                let is_float = !s.starts_with("0x") && !s.starts_with("0X") && !s.starts_with("0b") && !s.starts_with("0B") && !s.starts_with("0o") && !s.starts_with("0O") && !s.ends_with("usize") && !s.ends_with("isize") && (s.contains('.') || s.contains('e') || s.contains('E'));
                if is_float { Some("f64".into()) } else { Some("i32".into()) }
            }
            Expr::Field(name, path) => {
                let mut cur = env.get(name)?.as_str();
                for seg in path.split('.') {
                    let base = Self::strip_ref_box(cur);
                    let fty = self.record_fields.get(base)?.iter().find(|(k, _)| k == seg)?.1.as_str();
                    cur = fty;
                }
                Some(cur.to_string())
            }
            Expr::Cast(_, target) => Some(target.clone()),
            Expr::Call(name, args) => {
                if name == "$box_new" && args.len() == 1 {
                    self.expr_type(&args[0], env).map(|t| format!("Box<{t}>"))
                } else if let Some(vt) = name.strip_prefix("$vec_lit::").or_else(|| name.strip_prefix("$vec_rep::")) {
                    Some(vt.to_string())
                } else if let Some((ename, vname)) = name.rsplit_once("::") {
                    if self.enums.get(ename).is_some_and(|e| e.variants.iter().any(|v| v.name == vname)) {
                        return Some(ename.to_string());
                    }
                    self.fn_returns.get(name).cloned().flatten()
                } else {
                    self.fn_returns.get(name).cloned().flatten()
                }
            }
            Expr::MethodCall(recv, method, _) => {
                let rty = self.expr_type(recv, env)?;
                let base = Self::strip_ref_box(&rty);
                let base = base.strip_prefix("$enum_").unwrap_or(base);
                if let Some(fld) = method.strip_prefix("$field$") {
                    return self.record_fields.get(base)
                        .and_then(|fs| fs.iter().find(|(k, _)| k == fld).map(|(_, t)| t.clone()));
                }
                self.methods.get(&(base.to_string(), method.clone())).and_then(|m| m.2.clone())
            }
            Expr::Neg(a) => {
                let ta = self.expr_type(a, env)?;
                let base = Self::strip_ref_box(&ta);
                if let Some((_, _, ret)) = self.methods.get(&(base.to_string(), "neg".into())) {
                    return ret.clone();
                }
                Some(ta)
            }
            Expr::Binary(op, lhs, _) => {
                let lty = self.expr_type(lhs, env)?;
                let base = Self::strip_ref_box(&lty);
                let mname = match op {
                    '+' => Some("add"),
                    '-' => Some("sub"),
                    '*' => Some("mul"),
                    '/' => Some("div"),
                    '%' => Some("rem"),
                    '&' => Some("bitand"),
                    '|' => Some("bitor"),
                    '^' => Some("bitxor"),
                    '<' => Some("shl"),
                    '>' => Some("shr"),
                    _ => None,
                };
                if let Some(mn) = mname {
                    if let Some((_, _, ret)) = self.methods.get(&(base.to_string(), mn.into())) {
                        return ret.clone();
                    }
                }
                Some(lty)
            }
            Expr::If(_, a, b) => self.expr_type(a, env).or_else(|| self.expr_type(b, env)),
            Expr::Match(_, arms) => arms.iter().find_map(|(_, b)| self.expr_type(b, env)),
            Expr::Block(stmts, tail) => self.expr_type_block(stmts, tail.as_deref(), env),
            Expr::Borrow(target, m) => {
                let base = target.strip_prefix("$box_deref$").unwrap_or(target);
                env.get(base).map(|t| {
                    let inner = t.strip_prefix("Box<").and_then(|s| s.strip_suffix('>')).unwrap_or(t);
                    format!("&{}{inner}", if *m { "mut " } else { "" })
                })
            }
            Expr::BorrowTemp(inner, m) => {
                self.expr_type(inner, env).map(|t| format!("&{}{t}", if *m { "mut " } else { "" }))
            }
            Expr::Deref(name) => {
                env.get(name).and_then(|t| {
                    t.strip_prefix("Box<").and_then(|s| s.strip_suffix('>'))
                        .or_else(|| t.strip_prefix("&'static "))
                        .or_else(|| t.strip_prefix("&mut "))
                        .or_else(|| t.strip_prefix('&'))
                }).map(str::to_owned)
            }
            _ => None,
        }
    }

    fn pat_condition(
        &self,
        scrut_var: &str,
        pat: &MatchPat,
        scrut_enum: Option<&str>,
        scrut_ty: Option<&str>,
    ) -> Result<(Option<Expr>, Vec<(String, String, String)>, Option<Expr>), String> {
        match pat {
            MatchPat::Wildcard => Ok((None, vec![], None)),
            MatchPat::Bind(name) => {
                let fty = scrut_ty.unwrap_or("").to_string();
                Ok((None, vec![(name.clone(), String::new(), fty)], None))
            }
            MatchPat::Guard(inner, guard) => {
                let (inner_cond, bindings, inner_guard) = self.pat_condition(scrut_var, inner, scrut_enum, scrut_ty)?;
                let mut sub_map = HashMap::new();
                for (bname, rec_field, _) in &bindings {
                    sub_map.insert(bname.clone(), rec_field.clone());
                }
                let sub_guard = if sub_map.is_empty() {
                    (**guard).clone()
                } else {
                    substitute_match_bindings((**guard).clone(), scrut_var, &sub_map)
                };
                let combined_guard = match inner_guard {
                    None => Some(sub_guard),
                    Some(prev) => Some(Expr::Logical("&&".into(), Box::new(prev), Box::new(sub_guard))),
                };
                Ok((inner_cond, bindings, combined_guard))
            }
            MatchPat::Bool(b) => {
                if scrut_enum.is_some() { return Err("boolean pattern cannot match enum".into()); }
                Ok((Some(Expr::Compare("==".into(), Box::new(Expr::Name(scrut_var.into())), Box::new(Expr::Bool(*b)))), vec![], None))
            }
            MatchPat::Int(digits, neg) => {
                if scrut_enum.is_some() { return Err("integer pattern cannot match enum without cast".into()); }
                let rhs = if *neg { Expr::Neg(Box::new(Expr::Integer(digits.clone()))) } else { Expr::Integer(digits.clone()) };
                Ok((Some(Expr::Compare("==".into(), Box::new(Expr::Name(scrut_var.into())), Box::new(rhs))), vec![], None))
            }
            MatchPat::Range(s, sneg, e, eneg, inclusive) => {
                if scrut_enum.is_some() { return Err("range pattern cannot match enum without cast".into()); }
                let lo = if *sneg { Expr::Neg(Box::new(Expr::Integer(s.clone()))) } else { Expr::Integer(s.clone()) };
                let hi = if *eneg { Expr::Neg(Box::new(Expr::Integer(e.clone()))) } else { Expr::Integer(e.clone()) };
                let c1 = Expr::Compare(">=".into(), Box::new(Expr::Name(scrut_var.into())), Box::new(lo));
                let c2 = Expr::Compare((if *inclusive { "<=" } else { "<" }).into(), Box::new(Expr::Name(scrut_var.into())), Box::new(hi));
                Ok((Some(Expr::Logical("&&".into(), Box::new(c1), Box::new(c2))), vec![], None))
            }
            MatchPat::Struct(sname, pat_bindings, checks) => {
                let rfields = self.record_fields.get(sname)
                    .ok_or_else(|| format!("unknown struct '{sname}' in match pattern"))?;
                let mut extracted = Vec::new();
                for (fname, bind) in pat_bindings {
                    let (_, fty) = rfields.iter().find(|(n, _)| n == fname)
                        .ok_or_else(|| format!("unknown field '{fname}' in struct pattern '{sname}'"))?;
                    if let Some(var) = bind {
                        extracted.push((var.clone(), fname.clone(), fty.clone()));
                    }
                }
                let mut cond: Option<Expr> = None;
                for (fname, lit) in checks {
                    if !rfields.iter().any(|(n, _)| n == fname) {
                        return Err(format!("unknown field '{fname}' in struct pattern '{sname}'"));
                    }
                    let eq = Expr::Compare("==".into(), Box::new(Expr::Field(scrut_var.into(), fname.clone())), Box::new(lit.clone()));
                    cond = Some(match cond {
                        None => eq,
                        Some(prev) => Expr::Logical("&&".into(), Box::new(prev), Box::new(eq)),
                    });
                }
                Ok((cond, extracted, None))
            }
            MatchPat::Str(lit) => {
                if scrut_enum.is_some() { return Err("string pattern cannot match enum".into()); }
                Ok((Some(Expr::Compare("==".into(), Box::new(Expr::Name(scrut_var.into())), Box::new(Expr::StringLit(lit.clone())))), vec![], None))
            }
            MatchPat::Enum(ename, variant, pat_bindings) => {
                if let Some(expected) = scrut_enum {
                    if expected != ename {
                        return Err(format!("match pattern enum '{ename}' does not match '{expected}'"));
                    }
                }
                let (v_idx, vdef) = self.enum_variant(ename, variant)?;
                let info = &self.enums[ename];
                let disc = vdef.discriminant;
                let rhs = if disc < 0 {
                    Expr::Neg(Box::new(Expr::Integer(format!("{}i32", disc.unsigned_abs()))))
                } else {
                    Expr::Integer(format!("{disc}i32"))
                };
                if !info.has_data {
                    if !pat_bindings.is_empty() {
                        return Err(format!("unit enum variant '{ename}::{variant}' has no fields"));
                    }
                    return Ok((
                        Some(Expr::Compare("==".into(), Box::new(Expr::Name(scrut_var.into())), Box::new(rhs))),
                        vec![],
                        None,
                    ));
                }
                if pat_bindings.len() > vdef.fields.len() {
                    return Err(format!(
                        "pattern for '{ename}::{variant}' expects {} field(s), got {}",
                        vdef.fields.len(),
                        pat_bindings.len()
                    ));
                }
                let mut extracted = Vec::new();
                for (fname, bind) in pat_bindings {
                    let (_, fty) = vdef.fields.iter().find(|(n, _)| n == fname)
                        .ok_or_else(|| format!("unknown field '{fname}' in pattern '{ename}::{variant}'"))?;
                    if let Some(var) = bind {
                        let rec_field = info.field_map[&(v_idx, fname.clone())].clone();
                        extracted.push((var.clone(), rec_field, fty.clone()));
                    }
                }
                let cond = Expr::Compare(
                    "==".into(),
                    Box::new(Expr::Field(scrut_var.into(), "__tag".into())),
                    Box::new(rhs),
                );
                Ok((Some(cond), extracted, None))
            }
        }
    }

    fn check_exhaustiveness(&self, arms: &[&[MatchPat]], scrut_ty: Option<&str>) -> Result<Option<String>, String> {
        let mut has_wildcard = false;
        let mut covered_bools = [false, false];
        let mut covered_variants: HashSet<String> = HashSet::new();
        let base_scrut = scrut_ty.map(Self::strip_ref_box);
        let mut inferred_enum: Option<String> = base_scrut.filter(|t| self.is_enum(t)).map(str::to_owned);

        if arms.len() == 1 && arms[0].len() == 1 {
            if let MatchPat::Guard(inner, g) = &arms[0][0] {
                if matches!(**g, Expr::Bool(true)) {
                    if let MatchPat::Enum(ename, _, _) = inner.as_ref() {
                        return Ok(Some(ename.clone()));
                    }
                    return Ok(inferred_enum);
                }
            }
        }
        for pats in arms {
            for pat in *pats {
                let mut pat = pat;
                while let MatchPat::Guard(sub, g) = pat {
                    if crate::frontend::is_trusted_guard(g) { pat = sub; } else { break; }
                }
                match pat {
                    MatchPat::Wildcard | MatchPat::Bind(_) => has_wildcard = true,
                    MatchPat::Struct(_, _, checks) => {
                        if checks.is_empty() { has_wildcard = true; }
                    }
                    MatchPat::Guard(inner, _) => {
                        let mut cur = inner.as_ref();
                        while let MatchPat::Guard(sub, _) = cur { cur = sub.as_ref(); }
                        if let MatchPat::Enum(ename, variant, _) = cur {
                            if let Some(ref expected) = inferred_enum {
                                if expected != ename {
                                    return Err(format!("mixed enum types in match: '{expected}' and '{ename}'"));
                                }
                            } else {
                                inferred_enum = Some(ename.clone());
                            }
                            self.enum_variant(ename, variant)?;
                        }
                    }
                    MatchPat::Bool(b) => covered_bools[usize::from(*b)] = true,
                    MatchPat::Enum(ename, variant, _) => {
                        if let Some(ref expected) = inferred_enum {
                            if expected != ename {
                                return Err(format!("mixed enum types in match: '{expected}' and '{ename}'"));
                            }
                        } else {
                            inferred_enum = Some(ename.clone());
                        }
                        self.enum_variant(ename, variant)?;
                        covered_variants.insert(variant.clone());
                    }
                    MatchPat::Int(..) | MatchPat::Range(..) | MatchPat::Str(_) => {}
                }
            }
        }
        if has_wildcard { return Ok(inferred_enum); }
        if base_scrut == Some("bool") && covered_bools[0] && covered_bools[1] { return Ok(None); }
        if let Some(ref ename) = inferred_enum {
            let info = &self.enums[ename];
            if info.variants.iter().all(|v| covered_variants.contains(&v.name)) {
                return Ok(inferred_enum);
            }
            return Err(format!("non-exhaustive match on enum '{ename}'"));
        }
        Err("non-exhaustive match: add a wildcard '_' arm".into())
    }

    fn combine_pats(
        &self,
        scrut_var: &str,
        pats: &[MatchPat],
        scrut_enum: Option<&str>,
        scrut_ty: Option<&str>,
    ) -> Result<(Option<Expr>, Vec<(String, String, String)>, Option<Expr>), String> {
        let mut combined: Option<Expr> = None;
        let mut bindings: Vec<(String, String, String)> = Vec::new();
        let mut guard_out: Option<Expr> = None;
        for pat in pats {
            let (cond, b, g) = self.pat_condition(scrut_var, pat, scrut_enum, scrut_ty)?;
            if !b.is_empty() && pats.len() > 1 {
                return Err("bindings inside OR-patterns are unsupported".into());
            }
            bindings.extend(b);
            if guard_out.is_none() { guard_out = g; }
            let Some(cond) = cond else {
                return Ok((None, bindings, guard_out));
            };
            combined = Some(match combined {
                None => cond,
                Some(prev) => Expr::Logical("||".into(), Box::new(prev), Box::new(cond)),
            });
        }
        Ok((combined, bindings, guard_out))
    }

    fn desugar_expr(&mut self, e: Expr, env: &HashMap<String, String>, prelude: &mut Vec<Stmt>) -> Result<Expr, String> {
        match e {
            Expr::BorrowTemp(inner, m) => {
                let di = self.desugar_expr(*inner, env, prelude)?;
                let tmp = self.fresh("borrow_tmp");
                prelude.push(if m { Stmt::LetMut(tmp.clone(), None, di) } else { Stmt::Let(tmp.clone(), None, di) });
                Ok(Expr::Borrow(tmp, m))
            }
            Expr::Path(head, member) => {
                if self.is_enum(&head) {
                    let (v_idx, vdef) = self.enum_variant(&head, &member)?;
                    if !vdef.fields.is_empty() {
                        return Err(format!("enum variant '{head}::{member}' requires payload arguments"));
                    }
                    if self.is_data_enum(&head) {
                        return self.build_data_variant(&head, v_idx, vec![]);
                    }
                    let disc = vdef.discriminant;
                    if disc < 0 {
                        Ok(Expr::Neg(Box::new(Expr::Integer(format!("{}i32", disc.unsigned_abs())))))
                    } else {
                        Ok(Expr::Integer(format!("{disc}i32")))
                    }
                } else {
                    Ok(Expr::Name(format!("{head}::{member}")))
                }
            }
            Expr::MethodCall(recv, method, args) => {
                if let Some(fld) = method.strip_prefix("$field$") {
                    let dr = self.desugar_expr(*recv, env, prelude)?;
                    return Ok(match dr {
                        Expr::Name(v) => Expr::Field(v, fld.to_string()),
                        Expr::Field(v, path) => Expr::Field(v, format!("{path}.{fld}")),
                        other => {
                            let tmp = self.fresh("fld");
                            prelude.push(Stmt::Let(tmp.clone(), None, other));
                            Expr::Field(tmp, fld.to_string())
                        }
                    });
                }
                if method == "$index" && args.len() == 1 {
                    let rty = self.expr_type(&recv, env);
                    if let Some(base) = rty.as_deref().map(Self::strip_ref_box) {
                        if base.starts_with('[') && base.contains(';') {
                            let dr = self.desugar_expr(*recv, env, prelude)?;
                            let di = self.desugar_expr(args.into_iter().next().unwrap(), env, prelude)?;
                            let arr_name = match dr {
                                Expr::Name(v) => v,
                                other => {
                                    let tmp = self.fresh("idx_arr");
                                    prelude.push(Stmt::Let(tmp.clone(), None, other));
                                    tmp
                                }
                            };
                            return Ok(Expr::Index(arr_name, vec![di]));
                        }
                    }
                }
                let rty = self.expr_type(&recv, env)
                    .ok_or_else(|| format!("cannot infer receiver type for method '.{method}()' on {recv:?}"))?;
                let stripped = Self::strip_ref_box(&rty);
                let base = stripped.strip_prefix("$enum_").unwrap_or(stripped).to_string();
                let (full_name, mode, _) = self.methods.get(&(base.clone(), method.clone())).cloned()
                    .ok_or_else(|| {
                        let cands = self.methods.keys().filter(|(b, _)| b == &base).map(|(_, m)| m.as_str());
                        let hint = crate::frontend::suggest_similar(&method, cands).unwrap_or_default();
                        format!("no method '{method}' found for type '{base}'{hint}")
                    })?;
                let recv_desugared = self.desugar_expr(*recv, env, prelude)?;
                let recv_arg = match mode {
                    SelfMode::Value => recv_desugared,
                    SelfMode::Ref | SelfMode::MutRef => {
                        let need_mut = mode == SelfMode::MutRef;
                        let already_ref = rty.starts_with('&') && rty != "&str" && rty != "&'static str";
                        let is_box = rty.starts_with("Box<");
                        if already_ref {
                            if need_mut && !rty.starts_with("&mut ") {
                                return Err(format!("cannot call '&mut self' method '{method}' through shared reference"));
                            }
                            recv_desugared
                        } else if let Expr::Name(v) = recv_desugared {
                            if is_box {
                                Expr::Borrow(format!("$box_deref${v}"), need_mut)
                            } else {
                                Expr::Borrow(v, need_mut)
                            }
                        } else {
                            let tmp = self.fresh("recv");
                            prelude.push(if need_mut {
                                Stmt::LetMut(tmp.clone(), None, recv_desugared)
                            } else {
                                Stmt::Let(tmp.clone(), None, recv_desugared)
                            });
                            if is_box {
                                Expr::Borrow(format!("$box_deref${tmp}"), need_mut)
                            } else {
                                Expr::Borrow(tmp, need_mut)
                            }
                        }
                    }
                };
                let mut call_args = Vec::with_capacity(args.len() + 1);
                call_args.push(recv_arg);
                for arg in args {
                    call_args.push(self.desugar_expr(arg, env, prelude)?);
                }
                Ok(Expr::Call(full_name, call_args))
            }
            Expr::Block(stmts, tail) => self.desugar_block_expr(stmts, tail, env, prelude),
            Expr::Match(scrut, arms) => self.desugar_match_expr(*scrut, arms, env, prelude),
            Expr::Compare(op, a, b) => {
                let ta = self.expr_type(&a, env);
                let tb = self.expr_type(&b, env);
                if matches!(op.as_str(), "==" | "!=")
                    && (ta.as_deref().map(Self::strip_ref_box) == Some("$str")
                        || tb.as_deref().map(Self::strip_ref_box) == Some("$str"))
                {
                    self.uses_str.set(true);
                    let da = self.desugar_expr(*a, env, prelude)?;
                    let db = self.desugar_expr(*b, env, prelude)?;
                    let borrow_str = |expr: Expr, ty: Option<&str>, pre: &mut Vec<Stmt>, ctx: &mut Self| -> Expr {
                        let base = ty.map(Self::strip_ref_box);
                        if base == Some("String") {
                            let sref = if ty.is_some_and(|t| t.starts_with('&')) {
                                expr
                            } else if let Expr::Name(n) = expr {
                                Expr::Borrow(n, false)
                            } else {
                                let st = ctx.fresh("str_own");
                                pre.push(Stmt::Let(st.clone(), None, expr));
                                Expr::Borrow(st, false)
                            };
                            let view = ctx.fresh("str_view");
                            pre.push(Stmt::Let(view.clone(), None, Expr::Call("String::as_str".into(), vec![sref])));
                            return Expr::Borrow(view, false);
                        }
                        let already_ref = ty.is_some_and(|t| t == "&$str" || t == "&mut $str");
                        if already_ref {
                            expr
                        } else if let Expr::Name(n) = expr {
                            Expr::Borrow(n, false)
                        } else {
                            let tmp = ctx.fresh("str_cmp");
                            pre.push(Stmt::Let(tmp.clone(), None, expr));
                            Expr::Borrow(tmp, false)
                        }
                    };
                    let ra = borrow_str(da, ta.as_deref(), prelude, self);
                    let rb = borrow_str(db, tb.as_deref(), prelude, self);
                    let eq = Expr::Call("$str::eq".into(), vec![ra, rb]);
                    return Ok(if op == "!=" { Expr::Not(Box::new(eq)) } else { eq });
                }
                if matches!(op.as_str(), "==" | "!=") {
                    if let Some(base) = ta.as_deref().map(Self::strip_ref_box) {
                        if self.methods.get(&(base.to_string(), "eq".into())).is_some()
                            && (!self.is_enum(base) || self.is_data_enum(base))
                        {
                            let da = self.desugar_expr(*a, env, prelude)?;
                            let db = self.desugar_expr(*b, env, prelude)?;
                            let borrow_rec = |expr: Expr, ty: Option<&str>, pre: &mut Vec<Stmt>, ctx: &mut Self| -> Expr {
                                let already_ref = ty.is_some_and(|t| t.starts_with('&') && t != "&str" && t != "&'static str");
                                if already_ref {
                                    expr
                                } else if let Expr::Name(n) = expr {
                                    Expr::Borrow(n, false)
                                } else {
                                    let tmp = ctx.fresh("eq_tmp");
                                    pre.push(Stmt::Let(tmp.clone(), None, expr));
                                    Expr::Borrow(tmp, false)
                                }
                            };
                            let ra = borrow_rec(da, ta.as_deref(), prelude, self);
                            let rb = borrow_rec(db, tb.as_deref(), prelude, self);
                            let eq = Expr::Call(format!("{base}::eq"), vec![ra, rb]);
                            return Ok(if op == "!=" { Expr::Not(Box::new(eq)) } else { eq });
                        }
                    }
                }
                if matches!(op.as_str(), "<" | "<=" | ">" | ">=") {
                    if let Some(base) = ta.as_deref().map(Self::strip_ref_box) {
                        if self.methods.get(&(base.to_string(), "cmp_order".into())).is_some()
                            && !self.is_enum(base)
                        {
                            let da = self.desugar_expr(*a, env, prelude)?;
                            let db = self.desugar_expr(*b, env, prelude)?;
                            let borrow_rec = |expr: Expr, ty: Option<&str>, pre: &mut Vec<Stmt>, ctx: &mut Self| -> Expr {
                                let already_ref = ty.is_some_and(|t| t.starts_with('&') && t != "&str" && t != "&'static str");
                                if already_ref {
                                    expr
                                } else if let Expr::Name(n) = expr {
                                    Expr::Borrow(n, false)
                                } else {
                                    let tmp = ctx.fresh("ord_tmp");
                                    pre.push(Stmt::Let(tmp.clone(), None, expr));
                                    Expr::Borrow(tmp, false)
                                }
                            };
                            let ra = borrow_rec(da, ta.as_deref(), prelude, self);
                            let rb = borrow_rec(db, tb.as_deref(), prelude, self);
                            let ord = Expr::Call(format!("{base}::cmp_order"), vec![ra, rb]);
                            return Ok(Expr::Compare(op, Box::new(ord), Box::new(Expr::Integer("0i32".into()))));
                        }
                    }
                }
                match (ta.as_deref().filter(|t| self.is_enum(t)), tb.as_deref().filter(|t| self.is_enum(t))) {
                    (Some(ea), Some(eb)) if ea != eb => {
                        return Err(format!("cannot compare distinct enums '{ea}' and '{eb}'"));
                    }
                    (Some(e), _) if self.is_data_enum(e) => {
                        return Err(format!("data enum '{e}' cannot be compared directly; use match"));
                    }
                    (_, Some(e)) if self.is_data_enum(e) => {
                        return Err(format!("data enum '{e}' cannot be compared directly; use match"));
                    }
                    (Some(e), None) | (None, Some(e)) => {
                        return Err(format!("cannot compare enum '{e}' with non-enum value (use 'as i32')"));
                    }
                    _ => {}
                }
                let da = self.desugar_expr(*a, env, prelude)?;
                let db = self.desugar_expr(*b, env, prelude)?;
                Ok(Expr::Compare(op, Box::new(da), Box::new(db)))
            }
            Expr::Cast(inner, target) => {
                let d = self.desugar_expr(*inner, env, prelude)?;
                Ok(Expr::Cast(Box::new(d), self.rewrite_type(&target)))
            }
            Expr::Neg(a) => {
                if let Some(ta) = self.expr_type(&a, env) {
                    let base = Self::strip_ref_box(&ta).to_string();
                    if let Some((full_fn, _, _)) = self.methods.get(&(base, "neg".into())).cloned() {
                        let da = self.desugar_expr(*a, env, prelude)?;
                        return Ok(Expr::Call(full_fn, vec![da]));
                    }
                }
                Ok(Expr::Neg(Box::new(self.desugar_expr(*a, env, prelude)?)))
            }
            Expr::Not(a) => Ok(Expr::Not(Box::new(self.desugar_expr(*a, env, prelude)?))),
            Expr::Binary(op, a, b) => {
                let mname = match op {
                    '+' => Some("add"),
                    '-' => Some("sub"),
                    '*' => Some("mul"),
                    '/' => Some("div"),
                    '%' => Some("rem"),
                    '&' => Some("bitand"),
                    '|' => Some("bitor"),
                    '^' => Some("bitxor"),
                    '<' => Some("shl"),
                    '>' => Some("shr"),
                    _ => None,
                };
                if let Some(m) = mname {
                    if let Some(ta) = self.expr_type(&a, env) {
                        let base = Self::strip_ref_box(&ta).to_string();
                        if let Some((full_fn, _, _)) = self.methods.get(&(base, m.into())).cloned() {
                            let da = self.desugar_expr(*a, env, prelude)?;
                            let db = self.desugar_expr(*b, env, prelude)?;
                            return Ok(Expr::Call(full_fn, vec![da, db]));
                        }
                    }
                }
                let da = self.desugar_expr(*a, env, prelude)?;
                let db = self.desugar_expr(*b, env, prelude)?;
                Ok(Expr::Binary(op, Box::new(da), Box::new(db)))
            }
            Expr::Logical(op, a, b) => {
                let da = self.desugar_expr(*a, env, prelude)?;
                let db = self.desugar_expr(*b, env, prelude)?;
                Ok(Expr::Logical(op, Box::new(da), Box::new(db)))
            }
            Expr::If(c, a, b) => self.desugar_if_expr(*c, *a, *b, env, prelude),
            Expr::Call(n, args) => self.desugar_call(n, args, env, prelude),
            Expr::Record(n, fields) => {
                if let Some((ename, vname)) = n.rsplit_once("::") {
                    if self.is_enum(ename) && self.enums[ename].variants.iter().any(|v| v.name == vname) {
                        let (v_idx, vdef) = self.enum_variant(ename, vname)?;
                        if !vdef.is_struct {
                            return Err(format!("tuple/unit enum variant '{ename}::{vname}' cannot be constructed with '{{ ... }}'"));
                        }
                        if fields.len() != vdef.fields.len() {
                            return Err(format!("enum variant '{ename}::{vname}' expects {} field(s), got {}", vdef.fields.len(), fields.len()));
                        }
                        let mut provided = Vec::with_capacity(fields.len());
                        for (fname, val) in fields {
                            let dv = self.desugar_expr(val, env, prelude)?;
                            provided.push((fname, dv));
                        }
                        return self.build_data_variant(ename, v_idx, provided);
                    }
                }
                let mut base_upd: Option<Expr> = None;
                let mut out = Vec::with_capacity(fields.len());
                for (f, v) in fields {
                    if f == ".." {
                        base_upd = Some(self.desugar_expr(v, env, prelude)?);
                    } else {
                        out.push((f, self.desugar_expr(v, env, prelude)?));
                    }
                }
                if let Some(base_e) = base_upd {
                    let bvar = match base_e {
                        Expr::Name(v) => v,
                        other => {
                            let t = self.fresh("upd");
                            prelude.push(Stmt::Let(t.clone(), None, other));
                            t
                        }
                    };
                    if let Some(all_fields) = self.record_fields.get(&n).cloned() {
                        for (fname, _) in all_fields {
                            if !out.iter().any(|(k, _)| k == &fname) {
                                out.push((fname.clone(), Expr::Field(bvar.clone(), fname)));
                            }
                        }
                    }
                }
                Ok(Expr::Record(n, out))
            }
            Expr::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for v in items { out.push(self.desugar_expr(v, env, prelude)?); }
                Ok(Expr::Array(out))
            }
            Expr::Repeat(v, n) => Ok(Expr::Repeat(Box::new(self.desugar_expr(*v, env, prelude)?), n)),
            Expr::Index(n, indices) => {
                let mut out = Vec::with_capacity(indices.len());
                for v in indices { out.push(self.desugar_expr(v, env, prelude)?); }
                if out.len() == 1 {
                    if let Some(ty) = env.get(&n).cloned() {
                        let base = Self::strip_ref_box(&ty);
                        if base.starts_with("Vec__") || base.starts_with("Slice__") {
                            let recv = if ty.starts_with('&') {
                                Expr::Name(n)
                            } else {
                                Expr::Borrow(n, false)
                            };
                            let idx = Expr::Cast(Box::new(out.remove(0)), "usize".into());
                            return Ok(Expr::Call(format!("{base}::at"), vec![recv, idx]));
                        }
                    }
                }
                Ok(Expr::Index(n, out))
            }
            Expr::Try(inner) => self.desugar_try(*inner, env, prelude),
            Expr::Format(fmt, args) => self.desugar_format(fmt, args, env, prelude),
            Expr::StringLit(s) => {
                self.uses_str.set(true);
                let len = s.len();
                Ok(Expr::Record(
                    "$str".into(),
                    vec![
                        ("ptr".into(), Expr::Call("$static_bytes".into(), vec![Expr::StringLit(s)])),
                        ("len".into(), Expr::Integer(format!("{len}usize"))),
                    ],
                ))
            }
            other => Ok(other),
        }
    }

    #[inline(never)]
    fn desugar_block_expr(&mut self, stmts: Vec<Stmt>, tail: Option<Box<Expr>>, env: &HashMap<String, String>, prelude: &mut Vec<Stmt>) -> Result<Expr, String> {
        let mut inner = env.clone();
        self.drop_scopes.push(Vec::new());
        let (dstmts, terminated) = self.desugar_stmts_in_current_scope(stmts, &mut inner)?;
        prelude.extend(dstmts);
        let res = if let Some(t) = tail {
            let mut tpre = Vec::new();
            let dt = self.desugar_expr(*t, &inner, &mut tpre)?;
            self.mark_moved_by_value(&dt);
            prelude.extend(tpre);
            dt
        } else {
            Expr::Integer("0i32".into())
        };
        let popped = self.drop_scopes.pop().unwrap_or_default();
        if !terminated {
            for (var, ty) in popped.into_iter().rev() {
                if !self.moved_vars.contains(&var) {
                    prelude.push(Stmt::Expr(Expr::Call(
                        format!("{ty}::drop"),
                        vec![Expr::Borrow(var, true)],
                    )));
                }
            }
        }
        Ok(res)
    }

    #[inline(never)]
    fn desugar_if_expr(&mut self, c: Expr, a: Expr, b: Expr, env: &HashMap<String, String>, prelude: &mut Vec<Stmt>) -> Result<Expr, String> {
        let dc = self.desugar_expr(c, env, prelude)?;
        let a_div = matches!(&a, Expr::Block(_, None));
        let b_div = matches!(&b, Expr::Block(_, None));
        let res_ty = self.expr_type(&a, env).or_else(|| self.expr_type(&b, env)).filter(|t| t != "()");
        let mut a_pre = Vec::new();
        let mut b_pre = Vec::new();
        let da = self.desugar_expr(a, env, &mut a_pre)?;
        let db = self.desugar_expr(b, env, &mut b_pre)?;
        if a_pre.is_empty() && b_pre.is_empty() && !a_div && !b_div {
            Ok(Expr::If(Box::new(dc), Box::new(da), Box::new(db)))
        } else if let Some(ref rt) = res_ty {
            let rv = self.fresh("ifres");
            let def = self.zero_default(rt, 0)?;
            let rty = self.rewrite_type(rt);
            prelude.push(Stmt::LetMut(rv.clone(), Some(rty), def));
            if !a_div { a_pre.push(Stmt::Assign(rv.clone(), da)); }
            if !b_div { b_pre.push(Stmt::Assign(rv.clone(), db)); }
            prelude.push(Stmt::If(dc, a_pre, b_pre));
            Ok(Expr::Name(rv))
        } else {
            if !a_div { a_pre.push(Stmt::Expr(da)); }
            if !b_div { b_pre.push(Stmt::Expr(db)); }
            prelude.push(Stmt::If(dc, a_pre, b_pre));
            Ok(Expr::Integer("0i32".into()))
        }
    }

    #[inline(never)]
    fn desugar_match_expr(&mut self, scrut: Expr, arms: Vec<(Vec<MatchPat>, Expr)>, env: &HashMap<String, String>, prelude: &mut Vec<Stmt>) -> Result<Expr, String> {
        let scrut_ty = self.expr_type(&scrut, env);
        let arm_pats: Vec<&[MatchPat]> = arms.iter().map(|(p, _)| p.as_slice()).collect();
        let scrut_enum = self.check_exhaustiveness(&arm_pats, scrut_ty.as_deref())?;
        let scrut_is_ref_name = matches!(&scrut, Expr::Name(_))
            && scrut_ty.as_deref().is_some_and(|t| t.starts_with('&') && t != "&str" && t != "&'static str");
        let scrut_var = if scrut_is_ref_name {
            let Expr::Name(n) = scrut else { unreachable!() };
            n
        } else {
            let scrut_expr = self.desugar_expr(scrut, env, prelude)?;
            let var = self.fresh("match");
            prelude.push(Stmt::Let(var.clone(), None, scrut_expr));
            var
        };

        let has_block_arm = arms.iter().any(|(_, b)| matches!(b, Expr::Block(..)));
        let mut res_ty = arms.iter().find_map(|(pats, b)| {
            let mut arm_env = env.clone();
            if let Ok((_, bs, _)) = self.combine_pats(&scrut_var, pats, scrut_enum.as_deref(), scrut_ty.as_deref()) {
                for (bname, _, fty) in bs { arm_env.insert(bname, fty); }
            }
            self.expr_type(b, &arm_env)
        });
        if res_ty.as_deref() == Some("()") { res_ty = None; }

        let mut cond_env = env.clone();
        if let Some(ref st) = scrut_ty {
            cond_env.insert(scrut_var.clone(), st.clone());
        }

        if has_block_arm {
            let res_var = if let Some(ref rt) = res_ty {
                let v = self.fresh("mres");
                let def = self.zero_default(rt, 0)?;
                let rty = self.rewrite_type(rt);
                prelude.push(Stmt::LetMut(v.clone(), Some(rty), def));
                Some(v)
            } else {
                None
            };
            let mut lowered_stmt_arms: Vec<(Option<Expr>, Vec<Stmt>)> = Vec::with_capacity(arms.len());
            for (pats, body) in arms {
                let (cond, bindings, guard) = self.combine_pats(&scrut_var, &pats, scrut_enum.as_deref(), scrut_ty.as_deref())?;
                let cond = match cond {
                    Some(c) if scrut_enum.is_none() => Some(self.desugar_expr(c, &cond_env, prelude)?),
                    other => other,
                };
                let cond = match (cond, guard) {
                    (c, None) => c,
                    (None, Some(g)) => Some(self.desugar_expr(g, &cond_env, prelude)?),
                    (Some(c), Some(g)) => {
                        let dg = self.desugar_expr(g, &cond_env, prelude)?;
                        Some(Expr::Logical("&&".into(), Box::new(c), Box::new(dg)))
                    }
                };
                let mut aenv = env.clone();
                let mut arm_stmts = Vec::new();
                for (bname, rec_field, fty) in bindings {
                    let is_drop = self.droppable.contains(&fty);
                    aenv.insert(bname.clone(), fty);
                    let rhs = if rec_field.is_empty() {
                        Expr::Name(scrut_var.clone())
                    } else {
                        Expr::Field(scrut_var.clone(), rec_field)
                    };
                    arm_stmts.push(if is_drop {
                        Stmt::LetMut(bname, None, rhs)
                    } else {
                        Stmt::Let(bname, None, rhs)
                    });
                }
                let (stmts_in, tail_opt) = match body {
                    Expr::Block(ss, t) => (ss, t),
                    other => (vec![], Some(Box::new(other))),
                };
                self.drop_scopes.push(Vec::new());
                let (ds, terminated) = self.desugar_stmts_in_current_scope(stmts_in, &mut aenv)?;
                arm_stmts.extend(ds);
                if let Some(t) = tail_opt {
                    let mut tpre = Vec::new();
                    let dt = self.desugar_expr(*t, &aenv, &mut tpre)?;
                    self.mark_moved_by_value(&dt);
                    arm_stmts.extend(tpre);
                    if let Some(ref rv) = res_var {
                        arm_stmts.push(Stmt::Assign(rv.clone(), dt));
                    } else {
                        arm_stmts.push(Stmt::Expr(dt));
                    }
                }
                let popped = self.drop_scopes.pop().unwrap_or_default();
                if !terminated {
                    for (var, ty) in popped.into_iter().rev() {
                        if !self.moved_vars.contains(&var) {
                            arm_stmts.push(Stmt::Expr(Expr::Call(
                                format!("{ty}::drop"),
                                vec![Expr::Borrow(var, true)],
                            )));
                        }
                    }
                }
                lowered_stmt_arms.push((cond, arm_stmts));
            }
            let mut acc: Vec<Stmt> = lowered_stmt_arms.pop().unwrap().1;
            for (cond, body) in lowered_stmt_arms.into_iter().rev() {
                acc = match cond {
                    None => body,
                    Some(c) => vec![Stmt::If(c, body, acc)],
                };
            }
            prelude.extend(acc);
            return Ok(match res_var {
                Some(v) => Expr::Name(v),
                None => Expr::Integer("0i32".into()),
            });
        }

        let mut lowered_arms = Vec::with_capacity(arms.len());
        let mut any_pre = false;
        for (pats, body) in arms {
            let (cond, bindings, guard) = self.combine_pats(&scrut_var, &pats, scrut_enum.as_deref(), scrut_ty.as_deref())?;
            let cond = match cond {
                Some(c) if scrut_enum.is_none() => Some(self.desugar_expr(c, &cond_env, prelude)?),
                other => other,
            };
            let cond = match (cond, guard) {
                (c, None) => c,
                (None, Some(g)) => Some(self.desugar_expr(g, &cond_env, prelude)?),
                (Some(c), Some(g)) => {
                    let dg = self.desugar_expr(g, &cond_env, prelude)?;
                    Some(Expr::Logical("&&".into(), Box::new(c), Box::new(dg)))
                }
            };
            let mut arm_env = env.clone();
            let mut sub_map = HashMap::new();
            for (bname, rec_field, fty) in &bindings {
                arm_env.insert(bname.clone(), fty.clone());
                sub_map.insert(bname.clone(), rec_field.clone());
            }
            let substituted = if sub_map.is_empty() {
                body
            } else {
                substitute_match_bindings(body, &scrut_var, &sub_map)
            };
            let mut arm_pre = Vec::new();
            let body_expr = self.desugar_expr(substituted, &arm_env, &mut arm_pre)?;
            if !arm_pre.is_empty() { any_pre = true; }
            lowered_arms.push((cond, arm_pre, body_expr));
        }
        if any_pre {
            let res_var = if let Some(ref rt) = res_ty {
                let v = self.fresh("mres");
                let def = self.zero_default(rt, 0)?;
                let rty = self.rewrite_type(rt);
                prelude.push(Stmt::LetMut(v.clone(), Some(rty), def));
                Some(v)
            } else {
                None
            };
            let last = lowered_arms.pop().unwrap();
            let mut acc = last.1;
            if let Some(ref rv) = res_var { acc.push(Stmt::Assign(rv.clone(), last.2)); }
            else { acc.push(Stmt::Expr(last.2)); }
            for (cond, mut pre, body) in lowered_arms.into_iter().rev() {
                if let Some(ref rv) = res_var { pre.push(Stmt::Assign(rv.clone(), body)); }
                else { pre.push(Stmt::Expr(body)); }
                acc = match cond {
                    None => pre,
                    Some(c) => vec![Stmt::If(c, pre, acc)],
                };
            }
            prelude.extend(acc);
            return Ok(match res_var {
                Some(v) => Expr::Name(v),
                None => Expr::Integer("0i32".into()),
            });
        }
        let mut acc = lowered_arms.pop().unwrap().2;
        for (cond, _, body) in lowered_arms.into_iter().rev() {
            acc = match cond {
                None => body,
                Some(c) => Expr::If(Box::new(c), Box::new(body), Box::new(acc)),
            };
        }
        Ok(acc)
    }

    #[inline(never)]
    fn desugar_call(&mut self, n: String, args: Vec<Expr>, env: &HashMap<String, String>, prelude: &mut Vec<Stmt>) -> Result<Expr, String> {
        if let Some(vtype) = n.strip_prefix("$vec_lit::") {
            let vtype = vtype.to_string();
            let tmp = self.fresh("vec");
            let len = args.len();
            prelude.push(Stmt::LetMut(
                tmp.clone(),
                None,
                Expr::Call(format!("{vtype}::with_capacity"), vec![Expr::Integer(format!("{len}usize"))]),
            ));
            for item in args {
                let di = self.desugar_expr(item, env, prelude)?;
                prelude.push(Stmt::Expr(Expr::Call(
                    format!("{vtype}::push"),
                    vec![Expr::Borrow(tmp.clone(), true), di],
                )));
            }
            return Ok(Expr::Name(tmp));
        }
        if let Some(vtype) = n.strip_prefix("$vec_rep::") {
            let vtype = vtype.to_string();
            let mut it = args.into_iter();
            let val = self.desugar_expr(it.next().unwrap(), env, prelude)?;
            let cnt = self.desugar_expr(it.next().unwrap(), env, prelude)?;
            let tmp = self.fresh("vec");
            let cnt_var = self.fresh("vrep_n");
            let val_var = self.fresh("vrep_v");
            let idx_var = self.fresh("vrep_i");
            prelude.push(Stmt::Let(cnt_var.clone(), Some("usize".into()), cnt));
            prelude.push(Stmt::Let(val_var.clone(), None, val));
            prelude.push(Stmt::LetMut(
                tmp.clone(),
                None,
                Expr::Call(format!("{vtype}::with_capacity"), vec![Expr::Name(cnt_var.clone())]),
            ));
            prelude.push(Stmt::LetMut(idx_var.clone(), Some("usize".into()), Expr::Integer("0usize".into())));
            prelude.push(Stmt::While(
                Expr::Compare("<".into(), Box::new(Expr::Name(idx_var.clone())), Box::new(Expr::Name(cnt_var))),
                vec![
                    Stmt::Expr(Expr::Call(
                        format!("{vtype}::push"),
                        vec![Expr::Borrow(tmp.clone(), true), Expr::Name(val_var)],
                    )),
                    Stmt::Assign(
                        idx_var.clone(),
                        Expr::Binary('+', Box::new(Expr::Name(idx_var)), Box::new(Expr::Integer("1usize".into()))),
                    ),
                ],
            ));
            return Ok(Expr::Name(tmp));
        }
        if let Some((ename, vname)) = n.rsplit_once("::") {
            if self.is_enum(ename) && self.enums[ename].variants.iter().any(|v| v.name == vname) {
                let (v_idx, vdef) = self.enum_variant(ename, vname)?;
                if vdef.is_struct {
                    return Err(format!("struct enum variant '{ename}::{vname}' must be constructed with '{{ ... }}'"));
                }
                if args.len() != vdef.fields.len() {
                    return Err(format!("enum variant '{ename}::{vname}' expects {} argument(s), got {}", vdef.fields.len(), args.len()));
                }
                let mut provided = Vec::with_capacity(args.len());
                for (idx, arg) in args.into_iter().enumerate() {
                    let da = self.desugar_expr(arg, env, prelude)?;
                    provided.push((idx.to_string(), da));
                }
                return self.build_data_variant(ename, v_idx, provided);
            }
        }
        let mut out = Vec::with_capacity(args.len());
        for a in args { out.push(self.desugar_expr(a, env, prelude)?); }
        Ok(Expr::Call(n, out))
    }

    #[inline(never)]
    fn desugar_try(&mut self, inner: Expr, env: &HashMap<String, String>, prelude: &mut Vec<Stmt>) -> Result<Expr, String> {
        let ity = self.expr_type(&inner, env)
            .ok_or_else(|| "cannot infer type of '?' operand".to_string())?;
        let base = Self::strip_ref_box(&ity).to_string();
        let ret_ty = self.current_return_type.clone()
            .ok_or_else(|| "'?' operator requires enclosing function to return Option or Result".to_string())?;
        let di = self.desugar_expr(inner, env, prelude)?;
        let tmp = self.fresh("try");
        prelude.push(Stmt::Let(tmp.clone(), None, di));
        if base.starts_with("Option__") {
            if !ret_ty.starts_with("Option__") || !self.is_enum(&ret_ty) {
                return Err(format!("'?' on Option requires enclosing function to return Option, found '{ret_ty}'"));
            }
            let none_val = self.build_data_variant(&ret_ty, 1, vec![])?;
            let mut early = self.emit_drops_from(0);
            early.push(Stmt::Return(Some(none_val)));
            prelude.push(Stmt::If(
                Expr::Compare("==".into(), Box::new(Expr::Field(tmp.clone(), "__tag".into())), Box::new(Expr::Integer("1i32".into()))),
                early,
                vec![],
            ));
            Ok(Expr::Field(tmp, "v0_0".into()))
        } else if base.starts_with("Result__") {
            if !ret_ty.starts_with("Result__") || !self.is_enum(&ret_ty) {
                return Err(format!("'?' on Result requires enclosing function to return Result, found '{ret_ty}'"));
            }
            let err_val = self.build_data_variant(&ret_ty, 1, vec![("0".into(), Expr::Field(tmp.clone(), "v1_0".into()))])?;
            let mut early = self.emit_drops_from(0);
            early.push(Stmt::Return(Some(err_val)));
            prelude.push(Stmt::If(
                Expr::Compare("==".into(), Box::new(Expr::Field(tmp.clone(), "__tag".into())), Box::new(Expr::Integer("1i32".into()))),
                early,
                vec![],
            ));
            Ok(Expr::Field(tmp, "v0_0".into()))
        } else {
            Err(format!("'?' operator is only supported on Option and Result, found '{base}'"))
        }
    }

    #[inline(never)]
    fn desugar_format(&mut self, fmt: String, args: Vec<Expr>, env: &HashMap<String, String>, prelude: &mut Vec<Stmt>) -> Result<Expr, String> {
        self.uses_str.set(true);
        let mut segments: Vec<String> = vec![String::new()];
        let mut specs: Vec<FormatSpec> = Vec::new();
        let bytes = fmt.as_bytes();
        let mut k = 0;
        while k < bytes.len() {
            if bytes[k] == b'{' {
                if bytes.get(k + 1) == Some(&b'{') { segments.last_mut().unwrap().push('{'); k += 2; }
                else if bytes.get(k + 1) == Some(&b'}') { specs.push(FormatSpec::default()); segments.push(String::new()); k += 2; }
                else if bytes.get(k + 1) == Some(&b':') {
                    let mut end = k + 2;
                    while end < bytes.len() && bytes[end] != b'}' { end += 1; }
                    if end >= bytes.len() { return Err("unclosed format specifier in format!".into()); }
                    specs.push(parse_format_spec(&fmt[k + 2..end])?);
                    segments.push(String::new());
                    k = end + 1;
                }
                else { return Err("unsupported format specifier in format! (use '{}', '{:?}', or '{{')".into()); }
            } else if bytes[k] == b'}' {
                if bytes.get(k + 1) == Some(&b'}') { segments.last_mut().unwrap().push('}'); k += 2; }
                else { return Err("unmatched '}' in format! string".into()); }
            } else {
                let ch = fmt[k..].chars().next().unwrap();
                segments.last_mut().unwrap().push(ch);
                k += ch.len_utf8();
            }
        }
        if segments.len() - 1 != args.len() {
            return Err(format!("format! expects {} argument(s), got {}", segments.len() - 1, args.len()));
        }
        let out_var = self.fresh("fmt");
        prelude.push(Stmt::LetMut(out_var.clone(), None, Expr::Call("String::new".into(), vec![])));
        let mut arg_iter = args.into_iter().zip(specs.into_iter());
        for seg in segments {
            if !seg.is_empty() {
                let lit = self.desugar_expr(Expr::StringLit(seg), env, prelude)?;
                prelude.push(Stmt::Expr(Expr::Call(
                    "String::push_str".into(),
                    vec![Expr::Borrow(out_var.clone(), true), lit],
                )));
            }
            if let Some((arg, spec)) = arg_iter.next() {
                let dbg = spec.debug;
                let aty = self.expr_type(&arg, env);
                let base_ty = aty.as_deref().map(Self::strip_ref_box).map(str::to_owned);
                let da = self.desugar_expr(arg, env, prelude)?;
                let target_var = if spec.width.is_some() {
                    let av = self.fresh("farg");
                    prelude.push(Stmt::LetMut(av.clone(), None, Expr::Call("String::new".into(), vec![])));
                    av
                } else {
                    out_var.clone()
                };
                let mut handled = false;
                let fmt_method = if dbg { "debug_str" } else { "fmt_str" };
                if spec.radix.is_none() {
                    if let Some(ref bty) = base_ty {
                        if let Some((fmt_fn, _, _)) = self.methods.get(&(bty.clone(), fmt_method.into())).cloned() {
                            let aref = match da.clone() {
                                Expr::Name(v) if aty.as_deref().is_some_and(|t| t.starts_with('&')) => Expr::Name(v),
                                Expr::Name(v) => Expr::Borrow(v, false),
                                other => {
                                    let t = self.fresh("dbg_v");
                                    prelude.push(Stmt::Let(t.clone(), None, other));
                                    Expr::Borrow(t, false)
                                }
                            };
                            let ds_var = self.fresh("dbg_s");
                            prelude.push(Stmt::LetMut(ds_var.clone(), None, Expr::Call(fmt_fn, vec![aref])));
                            let slice = Expr::Call("String::as_str".into(), vec![Expr::Borrow(ds_var.clone(), false)]);
                            prelude.push(Stmt::Expr(Expr::Call(
                                "String::push_str".into(),
                                vec![Expr::Borrow(target_var.clone(), true), slice],
                            )));
                            prelude.push(Stmt::Expr(Expr::Call(
                                "String::drop".into(),
                                vec![Expr::Borrow(ds_var, true)],
                            )));
                            handled = true;
                        }
                    }
                }
                if !handled {
                    match base_ty.as_deref() {
                        Some("$str") => {
                            if dbg {
                                let q = self.desugar_expr(Expr::StringLit("\"".into()), env, prelude)?;
                                prelude.push(Stmt::Expr(Expr::Call("String::push_str".into(), vec![Expr::Borrow(target_var.clone(), true), q])));
                            }
                            prelude.push(Stmt::Expr(Expr::Call(
                                "String::push_str".into(),
                                vec![Expr::Borrow(target_var.clone(), true), da],
                            )));
                            if dbg {
                                let q = self.desugar_expr(Expr::StringLit("\"".into()), env, prelude)?;
                                prelude.push(Stmt::Expr(Expr::Call("String::push_str".into(), vec![Expr::Borrow(target_var.clone(), true), q])));
                            }
                        }
                        Some("String") => {
                            if dbg {
                                let q = self.desugar_expr(Expr::StringLit("\"".into()), env, prelude)?;
                                prelude.push(Stmt::Expr(Expr::Call("String::push_str".into(), vec![Expr::Borrow(target_var.clone(), true), q])));
                            }
                            let sref = match da {
                                Expr::Name(v) if aty.as_deref().is_some_and(|t| t.starts_with('&')) => Expr::Name(v),
                                Expr::Name(v) => Expr::Borrow(v, false),
                                other => {
                                    let t = self.fresh("fmt_s");
                                    prelude.push(Stmt::Let(t.clone(), None, other));
                                    Expr::Borrow(t, false)
                                }
                            };
                            let slice = Expr::Call("String::as_str".into(), vec![sref]);
                            prelude.push(Stmt::Expr(Expr::Call(
                                "String::push_str".into(),
                                vec![Expr::Borrow(target_var.clone(), true), slice],
                            )));
                            if dbg {
                                let q = self.desugar_expr(Expr::StringLit("\"".into()), env, prelude)?;
                                prelude.push(Stmt::Expr(Expr::Call("String::push_str".into(), vec![Expr::Borrow(target_var.clone(), true), q])));
                            }
                        }
                        Some("bool") => {
                            prelude.push(Stmt::Expr(Expr::Call(
                                "String::push_bool".into(),
                                vec![Expr::Borrow(target_var.clone(), true), da],
                            )));
                        }
                        Some("f32" | "f64") => {
                            let prec = spec.precision.map(|p| p as i64).unwrap_or(-1);
                            prelude.push(Stmt::Expr(Expr::Call(
                                "String::push_f64".into(),
                                vec![
                                    Expr::Borrow(target_var.clone(), true),
                                    Expr::Cast(Box::new(da), "f64".into()),
                                    Expr::Integer(format!("{prec}i64")),
                                ],
                            )));
                        }
                        Some("u8" | "u16" | "u32" | "u64" | "usize") => {
                            if let Some((base, upper)) = spec.radix_args() {
                                prelude.push(Stmt::Expr(Expr::Call(
                                    "String::push_u64_radix".into(),
                                    vec![
                                        Expr::Borrow(target_var.clone(), true),
                                        Expr::Cast(Box::new(da), "u64".into()),
                                        Expr::Integer(format!("{base}u64")),
                                        Expr::Bool(upper),
                                    ],
                                )));
                            } else {
                                prelude.push(Stmt::Expr(Expr::Call(
                                    "String::push_u64".into(),
                                    vec![Expr::Borrow(target_var.clone(), true), Expr::Cast(Box::new(da), "u64".into())],
                                )));
                            }
                        }
                        _ => {
                            if let Some((base, upper)) = spec.radix_args() {
                                prelude.push(Stmt::Expr(Expr::Call(
                                    "String::push_u64_radix".into(),
                                    vec![
                                        Expr::Borrow(target_var.clone(), true),
                                        Expr::Cast(Box::new(da), "u64".into()),
                                        Expr::Integer(format!("{base}u64")),
                                        Expr::Bool(upper),
                                    ],
                                )));
                            } else {
                                prelude.push(Stmt::Expr(Expr::Call(
                                    "String::push_i64".into(),
                                    vec![Expr::Borrow(target_var.clone(), true), Expr::Cast(Box::new(da), "i64".into())],
                                )));
                            }
                        }
                    }
                }
                if let Some(w) = spec.width {
                    let default_align = if base_ty.as_deref().is_some_and(|t| matches!(t, "$str" | "String" | "bool")) { b'<' } else { b'>' };
                    let align = if spec.align == 0 { default_align } else { spec.align };
                    prelude.push(Stmt::Expr(Expr::Call(
                        "String::push_padded".into(),
                        vec![
                            Expr::Borrow(out_var.clone(), true),
                            Expr::Borrow(target_var.clone(), false),
                            Expr::Integer(format!("{w}usize")),
                            Expr::Integer(format!("{align}u8")),
                            Expr::Integer(format!("{}u8", spec.fill)),
                        ],
                    )));
                    prelude.push(Stmt::Expr(Expr::Call(
                        "String::drop".into(),
                        vec![Expr::Borrow(target_var, true)],
                    )));
                }
            }
        }
        Ok(Expr::Name(out_var))
    }

    fn emit_label_propagation(&self, out: &mut Vec<Stmt>) {
        if self.labeled_loops.is_empty() || self.loop_scope_depths.is_empty() {
            return;
        }
        let cur_loop_idx = self.loop_scope_depths.len() - 1;
        let cur_depth = self.loop_scope_depths[cur_loop_idx];
        // Check from innermost enclosing labeled loop outward.
        for (_, brk_var, cont_var, lbl_idx) in self.labeled_loops.iter().rev() {
            if *lbl_idx == cur_loop_idx {
                let mut brk_body = self.emit_drops_from(cur_depth);
                brk_body.push(Stmt::Break);
                out.push(Stmt::If(Expr::Name(brk_var.clone()), brk_body, vec![]));
                let mut cont_body = vec![Stmt::Assign(cont_var.clone(), Expr::Bool(false))];
                cont_body.extend(self.emit_drops_from(cur_depth));
                cont_body.push(Stmt::Continue);
                out.push(Stmt::If(Expr::Name(cont_var.clone()), cont_body, vec![]));
            } else {
                let mut prop_body = self.emit_drops_from(cur_depth);
                prop_body.push(Stmt::Break);
                out.push(Stmt::If(
                    Expr::Logical("||".into(), Box::new(Expr::Name(brk_var.clone())), Box::new(Expr::Name(cont_var.clone()))),
                    prop_body,
                    vec![],
                ));
            }
        }
    }

    fn desugar_stmts(&mut self, stmts: Vec<Stmt>, env: &mut HashMap<String, String>) -> Result<Vec<Stmt>, String> {
        self.drop_scopes.push(Vec::new());
        let (mut out, terminated) = self.desugar_stmts_in_current_scope(stmts, env)?;
        let popped = self.drop_scopes.pop().unwrap_or_default();
        if !terminated {
            for (var, ty) in popped.into_iter().rev() {
                if !self.moved_vars.contains(&var) {
                    out.push(Stmt::Expr(Expr::Call(
                        format!("{ty}::drop"),
                        vec![Expr::Borrow(var, true)],
                    )));
                }
            }
        }
        Ok(out)
    }

    fn desugar_stmts_in_current_scope(&mut self, stmts: Vec<Stmt>, env: &mut HashMap<String, String>) -> Result<(Vec<Stmt>, bool), String> {
        let mut out = Vec::with_capacity(stmts.len());
        let mut terminated = false;
        for stmt in stmts {
            let is_let_mut = matches!(&stmt, Stmt::LetMut(..));
            match stmt {
                Stmt::Let(name, ty, expr) | Stmt::LetMut(name, ty, expr) => {
                    let mut is_mut = is_let_mut;
                    let inferred = self.expr_type(&expr, env);
                    if let Some(ref ann) = ty {
                        if self.is_enum(ann) {
                            if inferred.as_deref() != Some(ann.as_str()) {
                                return Err(format!("expected enum '{ann}' in let '{name}'"));
                            }
                        } else if let Some(ref inf) = inferred {
                            if self.is_enum(inf) && ann != inf {
                                return Err(format!("enum '{inf}' cannot be assigned to type '{ann}' without cast"));
                            }
                        }
                    }
                    let effective_ty = ty.clone().or(inferred);
                    let mut pre = Vec::new();
                    let de = self.desugar_expr(expr, env, &mut pre)?;
                    self.mark_moved_by_value(&de);
                    out.extend(pre);
                    if let Some(ref et) = effective_ty {
                        env.insert(name.clone(), et.clone());
                        if self.droppable.contains(et) {
                            is_mut = true;
                            self.drop_scopes.last_mut().unwrap().push((name.clone(), et.clone()));
                        }
                    } else {
                        env.remove(&name);
                    }
                    let rty = ty.map(|t| self.rewrite_type(&t));
                    out.push(if is_mut { Stmt::LetMut(name, rty, de) } else { Stmt::Let(name, rty, de) });
                }
                Stmt::Assign(name, expr) => {
                    let inferred = self.expr_type(&expr, env);
                    if let Some(var_ty) = env.get(&name) {
                        if self.is_enum(var_ty) && inferred.as_deref() != Some(var_ty.as_str()) {
                            return Err(format!("expected enum '{var_ty}' in assignment to '{name}'"));
                        }
                    }
                    let mut pre = Vec::new();
                    let de = self.desugar_expr(expr, env, &mut pre)?;
                    out.extend(pre);
                    out.push(Stmt::Assign(name, de));
                }
                Stmt::DerefAssign(n, e) => {
                    let mut pre = Vec::new();
                    let de = self.desugar_expr(e, env, &mut pre)?;
                    out.extend(pre);
                    out.push(Stmt::DerefAssign(n, de));
                }
                Stmt::FieldAssign(n, f, e) => {
                    let mut pre = Vec::new();
                    let de = self.desugar_expr(e, env, &mut pre)?;
                    out.extend(pre);
                    out.push(Stmt::FieldAssign(n, f, de));
                }
                Stmt::IndexAssign(n, idx, e) => {
                    let mut pre = Vec::new();
                    let mut di = Vec::with_capacity(idx.len());
                    for x in idx { di.push(self.desugar_expr(x, env, &mut pre)?); }
                    let de = self.desugar_expr(e, env, &mut pre)?;
                    self.mark_moved_by_value(&de);
                    out.extend(pre);
                    if di.len() == 1 {
                        if let Some(ty) = env.get(&n).cloned() {
                            let base = Self::strip_ref_box(&ty);
                            if base.starts_with("Vec__") {
                                let recv = if ty.starts_with("&mut ") {
                                    Expr::Name(n)
                                } else if ty.starts_with('&') {
                                    return Err("cannot mutate Vec through shared reference".into());
                                } else {
                                    Expr::Borrow(n, true)
                                };
                                let idx_expr = Expr::Cast(Box::new(di.remove(0)), "usize".into());
                                out.push(Stmt::Expr(Expr::Call(format!("{base}::set"), vec![recv, idx_expr, de])));
                                continue;
                            }
                        }
                    }
                    out.push(Stmt::IndexAssign(n, di, de));
                }
                Stmt::Compound(p, op, e) => {
                    let mut pre = Vec::new();
                    let dp = self.desugar_expr(p, env, &mut pre)?;
                    let de = self.desugar_expr(e, env, &mut pre)?;
                    out.extend(pre);
                    out.push(Stmt::Compound(dp, op, de));
                }
                Stmt::While(c, body) => {
                    let mut pre = Vec::new();
                    let dc = self.desugar_expr(c, env, &mut pre)?;
                    if !pre.is_empty() { return Err("match/method temporary in while condition unsupported".into()); }
                    let mut inner = env.clone();
                    self.loop_scope_depths.push(self.drop_scopes.len());
                    let db = self.desugar_stmts(body, &mut inner)?;
                    self.loop_scope_depths.pop();
                    out.push(Stmt::While(dc, db));
                    self.emit_label_propagation(&mut out);
                }
                Stmt::LabeledWhile(lbl, c, body) => {
                    let mut pre = Vec::new();
                    let dc = self.desugar_expr(c, env, &mut pre)?;
                    if !pre.is_empty() { return Err("match/method temporary in while condition unsupported".into()); }
                    let brk_var = self.fresh(&format!("brk_{lbl}"));
                    let cont_var = self.fresh(&format!("cont_{lbl}"));
                    out.push(Stmt::LetMut(brk_var.clone(), Some("bool".into()), Expr::Bool(false)));
                    out.push(Stmt::LetMut(cont_var.clone(), Some("bool".into()), Expr::Bool(false)));
                    let loop_idx = self.loop_scope_depths.len();
                    self.loop_scope_depths.push(self.drop_scopes.len());
                    self.labeled_loops.push((lbl, brk_var, cont_var, loop_idx));
                    let mut inner = env.clone();
                    let db = self.desugar_stmts(body, &mut inner)?;
                    self.labeled_loops.pop();
                    self.loop_scope_depths.pop();
                    out.push(Stmt::While(dc, db));
                    self.emit_label_propagation(&mut out);
                }
                Stmt::ForIn(var, iter, body) => {
                    let ity = self.expr_type(&iter, env)
                        .ok_or_else(|| "cannot infer iterable type in `for .. in ..`".to_string())?;
                    let base = Self::strip_ref_box(&ity).to_string();
                    let mut pre = Vec::new();
                    let di = self.desugar_expr(iter, env, &mut pre)?;
                    out.extend(pre);
                    if base.starts_with("Vec__") || base.starts_with("Slice__") {
                        let elem_ty = self.methods.get(&(base.clone(), "at".into()))
                            .and_then(|m| m.2.clone())
                            .ok_or_else(|| format!("missing element type for '{base}'"))?;
                        let mut block = Vec::new();
                        let (vec_ref, owned_tmp) = match di {
                            Expr::Borrow(vname, _) => (Expr::Borrow(vname, false), None),
                            Expr::Name(vname) if ity.starts_with('&') => (Expr::Name(vname), None),
                            Expr::Name(vname) => (Expr::Borrow(vname, false), None),
                            other => {
                                let t = self.fresh("for_vec");
                                block.push(Stmt::LetMut(t.clone(), None, other));
                                (Expr::Borrow(t.clone(), false), if base.starts_with("Vec__") { Some(t) } else { None })
                            }
                        };
                        let len_var = self.fresh("for_len");
                        let idx_var = self.fresh("for_idx");
                        block.push(Stmt::Let(
                            len_var.clone(),
                            Some("usize".into()),
                            Expr::Call(format!("{base}::len"), vec![vec_ref.clone()]),
                        ));
                        block.push(Stmt::LetMut(idx_var.clone(), Some("usize".into()), Expr::Integer("0usize".into())));
                        let mut loop_body = vec![
                            Stmt::Let(
                                var.clone(),
                                None,
                                Expr::Call(format!("{base}::at"), vec![vec_ref, Expr::Name(idx_var.clone())]),
                            ),
                            Stmt::Assign(
                                idx_var.clone(),
                                Expr::Binary('+', Box::new(Expr::Name(idx_var.clone())), Box::new(Expr::Integer("1usize".into()))),
                            ),
                        ];
                        let mut inner = env.clone();
                        inner.insert(var, elem_ty);
                        self.loop_scope_depths.push(self.drop_scopes.len());
                        loop_body.extend(self.desugar_stmts(body, &mut inner)?);
                        self.loop_scope_depths.pop();
                        block.push(Stmt::While(
                            Expr::Compare("<".into(), Box::new(Expr::Name(idx_var)), Box::new(Expr::Name(len_var))),
                            loop_body,
                        ));
                        if let Some(t) = owned_tmp {
                            block.push(Stmt::Expr(Expr::Call(format!("{base}::drop"), vec![Expr::Borrow(t, true)])));
                        }
                        out.push(Stmt::If(Expr::Bool(true), block, vec![]));
                        self.emit_label_propagation(&mut out);
                    } else if let Some(inner_arr) = base.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                        let Some((elem_ty, len_str)) = inner_arr.rsplit_once(';') else {
                            return Err(format!("unsupported iterable type '{ity}' in `for .. in ..`"));
                        };
                        let mut block = Vec::new();
                        let arr_name = match di {
                            Expr::Name(vname) => vname,
                            Expr::Borrow(vname, _) => vname,
                            other => {
                                let t = self.fresh("for_arr");
                                block.push(Stmt::Let(t.clone(), None, other));
                                t
                            }
                        };
                        let idx_var = self.fresh("for_idx");
                        block.push(Stmt::LetMut(idx_var.clone(), Some("usize".into()), Expr::Integer("0usize".into())));
                        let mut loop_body = vec![
                            Stmt::Let(var.clone(), None, Expr::Index(arr_name, vec![Expr::Name(idx_var.clone())])),
                            Stmt::Assign(
                                idx_var.clone(),
                                Expr::Binary('+', Box::new(Expr::Name(idx_var.clone())), Box::new(Expr::Integer("1usize".into()))),
                            ),
                        ];
                        let mut inner = env.clone();
                        inner.insert(var, elem_ty.to_string());
                        self.loop_scope_depths.push(self.drop_scopes.len());
                        loop_body.extend(self.desugar_stmts(body, &mut inner)?);
                        self.loop_scope_depths.pop();
                        block.push(Stmt::While(
                            Expr::Compare("<".into(), Box::new(Expr::Name(idx_var)), Box::new(Expr::Integer(format!("{len_str}usize")))),
                            loop_body,
                        ));
                        out.push(Stmt::If(Expr::Bool(true), block, vec![]));
                        self.emit_label_propagation(&mut out);
                    } else if let Some((next_fn, SelfMode::MutRef, Some(opt_ty))) = self.methods.get(&(base.clone(), "next".into())).cloned() {
                        if opt_ty.starts_with("Option__") && self.is_enum(&opt_ty) {
                            let item_ty = self.enums[&opt_ty].variants[0].fields[0].1.clone();
                            let mut block = Vec::new();
                            let it_var = self.fresh("iter");
                            block.push(Stmt::LetMut(it_var.clone(), None, di));
                            let opt_var = self.fresh("iter_opt");
                            let mut loop_body = vec![
                                Stmt::Let(opt_var.clone(), None, Expr::Call(next_fn, vec![Expr::Borrow(it_var.clone(), true)])),
                                Stmt::If(
                                    Expr::Compare("!=".into(), Box::new(Expr::Field(opt_var.clone(), "__tag".into())), Box::new(Expr::Integer("0i32".into()))),
                                    vec![Stmt::Break],
                                    vec![],
                                ),
                                Stmt::Let(var.clone(), None, Expr::Field(opt_var, "v0_0".into())),
                            ];
                            let mut inner = env.clone();
                            inner.insert(var, item_ty);
                            self.loop_scope_depths.push(self.drop_scopes.len());
                            loop_body.extend(self.desugar_stmts(body, &mut inner)?);
                            self.loop_scope_depths.pop();
                            block.push(Stmt::While(Expr::Bool(true), loop_body));
                            if self.droppable.contains(&base) {
                                block.push(Stmt::Expr(Expr::Call(format!("{base}::drop"), vec![Expr::Borrow(it_var, true)])));
                            }
                            out.push(Stmt::If(Expr::Bool(true), block, vec![]));
                            self.emit_label_propagation(&mut out);
                        } else {
                            return Err(format!("iterator '{base}::next' must return Option<T>, found '{opt_ty}'"));
                        }
                    } else {
                        return Err(format!("cannot iterate over type '{ity}' in `for .. in ..` (supported: ranges, Vec<T>, arrays, Iterator)"));
                    }
                }
                Stmt::If(c, yes, no) => {
                    let mut pre = Vec::new();
                    let dc = self.desugar_expr(c, env, &mut pre)?;
                    out.extend(pre);
                    let mut yenv = env.clone();
                    let dy = self.desugar_stmts(yes, &mut yenv)?;
                    let mut nenv = env.clone();
                    let dn = self.desugar_stmts(no, &mut nenv)?;
                    out.push(Stmt::If(dc, dy, dn));
                }
                Stmt::Match(scrut, arms) => {
                    let scrut_ty = self.expr_type(&scrut, env);
                    let arm_pats: Vec<&[MatchPat]> = arms.iter().map(|(p, _)| p.as_slice()).collect();
                    let scrut_enum = self.check_exhaustiveness(&arm_pats, scrut_ty.as_deref())?;
                    let scrut_is_ref_name = matches!(&scrut, Expr::Name(_))
                        && scrut_ty.as_deref().is_some_and(|t| t.starts_with('&') && t != "&str" && t != "&'static str");
                    let (scrut_var, mut block) = if scrut_is_ref_name {
                        let Expr::Name(n) = scrut else { unreachable!() };
                        (n, Vec::new())
                    } else {
                        let mut pre = Vec::new();
                        let ds = self.desugar_expr(scrut, env, &mut pre)?;
                        out.extend(pre);
                        let var = self.fresh("match");
                        (var.clone(), vec![Stmt::Let(var, None, ds)])
                    };
                    let mut lowered_arms = Vec::with_capacity(arms.len());
                    let mut cond_env = env.clone();
                    if let Some(ref st) = scrut_ty {
                        cond_env.insert(scrut_var.clone(), st.clone());
                    }
                    for (pats, body) in arms {
                        let (cond, bindings, guard) = self.combine_pats(&scrut_var, &pats, scrut_enum.as_deref(), scrut_ty.as_deref())?;
                        let mut cpre = Vec::new();
                        let cond = match cond {
                            Some(c) if scrut_enum.is_none() => Some(self.desugar_expr(c, &cond_env, &mut cpre)?),
                            other => other,
                        };
                        let cond = match (cond, guard) {
                            (c, None) => c,
                            (None, Some(g)) => Some(self.desugar_expr(g, &cond_env, &mut cpre)?),
                            (Some(c), Some(g)) => {
                                let dg = self.desugar_expr(g, &cond_env, &mut cpre)?;
                                Some(Expr::Logical("&&".into(), Box::new(c), Box::new(dg)))
                            }
                        };
                        block.extend(cpre);
                        let mut aenv = env.clone();
                        let mut arm_stmts = Vec::with_capacity(bindings.len() + body.len());
                        for (bname, rec_field, fty) in bindings {
                            let is_drop = self.droppable.contains(&fty);
                            aenv.insert(bname.clone(), fty);
                            let rhs = if rec_field.is_empty() {
                                Expr::Name(scrut_var.clone())
                            } else {
                                Expr::Field(scrut_var.clone(), rec_field)
                            };
                            arm_stmts.push(if is_drop {
                                Stmt::LetMut(bname, None, rhs)
                            } else {
                                Stmt::Let(bname, None, rhs)
                            });
                        }
                        arm_stmts.extend(self.desugar_stmts(body, &mut aenv)?);
                        lowered_arms.push((cond, arm_stmts));
                    }
                    let mut acc: Vec<Stmt> = lowered_arms.pop().unwrap().1;
                    for (cond, body) in lowered_arms.into_iter().rev() {
                        acc = match cond {
                            None => body,
                            Some(c) => vec![Stmt::If(c, body, acc)],
                        };
                    }
                    block.extend(acc);
                    out.push(Stmt::If(Expr::Bool(true), block, vec![]));
                }
                Stmt::Print { stderr, newline, format, args } => {
                    let mut pre = Vec::new();
                    let mut post = Vec::new();
                    let mut dargs = Vec::with_capacity(args.len());
                    // Parse format placeholders to distinguish `{}` / `{:?}` from extended specifiers.
                    let mut is_debug: Vec<bool> = Vec::new();
                    let mut has_extended = false;
                    let mut fmt_parts: Vec<String> = vec![String::new()];
                    let fbytes = format.as_bytes();
                    let mut fk = 0;
                    while fk < fbytes.len() {
                        if fbytes[fk] == b'{' {
                            if fbytes.get(fk + 1) == Some(&b'{') { fmt_parts.last_mut().unwrap().push_str("{{"); fk += 2; }
                            else if fbytes.get(fk + 1) == Some(&b'}') { is_debug.push(false); fmt_parts.push(String::new()); fk += 2; }
                            else if fbytes.get(fk + 1..fk + 4) == Some(b":?}") { is_debug.push(true); fmt_parts.push(String::new()); fk += 4; }
                            else if fbytes.get(fk + 1) == Some(&b':') {
                                let mut end = fk + 2;
                                while end < fbytes.len() && fbytes[end] != b'}' { end += 1; }
                                if end >= fbytes.len() { return Err("unclosed format specifier in print macro".into()); }
                                let sp = parse_format_spec(&format[fk + 2..end])?;
                                if !sp.is_plain() { has_extended = true; }
                                is_debug.push(sp.debug);
                                fmt_parts.push(String::new());
                                fk = end + 1;
                            }
                            else { return Err("unsupported format specifier in print macro (use '{}', '{:?}', or '{{')".into()); }
                        } else if fbytes[fk] == b'}' {
                            if fbytes.get(fk + 1) == Some(&b'}') { fmt_parts.last_mut().unwrap().push_str("}}"); fk += 2; }
                            else { return Err("unmatched '}' in print macro format string".into()); }
                        } else {
                            let ch = format[fk..].chars().next().unwrap();
                            fmt_parts.last_mut().unwrap().push(ch);
                            fk += ch.len_utf8();
                        }
                    }
                    if has_extended {
                        let s_expr = self.desugar_format(format, args, env, &mut pre)?;
                        let tmp = self.fresh("pfmt");
                        pre.push(Stmt::LetMut(tmp.clone(), None, s_expr));
                        dargs.push(Expr::Call(
                            "$str_slice".into(),
                            vec![Expr::Field(tmp.clone(), "ptr".into()), Expr::Field(tmp.clone(), "len".into())],
                        ));
                        post.push(Stmt::Expr(Expr::Call("String::drop".into(), vec![Expr::Borrow(tmp, true)])));
                        out.extend(pre);
                        out.push(Stmt::Print { stderr, newline, format: "{}".into(), args: dargs });
                        out.extend(post);
                        continue;
                    }
                    let mut rebuilt_fmt = fmt_parts[0].clone();
                    for (idx, a) in args.into_iter().enumerate() {
                        let dbg = is_debug.get(idx).copied().unwrap_or(false);
                        if matches!(a, Expr::StringLit(_)) {
                            if dbg { rebuilt_fmt.push_str("\"{}\""); } else { rebuilt_fmt.push_str("{}"); }
                            dargs.push(a);
                        } else {
                            let aty = self.expr_type(&a, env);
                            let base_ty = aty.as_deref().map(Self::strip_ref_box).map(str::to_owned);
                            let da = self.desugar_expr(a, env, &mut pre)?;
                            let fmt_method = if dbg { "debug_str" } else { "fmt_str" };
                            if let Some(ref bty) = base_ty {
                                if let Some((fmt_fn, _, _)) = self.methods.get(&(bty.clone(), fmt_method.into())).cloned() {
                                    self.uses_str.set(true);
                                    let aref = match da {
                                        Expr::Name(v) if aty.as_deref().is_some_and(|t| t.starts_with('&')) => Expr::Name(v),
                                        Expr::Name(v) => Expr::Borrow(v, false),
                                        other => {
                                            let t = self.fresh("dbg_v");
                                            pre.push(Stmt::Let(t.clone(), None, other));
                                            Expr::Borrow(t, false)
                                        }
                                    };
                                    let ds_var = self.fresh("dbg_s");
                                    pre.push(Stmt::LetMut(ds_var.clone(), None, Expr::Call(fmt_fn, vec![aref])));
                                    dargs.push(Expr::Call(
                                        "$str_slice".into(),
                                        vec![Expr::Field(ds_var.clone(), "ptr".into()), Expr::Field(ds_var.clone(), "len".into())],
                                    ));
                                    post.push(Stmt::Expr(Expr::Call("String::drop".into(), vec![Expr::Borrow(ds_var, true)])));
                                    rebuilt_fmt.push_str("{}");
                                    if let Some(tail) = fmt_parts.get(idx + 1) { rebuilt_fmt.push_str(tail); }
                                    continue;
                                }
                            }
                            if matches!(base_ty.as_deref(), Some("$str") | Some("String")) {
                                self.uses_str.set(true);
                                if dbg { rebuilt_fmt.push_str("\"{}\""); } else { rebuilt_fmt.push_str("{}"); }
                                let slice_expr = match da {
                                    Expr::Name(v) => Expr::Call(
                                        "$str_slice".into(),
                                        vec![Expr::Field(v.clone(), "ptr".into()), Expr::Field(v, "len".into())],
                                    ),
                                    Expr::Field(root, path) => Expr::Call(
                                        "$str_slice".into(),
                                        vec![
                                            Expr::Field(root.clone(), format!("{path}.ptr")),
                                            Expr::Field(root, format!("{path}.len")),
                                        ],
                                    ),
                                    other => {
                                        let tmp = self.fresh("str_arg");
                                        pre.push(Stmt::Let(tmp.clone(), None, other));
                                        Expr::Call(
                                            "$str_slice".into(),
                                            vec![Expr::Field(tmp.clone(), "ptr".into()), Expr::Field(tmp, "len".into())],
                                        )
                                    }
                                };
                                dargs.push(slice_expr);
                            } else {
                                rebuilt_fmt.push_str("{}");
                                dargs.push(da);
                            }
                        }
                        if let Some(tail) = fmt_parts.get(idx + 1) { rebuilt_fmt.push_str(tail); }
                    }
                    // If args.len() < is_debug.len(), append remaining parts so IR reports mismatch cleanly.
                    for rem in fmt_parts.iter().skip(dargs.len() + 1) {
                        rebuilt_fmt.push_str("{}");
                        rebuilt_fmt.push_str(rem);
                    }
                    out.extend(pre);
                    out.push(Stmt::Print { stderr, newline, format: rebuilt_fmt, args: dargs });
                    out.extend(post);
                }
                Stmt::Return(Some(e)) => {
                    let mut pre = Vec::new();
                    let de = self.desugar_expr(e, env, &mut pre)?;
                    self.mark_moved_by_value(&de);
                    out.extend(pre);
                    let drops = self.emit_drops_from(0);
                    if drops.is_empty() {
                        out.push(Stmt::Return(Some(de)));
                    } else if matches!(de, Expr::Name(_) | Expr::Integer(_) | Expr::Bool(_)) {
                        out.extend(drops);
                        out.push(Stmt::Return(Some(de)));
                    } else {
                        let rv = self.fresh("ret");
                        out.push(Stmt::Let(rv.clone(), None, de));
                        out.extend(drops);
                        out.push(Stmt::Return(Some(Expr::Name(rv))));
                    }
                    terminated = true;
                }
                Stmt::Return(None) => {
                    out.extend(self.emit_drops_from(0));
                    out.push(Stmt::Return(None));
                    terminated = true;
                }
                Stmt::Break => {
                    if let Some(&depth) = self.loop_scope_depths.last() {
                        out.extend(self.emit_drops_from(depth));
                    }
                    out.push(Stmt::Break);
                    terminated = true;
                }
                Stmt::Continue => {
                    if let Some(&depth) = self.loop_scope_depths.last() {
                        out.extend(self.emit_drops_from(depth));
                    }
                    out.push(Stmt::Continue);
                    terminated = true;
                }
                Stmt::BreakLabel(lbl) => {
                    let found = self.labeled_loops.iter().rev().find(|(l, _, _, _)| l == &lbl).cloned()
                        .ok_or_else(|| format!("undeclared loop label '{lbl}"))?;
                    let cur_idx = self.loop_scope_depths.len().saturating_sub(1);
                    if let Some(&depth) = self.loop_scope_depths.last() {
                        out.extend(self.emit_drops_from(depth));
                    }
                    if found.3 == cur_idx {
                        out.push(Stmt::Break);
                    } else {
                        out.push(Stmt::Assign(found.1, Expr::Bool(true)));
                        out.push(Stmt::Break);
                    }
                    terminated = true;
                }
                Stmt::ContinueLabel(lbl) => {
                    let found = self.labeled_loops.iter().rev().find(|(l, _, _, _)| l == &lbl).cloned()
                        .ok_or_else(|| format!("undeclared loop label '{lbl}"))?;
                    let cur_idx = self.loop_scope_depths.len().saturating_sub(1);
                    if let Some(&depth) = self.loop_scope_depths.last() {
                        out.extend(self.emit_drops_from(depth));
                    }
                    if found.3 == cur_idx {
                        out.push(Stmt::Continue);
                    } else {
                        out.push(Stmt::Assign(found.2, Expr::Bool(true)));
                        out.push(Stmt::Break);
                    }
                    terminated = true;
                }
                Stmt::Expr(e) => {
                    let mut pre = Vec::new();
                    let de = self.desugar_expr(e, env, &mut pre)?;
                    self.mark_moved_by_value(&de);
                    out.extend(pre);
                    out.push(Stmt::Expr(de));
                }
            }
        }
        Ok((out, terminated))
    }
}

fn substitute_match_bindings(e: Expr, scrut_var: &str, map: &HashMap<String, String>) -> Expr {
    match e {
        Expr::Name(n) => {
            if let Some(field) = map.get(&n) {
                if field.is_empty() {
                    Expr::Name(scrut_var.to_owned())
                } else {
                    Expr::Field(scrut_var.to_owned(), field.clone())
                }
            } else {
                Expr::Name(n)
            }
        }
        Expr::Field(n, sub) => {
            if let Some(field) = map.get(&n) {
                if field.is_empty() {
                    Expr::Field(scrut_var.to_owned(), sub)
                } else {
                    Expr::Field(scrut_var.to_owned(), format!("{field}.{sub}"))
                }
            } else {
                Expr::Field(n, sub)
            }
        }
        Expr::Neg(a) => Expr::Neg(Box::new(substitute_match_bindings(*a, scrut_var, map))),
        Expr::Not(a) => Expr::Not(Box::new(substitute_match_bindings(*a, scrut_var, map))),
        Expr::Cast(a, t) => Expr::Cast(Box::new(substitute_match_bindings(*a, scrut_var, map)), t),
        Expr::BorrowTemp(a, m) => Expr::BorrowTemp(Box::new(substitute_match_bindings(*a, scrut_var, map)), m),
        Expr::Repeat(a, n) => Expr::Repeat(Box::new(substitute_match_bindings(*a, scrut_var, map)), n),
        Expr::Binary(op, a, b) => Expr::Binary(
            op,
            Box::new(substitute_match_bindings(*a, scrut_var, map)),
            Box::new(substitute_match_bindings(*b, scrut_var, map)),
        ),
        Expr::Compare(op, a, b) => Expr::Compare(
            op,
            Box::new(substitute_match_bindings(*a, scrut_var, map)),
            Box::new(substitute_match_bindings(*b, scrut_var, map)),
        ),
        Expr::Logical(op, a, b) => Expr::Logical(
            op,
            Box::new(substitute_match_bindings(*a, scrut_var, map)),
            Box::new(substitute_match_bindings(*b, scrut_var, map)),
        ),
        Expr::If(c, a, b) => Expr::If(
            Box::new(substitute_match_bindings(*c, scrut_var, map)),
            Box::new(substitute_match_bindings(*a, scrut_var, map)),
            Box::new(substitute_match_bindings(*b, scrut_var, map)),
        ),
        Expr::Call(n, args) => Expr::Call(
            n,
            args.into_iter().map(|a| substitute_match_bindings(a, scrut_var, map)).collect(),
        ),
        Expr::MethodCall(r, m, args) => Expr::MethodCall(
            Box::new(substitute_match_bindings(*r, scrut_var, map)),
            m,
            args.into_iter().map(|a| substitute_match_bindings(a, scrut_var, map)).collect(),
        ),
        Expr::Record(n, fields) => Expr::Record(
            n,
            fields.into_iter().map(|(f, v)| (f, substitute_match_bindings(v, scrut_var, map))).collect(),
        ),
        Expr::Array(items) => Expr::Array(
            items.into_iter().map(|a| substitute_match_bindings(a, scrut_var, map)).collect(),
        ),
        Expr::Index(n, idx) => Expr::Index(
            n,
            idx.into_iter().map(|a| substitute_match_bindings(a, scrut_var, map)).collect(),
        ),
        Expr::Match(s, arms) => {
            let ns = Box::new(substitute_match_bindings(*s, scrut_var, map));
            let narms = arms.into_iter().map(|(pats, body)| {
                let mut inner = map.clone();
                fn remove_pat_names(p: &MatchPat, inner: &mut HashMap<String, String>) {
                    match p {
                        MatchPat::Bind(name) => { inner.remove(name); }
                        MatchPat::Enum(_, _, bs) | MatchPat::Struct(_, bs, _) => {
                            for (_, b) in bs { if let Some(name) = b { inner.remove(name); } }
                        }
                        MatchPat::Guard(sub, _) => remove_pat_names(sub, inner),
                        _ => {}
                    }
                }
                for p in &pats { remove_pat_names(p, &mut inner); }
                let nb = if inner.is_empty() { body } else { substitute_match_bindings(body, scrut_var, &inner) };
                (pats, nb)
            }).collect();
            Expr::Match(ns, narms)
        }
        other => other,
    }
}

pub fn desugar(program: &mut Program) -> Result<(), String> {
    let mut enums: HashMap<String, EnumInfo> = HashMap::new();
    let existing_records: HashSet<String> = program.records.iter().map(|r| r.name.clone()).collect();
    for EnumDef { name, variants, .. } in &program.enums {
        if existing_records.contains(name) {
            return Err(format!("enum '{name}' conflicts with struct of the same name"));
        }
        let has_data = variants.iter().any(|v| !v.fields.is_empty());
        let record_name = format!("$enum_{name}");
        let mut field_map = HashMap::new();
        let mut payload_fields = Vec::new();
        if has_data {
            for (v_idx, v) in variants.iter().enumerate() {
                for (fname, fty) in &v.fields {
                    let rec_field = format!("v{v_idx}_{fname}");
                    field_map.insert((v_idx, fname.clone()), rec_field.clone());
                    payload_fields.push((rec_field, fty.clone()));
                }
            }
        }
        let info = EnumInfo { variants: variants.clone(), has_data, record_name, field_map, payload_fields };
        if enums.insert(name.clone(), info).is_some() {
            return Err(format!("duplicate enum '{name}'"));
        }
    }

    let mut methods = HashMap::new();
    let mut fn_returns = HashMap::new();
    for f in &program.functions {
        fn_returns.insert(f.name.clone(), f.result.clone());
        if let Some((target, method)) = f.name.rsplit_once("::") {
            if let Some((pname, pty)) = f.params.first() {
                if pname == "self" {
                    let mode = if pty.starts_with("&mut ") {
                        SelfMode::MutRef
                    } else if pty.starts_with('&') {
                        SelfMode::Ref
                    } else {
                        SelfMode::Value
                    };
                    methods.insert(
                        (target.to_string(), method.to_string()),
                        (f.name.clone(), mode, f.result.clone()),
                    );
                }
            }
        }
    }
    let mut const_types = HashMap::new();
    for (name, ty, _) in &program.constants {
        const_types.insert(name.clone(), ty.clone());
    }

    // Register built-in `$str` methods so `s.len()`, `s.is_empty()`, `s.as_ptr()` resolve cleanly.
    methods.insert(("$str".into(), "len".into()), ("$str::len".into(), SelfMode::Ref, Some("usize".into())));
    methods.insert(("$str".into(), "is_empty".into()), ("$str::is_empty".into(), SelfMode::Ref, Some("bool".into())));
    methods.insert(("$str".into(), "as_ptr".into()), ("$str::as_ptr".into(), SelfMode::Ref, Some("usize".into())));
    fn_returns.insert("$str::len".into(), Some("usize".into()));
    fn_returns.insert("$str::is_empty".into(), Some("bool".into()));
    fn_returns.insert("$str::as_ptr".into(), Some("usize".into()));
    let has_string = program.records.iter().any(|r| r.name == "String");
    if has_string {
        methods.insert(("String".into(), "as_str".into()), ("String::as_str".into(), SelfMode::Ref, Some("$str".into())));
        fn_returns.insert("String::as_str".into(), Some("$str".into()));
    }

    let mut droppable = HashSet::new();
    for ((target, mname), (_, mode, _)) in &methods {
        if mname == "drop" && *mode == SelfMode::MutRef {
            droppable.insert(target.clone());
        }
    }

    let mut ctx = DesugarCtx {
        enums,
        record_fields: HashMap::new(),
        methods,
        fn_returns,
        const_types,
        droppable,
        current_return_type: None,
        drop_scopes: Vec::new(),
        loop_scope_depths: Vec::new(),
        labeled_loops: Vec::new(),
        moved_vars: HashSet::new(),
        counter: 0,
        uses_str: Cell::new(false),
    };
    ctx.record_fields.insert(
        "$str".into(),
        vec![("ptr".into(), "usize".into()), ("len".into(), "usize".into())],
    );

    // Synthesize `$enum_<Name>` records for every data-carrying enum and populate `record_fields`.
    let mut synth_records = Vec::new();
    for info in ctx.enums.values() {
        if info.has_data {
            let mut fields = vec![("__tag".into(), "i32".into())];
            for (rf, fty) in &info.payload_fields {
                fields.push((rf.clone(), ctx.rewrite_type(fty)));
            }
            ctx.record_fields.insert(info.record_name.clone(), fields.clone());
            synth_records.push(Record {
                name: info.record_name.clone(),
                type_params: vec![],
                fields,
                repr: RecordRepr::Rust,
                derives: vec![],
            });
        }
    }
    for r in &mut program.records {
        for (_, fty) in &mut r.fields {
            *fty = ctx.rewrite_type(fty);
        }
        ctx.record_fields.insert(r.name.clone(), r.fields.clone());
    }
    program.records.extend(synth_records);

    // Rewrite constants/statics.
    for (_, ty, expr) in &mut program.constants {
        let mut pre = Vec::new();
        let taken = std::mem::replace(expr, Expr::Bool(false));
        *expr = ctx.desugar_expr(taken, &HashMap::new(), &mut pre)?;
        if !pre.is_empty() { return Err("constant initializer cannot contain match/method temporaries".into()); }
        *ty = ctx.rewrite_type(ty);
    }

    // Desugar every function body and rewrite enum parameter/return types.
    for f in &mut program.functions {
        ctx.current_return_type = f.result.clone();
        ctx.drop_scopes.clear();
        ctx.loop_scope_depths.clear();
        ctx.moved_vars.clear();
        let mut env: HashMap<String, String> = f.params.iter().cloned().collect();
        let stmts = std::mem::take(&mut f.statements);
        let tail = f.tail.take();
        // Keep root scope alive across the tail expression so droppable locals are dropped AFTER evaluating tail.
        ctx.drop_scopes.push(Vec::new());
        let mut new_stmts = Vec::new();
        let mut terminated = false;
        for stmt in stmts {
            // Desugar each top-level statement in the root drop frame.
            let is_let_mut = matches!(&stmt, Stmt::LetMut(..));
            match stmt {
                Stmt::Let(name, ty, expr) | Stmt::LetMut(name, ty, expr) => {
                    let mut is_mut = is_let_mut;
                    let inferred = ctx.expr_type(&expr, &env);
                    if let Some(ref ann) = ty {
                        if ctx.is_enum(ann) {
                            if inferred.as_deref() != Some(ann.as_str()) {
                                return Err(format!("expected enum '{ann}' in let '{name}'"));
                            }
                        } else if let Some(ref inf) = inferred {
                            if ctx.is_enum(inf) && ann != inf {
                                return Err(format!("enum '{inf}' cannot be assigned to type '{ann}' without cast"));
                            }
                        }
                    }
                    let effective_ty = ty.clone().or(inferred);
                    let mut pre = Vec::new();
                    let de = ctx.desugar_expr(expr, &env, &mut pre)?;
                    ctx.mark_moved_by_value(&de);
                    new_stmts.extend(pre);
                    if let Some(ref et) = effective_ty {
                        env.insert(name.clone(), et.clone());
                        if ctx.droppable.contains(et) {
                            is_mut = true;
                            ctx.drop_scopes.last_mut().unwrap().push((name.clone(), et.clone()));
                        }
                    } else {
                        env.remove(&name);
                    }
                    let rty = ty.map(|t| ctx.rewrite_type(&t));
                    new_stmts.push(if is_mut { Stmt::LetMut(name, rty, de) } else { Stmt::Let(name, rty, de) });
                }
                other => {
                    if matches!(other, Stmt::Return(..)) { terminated = true; }
                    let mut nested = ctx.desugar_stmts(vec![other], &mut env)?;
                    new_stmts.append(&mut nested);
                }
            }
        }
        if let Some(t) = tail {
            let mut pre = Vec::new();
            let dtail = ctx.desugar_expr(t, &env, &mut pre)?;
            ctx.mark_moved_by_value(&dtail);
            new_stmts.extend(pre);
            let root_drops = if terminated { vec![] } else { ctx.emit_drops_from(0) };
            ctx.drop_scopes.pop();
            if root_drops.is_empty() {
                f.tail = Some(dtail);
            } else if matches!(dtail, Expr::Name(_) | Expr::Integer(_) | Expr::Bool(_)) {
                new_stmts.extend(root_drops);
                f.tail = Some(dtail);
            } else {
                let rv = ctx.fresh("ret");
                new_stmts.push(Stmt::Let(rv.clone(), None, dtail));
                new_stmts.extend(root_drops);
                f.tail = Some(Expr::Name(rv));
            }
        } else {
            let ended_with_loop = matches!(new_stmts.last(), Some(Stmt::While(Expr::Bool(true), _)));
            let root_drops = if terminated { vec![] } else { ctx.emit_drops_from(0) };
            ctx.drop_scopes.pop();
            new_stmts.extend(root_drops);
            if !terminated && ended_with_loop {
                if let Some(ref rt) = f.result {
                    if rt != "()" {
                        let zd = ctx.zero_default(rt, 0)?;
                        new_stmts.push(Stmt::Return(Some(zd)));
                    }
                }
            }
        }
        f.statements = new_stmts;
        for (idx, (_, pty)) in f.params.iter_mut().enumerate() {
            if pty == "&str" || pty == "&'static str" {
                if let Some(slot) = f.param_lifetimes.get_mut(idx) {
                    *slot = None;
                }
            }
            *pty = ctx.rewrite_type(pty);
        }
        if let Some(ref mut ret) = f.result {
            if ret == "&str" || ret == "&'static str" {
                f.result_lifetime = None;
            }
            *ret = ctx.rewrite_type(ret);
        }
    }
    if has_string {
        ctx.uses_str.set(true);
        program.functions.push(Function {
            name: "String::as_str".into(),
            source_line: 0,
            is_test: false,
            test_ignore: false,
            test_should_panic: false,
            is_extern_c: false,
            is_async: false,
            type_params: vec![],
            lifetime_bounds: vec![],
            param_lifetimes: vec![None],
            result_lifetime: None,
            params: vec![("self".into(), "&String".into())],
            result: Some("$str".into()),
            statements: vec![],
            tail: Some(Expr::Record(
                "$str".into(),
                vec![
                    ("ptr".into(), Expr::Field("self".into(), "ptr".into())),
                    ("len".into(), Expr::Field("self".into(), "len".into())),
                ],
            )),
        });
    }
    if ctx.uses_str.get() {
        program.records.push(Record {
            name: "$str".into(),
            type_params: vec![],
            fields: vec![("ptr".into(), "usize".into()), ("len".into(), "usize".into())],
            repr: RecordRepr::Rust,
            derives: vec![],
        });
        program.functions.push(Function {
            name: "$str::len".into(),
            source_line: 0,
            is_test: false,
            test_ignore: false,
            test_should_panic: false,
            is_extern_c: false,
            is_async: false,
            type_params: vec![],
            lifetime_bounds: vec![],
            param_lifetimes: vec![None],
            result_lifetime: None,
            params: vec![("self".into(), "&$str".into())],
            result: Some("usize".into()),
            statements: vec![],
            tail: Some(Expr::Field("self".into(), "len".into())),
        });
        program.functions.push(Function {
            name: "$str::is_empty".into(),
            source_line: 0,
            is_test: false,
            test_ignore: false,
            test_should_panic: false,
            is_extern_c: false,
            is_async: false,
            type_params: vec![],
            lifetime_bounds: vec![],
            param_lifetimes: vec![None],
            result_lifetime: None,
            params: vec![("self".into(), "&$str".into())],
            result: Some("bool".into()),
            statements: vec![],
            tail: Some(Expr::Compare(
                "==".into(),
                Box::new(Expr::Field("self".into(), "len".into())),
                Box::new(Expr::Integer("0usize".into())),
            )),
        });
        program.functions.push(Function {
            name: "$str::as_ptr".into(),
            source_line: 0,
            is_test: false,
            test_ignore: false,
            test_should_panic: false,
            is_extern_c: false,
            is_async: false,
            type_params: vec![],
            lifetime_bounds: vec![],
            param_lifetimes: vec![None],
            result_lifetime: None,
            params: vec![("self".into(), "&$str".into())],
            result: Some("usize".into()),
            statements: vec![],
            tail: Some(Expr::Field("self".into(), "ptr".into())),
        });
        program.functions.push(Function {
            name: "$str::eq".into(),
            source_line: 0,
            is_test: false,
            test_ignore: false,
            test_should_panic: false,
            is_extern_c: false,
            is_async: false,
            type_params: vec![],
            lifetime_bounds: vec![],
            param_lifetimes: vec![None, None],
            result_lifetime: None,
            params: vec![("a".into(), "&$str".into()), ("b".into(), "&$str".into())],
            result: Some("bool".into()),
            statements: vec![
                Stmt::If(
                    Expr::Compare("!=".into(), Box::new(Expr::Field("a".into(), "len".into())), Box::new(Expr::Field("b".into(), "len".into()))),
                    vec![Stmt::Return(Some(Expr::Bool(false)))],
                    vec![],
                ),
                Stmt::LetMut("$i".into(), Some("usize".into()), Expr::Integer("0usize".into())),
                Stmt::While(
                    Expr::Compare("<".into(), Box::new(Expr::Name("$i".into())), Box::new(Expr::Field("a".into(), "len".into()))),
                    vec![
                        Stmt::Let(
                            "$ba".into(),
                            Some("u8".into()),
                            Expr::Call("$heap$blitz_load_u8".into(), vec![Expr::Binary('+', Box::new(Expr::Field("a".into(), "ptr".into())), Box::new(Expr::Name("$i".into())))]),
                        ),
                        Stmt::Let(
                            "$bb".into(),
                            Some("u8".into()),
                            Expr::Call("$heap$blitz_load_u8".into(), vec![Expr::Binary('+', Box::new(Expr::Field("b".into(), "ptr".into())), Box::new(Expr::Name("$i".into())))]),
                        ),
                        Stmt::If(
                            Expr::Compare("!=".into(), Box::new(Expr::Name("$ba".into())), Box::new(Expr::Name("$bb".into()))),
                            vec![Stmt::Return(Some(Expr::Bool(false)))],
                            vec![],
                        ),
                        Stmt::Assign("$i".into(), Expr::Binary('+', Box::new(Expr::Name("$i".into())), Box::new(Expr::Integer("1usize".into())))),
                    ],
                ),
            ],
            tail: Some(Expr::Bool(true)),
        });
    }
    program.enums.clear();
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct FormatSpec {
    debug: bool,
    pretty: bool,
    align: u8,
    fill: u8,
    width: Option<usize>,
    precision: Option<usize>,
    radix: Option<char>,
}

impl FormatSpec {
    fn is_plain(&self) -> bool {
        !self.pretty && self.align == 0 && self.width.is_none() && self.precision.is_none() && self.radix.is_none()
    }

    fn radix_args(&self) -> Option<(u64, bool)> {
        match self.radix {
            Some('x') => Some((16, false)),
            Some('X') => Some((16, true)),
            Some('b') => Some((2, false)),
            Some('o') => Some((8, false)),
            _ => None,
        }
    }
}

fn parse_format_spec(raw: &str) -> Result<FormatSpec, String> {
    let mut spec = FormatSpec { fill: b' ', ..Default::default() };
    let mut s = raw;
    if let Some(rest) = s.strip_suffix("#?") {
        spec.debug = true;
        spec.pretty = true;
        s = rest;
    } else if let Some(rest) = s.strip_suffix('?') {
        spec.debug = true;
        s = rest;
    } else if let Some(last) = s.chars().next_back() {
        if matches!(last, 'x' | 'X' | 'b' | 'o') {
            spec.radix = Some(last);
            s = &s[..s.len() - 1];
        }
    }
    if let Some((head, prec_str)) = s.split_once('.') {
        let p = prec_str.parse::<usize>().map_err(|_| format!("unsupported precision in format specifier ':{raw}'"))?;
        spec.precision = Some(p);
        s = head;
    }
    let bytes = s.as_bytes();
    let mut idx = 0usize;
    if bytes.len() >= 2 && matches!(bytes[1], b'<' | b'>' | b'^') {
        spec.fill = bytes[0];
        spec.align = bytes[1];
        idx = 2;
    } else if !bytes.is_empty() && matches!(bytes[0], b'<' | b'>' | b'^') {
        spec.align = bytes[0];
        idx = 1;
    } else if bytes.get(0) == Some(&b'0') && bytes.len() > 1 {
        spec.fill = b'0';
        spec.align = b'>';
        idx = 1;
    }
    if idx < bytes.len() {
        let w = s[idx..].parse::<usize>().map_err(|_| format!("unsupported format specifier ':{raw}'"))?;
        spec.width = Some(w);
    }
    Ok(spec)
}
