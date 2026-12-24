//! Early scalar lowering of packed byte slice parameters. A slice is not a
//! scalarized fixed array: its two slots are the address of packed u8 storage
//! and the full unsigned length. Keep these internal slots out of source scope.
use crate::frontend::{Expr, Function, Stmt};
use std::{cell::Cell, collections::{HashMap, HashSet}};

#[derive(Clone, Copy)]
struct Slice {
    parameter: usize,
    writable: bool,
}

impl Slice {
    fn pointer(self) -> String { format!("$byte_slice_ptr_{}", self.parameter) }
    fn length(self) -> String { format!("$byte_slice_len_{}", self.parameter) }

    fn access(self, index: Expr, value: Option<Expr>) -> Expr {
        let mut args = vec![Expr::Name(self.pointer()), Expr::Name(self.length()), index];
        let operation = if let Some(value) = value {
            // Rust assignment evaluates its RHS before accessing the LHS.
            args.insert(0, value);
            "$heap$blitz_write_byte_slice"
        } else {
            "$heap$blitz_read_byte_slice"
        };
        Expr::Call(operation.into(), args)
    }
}

fn slice_parameter(annotation: &str) -> Option<bool> {
    match annotation {
        "&mut [u8]" => Some(true),
        "&[u8]" => Some(false),
        _ => None,
    }
}

fn source_name(place: &str) -> &str {
    let place = ["$raw$", "$box_deref$", "$unsafe$"].into_iter()
        .find_map(|prefix| place.strip_prefix(prefix)).unwrap_or(place);
    place.split(['.', '[']).next().unwrap_or(place)
}

#[derive(Clone)]
struct ElementBorrow {
    name: String,
    source: String,
    slice: Slice,
    index: String,
}

impl ElementBorrow {
    fn access(&self, value: Option<Expr>) -> Expr {
        self.slice.access(Expr::Name(self.index.clone()), value)
    }
}

struct Context<'a> {
    slices: &'a HashMap<String, Slice>,
    slice_functions: &'a HashSet<String>,
    // Element borrows never materialize as escaped addresses in this subset.
    // Keep the exclusive parent loan active throughout the whole loop body.
    elements: Vec<ElementBorrow>,
    next_loop: &'a Cell<usize>,
}

impl Context<'_> {
    fn element(&self, name: &str) -> Option<&ElementBorrow> {
        self.elements.iter().rev().find(|element| element.name == name)
    }

    fn slice(&self, name: &str) -> Result<Option<Slice>, String> {
        if self.elements.iter().any(|element| element.source == name) {
            return Err(format!("cannot access packed byte slice '{name}' while an iter_mut borrow is active"));
        }
        Ok(self.slices.get(name).copied())
    }

    fn require_scalar_place(&self, name: &str) -> Result<(), String> {
        let root = source_name(name);
        if self.slice(root)?.is_some() {
            return Err(format!("packed byte slice '{name}' is not a scalar or an escaping reference"));
        }
        if self.element(root).is_some() {
            return Err(format!("slice iterator element '{name}' only supports immediate dereference; it cannot escape or be reborrowed"));
        }
        Ok(())
    }

    fn lower_iter(&self, binding: &str, name: &str, mut body: Vec<Stmt>) -> Result<Stmt, String> {
        let slice = self.slice(name)?.ok_or("iter_mut requires a packed byte slice parameter")?;
        if !slice.writable { return Err("iter_mut requires a mutable packed byte slice".into()); }
        if self.slices.contains_key(binding) || self.element(binding).is_some() {
            return Err("shadowing a packed slice or its iterator element is not supported yet".into());
        }
        let site = self.next_loop.get();
        self.next_loop.set(site.checked_add(1).ok_or("too many byte slice loops")?);
        let cursor = format!("$byte_slice_cursor_{site}");
        let element = format!("$byte_slice_element_{site}");
        let mut nested = Context {
            slices: self.slices,
            slice_functions: self.slice_functions,
            elements: self.elements.clone(),
            next_loop: self.next_loop,
        };
        nested.elements.push(ElementBorrow {
            name: binding.into(), source: name.into(), slice, index: element.clone(),
        });
        nested.block(&mut body)?;
        let mut iteration = vec![
            Stmt::Let(element, Some("usize".into()), Expr::Name(cursor.clone())),
            // Advance before executing the body so continue reaches the next
            // element, even under nested if statements or an early continue.
            Stmt::Assign(cursor.clone(), Expr::Binary('+',
                Box::new(Expr::Name(cursor.clone())), Box::new(Expr::Integer("1usize".into())))),
        ];
        iteration.append(&mut body);
        // The existing lexical-block lowering uses a trivially true if arm.
        Ok(Stmt::If(Expr::Bool(true), vec![
            Stmt::LetMut(cursor.clone(), Some("usize".into()), Expr::Integer("0usize".into())),
            Stmt::While(Expr::Compare("<".into(),
                Box::new(Expr::Name(cursor)), Box::new(Expr::Name(slice.length()))), iteration),
        ], vec![]))
    }

    fn expr(&self, expr: &mut Expr) -> Result<(), String> {
        match expr {
            Expr::Call(name, args) => {
                if let Some(local) = name.strip_prefix("$byte_slice_len$") {
                    if !args.is_empty() { return Err(".len() takes no arguments".into()); }
                    let slice = self.slice(local)?
                        .ok_or(".len() currently requires a packed byte slice parameter")?;
                    *expr = Expr::Name(slice.length());
                } else {
                    let callee = name.strip_prefix("$deref_call$").unwrap_or(name);
                    self.require_scalar_place(callee)?;
                    if self.slice_functions.contains(callee) {
                        return Err("passing packed slice arguments between Blitz functions is not supported yet".into());
                    }
                    for arg in args { self.expr(arg)?; }
                }
            }
            Expr::Index(name, indices) => {
                for index in indices.iter_mut() { self.expr(index)?; }
                if let Some(slice) = self.slice(name)? {
                    if indices.len() != 1 { return Err("packed byte slice requires a single usize index".into()); }
                    *expr = slice.access(indices.pop().unwrap(), None);
                } else {
                    self.require_scalar_place(name)?;
                }
            }
            Expr::Deref(name) if self.element(name).is_some() => {
                *expr = self.element(name).unwrap().access(None);
            }
            Expr::Name(name) | Expr::Borrow(name, _) | Expr::Deref(name) |
            Expr::Field(name, _) => self.require_scalar_place(name)?,
            Expr::Binary(_, a, b) | Expr::Compare(_, a, b) | Expr::Logical(_, a, b) => {
                self.expr(a)?;
                self.expr(b)?;
            }
            Expr::If(a, b, c) => {
                self.expr(a)?;
                self.expr(b)?;
                self.expr(c)?;
            }
            Expr::Cast(e, _) | Expr::Neg(e) | Expr::Not(e) | Expr::Repeat(e, _) => self.expr(e)?,
            Expr::Array(values) => {
                for value in values { self.expr(value)?; }
            }
            Expr::Record(_, fields) => {
                for (_, value) in fields { self.expr(value)?; }
            }
            Expr::Integer(_) | Expr::Bool(_) | Expr::WriteLiteral(..) => {}
        }
        Ok(())
    }

    fn block(&self, stmts: &mut [Stmt]) -> Result<(), String> {
        for stmt in stmts {
            match stmt {
                Stmt::ByteSliceIter { binding, name, body } => {
                    *stmt = self.lower_iter(binding, name, std::mem::take(body))?;
                }
                Stmt::DerefAssign(name, value) if self.element(name).is_some() => {
                    self.expr(value)?;
                    let value = std::mem::replace(value, Expr::Bool(false));
                    *stmt = Stmt::Expr(self.element(name).unwrap().access(Some(value)));
                }
                Stmt::IndexAssign(name, indices, value) => {
                    self.expr(value)?;
                    for index in indices.iter_mut() { self.expr(index)?; }
                    if let Some(slice) = self.slice(name)? {
                        if !slice.writable { return Err("cannot write through a shared byte slice".into()); }
                        if indices.len() != 1 { return Err("packed byte slice requires a single usize index".into()); }
                        let value = std::mem::replace(value, Expr::Bool(false));
                        *stmt = Stmt::Expr(slice.access(indices.pop().unwrap(), Some(value)));
                    } else {
                        self.require_scalar_place(name)?;
                    }
                }
                Stmt::Let(name, _, value) | Stmt::LetMut(name, _, value) => {
                    if self.slices.contains_key(name) {
                        return Err("shadowing a packed byte slice parameter is not supported yet".into());
                    }
                    if self.element(name).is_some() {
                        return Err("shadowing a slice iterator element is not supported yet".into());
                    }
                    self.expr(value)?;
                }
                Stmt::Assign(name, value) | Stmt::DerefAssign(name, value) |
                Stmt::FieldAssign(name, _, value) => {
                    self.require_scalar_place(name)?;
                    self.expr(value)?;
                }
                Stmt::Compound(place, _, value) => {
                    if let Expr::Index(name, _) = place {
                        if self.slices.contains_key(name) {
                            return Err("compound byte slice assignments are not supported yet".into());
                        }
                    }
                    self.expr(place)?;
                    self.expr(value)?;
                }
                Stmt::While(cond, body) => {
                    self.expr(cond)?;
                    self.block(body)?;
                }
                Stmt::If(cond, yes, no) => {
                    self.expr(cond)?;
                    self.block(yes)?;
                    self.block(no)?;
                }
                Stmt::Return(Some(value)) | Stmt::Expr(value) => self.expr(value)?,
                Stmt::Return(None) | Stmt::Break | Stmt::Continue => {}
            }
        }
        Ok(())
    }
}

pub(crate) fn lower(functions: &mut [Function]) -> Result<(), String> {
    let slice_functions: HashSet<_> = functions.iter()
        .filter(|f| f.params.iter().any(|(_, t)| slice_parameter(t).is_some()))
        .map(|f| f.name.clone()).collect();
    for f in functions {
        let mut slices = HashMap::new();
        let mut prologue = Vec::new();
        let mut params = Vec::new();
        let mut lifetimes = Vec::new();
        let mut seen = HashSet::new();
        if f.param_lifetimes.len() != f.params.len() {
            return Err("invalid parameter lifetime metadata".into());
        }
        for (i, ((name, annotation), lifetime)) in f.params.iter().zip(&f.param_lifetimes).enumerate() {
            if !seen.insert(name) {
                return Err(format!("function '{}': duplicate parameter '{name}'", f.name));
            }
            if let Some(writable) = slice_parameter(annotation) {
                if f.name == "main" || lifetime.is_some() || f.result.as_deref().is_some_and(|t| t.starts_with('&')) {
                    return Err("packed byte slices are limited to non-main parameters without a reference result or lifetime annotation".into());
                }
                let slice = Slice { parameter: i, writable };
                prologue.push(Stmt::Expr(Expr::Call(
                    "$heap$blitz_check_byte_slice".into(),
                    vec![Expr::Name(slice.pointer()), Expr::Name(slice.length())],
                )));
                params.extend([(slice.pointer(), "usize".into()), (slice.length(), "usize".into())]);
                lifetimes.extend([None, None]);
                slices.insert(name.clone(), slice);
            } else {
                params.push((name.clone(), annotation.clone()));
                lifetimes.push(lifetime.clone());
            }
        }
        let next_loop = Cell::new(0);
        let context = Context { slices: &slices, slice_functions: &slice_functions,
            elements: Vec::new(), next_loop: &next_loop };
        context.block(&mut f.statements)?;
        if let Some(tail) = &mut f.tail { context.expr(tail)?; }
        if !prologue.is_empty() {
            prologue.append(&mut f.statements);
            f.statements = prologue;
            f.params = params;
            f.param_lifetimes = lifetimes;
        }
    }
    Ok(())
}
