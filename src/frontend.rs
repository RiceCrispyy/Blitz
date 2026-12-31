//! Experimental independent frontend for a deliberately small Rust subset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind { Word(String), Integer(String), String(String), Symbol(char), Lifetime(String), Arrow, FatArrow, ColonColon, DotDot, DotDotEq, Compound(char), Compare(String), Logical(String), Eof }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token { pub kind: Kind, pub start: usize, pub end: usize }
pub fn lex(s: &str) -> Result<Vec<Token>, String> { lex_mode(s, false) }
fn lex_mode(s: &str, allow_dollar: bool) -> Result<Vec<Token>, String> {
    let b=s.as_bytes(); let mut i=0; let mut out=Vec::new();
    while i<b.len() {
        let start=i;
        if b[i].is_ascii_whitespace() { i+=1; continue; }
        if b[i..].starts_with(b"//") { while i<b.len() && b[i]!=b'\n' {i+=1;} continue; }
        if b[i..].starts_with(b"/*") { i+=2; let mut depth=1; while i<b.len() && depth>0 { if b[i..].starts_with(b"/*") {depth+=1;i+=2;} else if b[i..].starts_with(b"*/") {depth-=1;i+=2;} else {i+=1;} } if depth!=0 {return Err(format!("byte {start}: unterminated comment"));} continue; }
        let kind=if (b[i]==b'r' || (b[i]==b'b' && b.get(i+1)==Some(&b'r'))) && { let j0=if b[i]==b'b'{i+2}else{i+1}; b.get(j0)==Some(&b'"') || b.get(j0)==Some(&b'#') } {
            let mut j=if b[i]==b'b'{i+2}else{i+1};
            let mut hashes=0usize;
            while b.get(j)==Some(&b'#') { hashes+=1; j+=1; }
            if b.get(j)==Some(&b'"') {
                j+=1;
                let content_start=j;
                let mut closed=false;
                while j<b.len() {
                    if b[j]==b'"' && b.get(j+1..j+1+hashes).is_some_and(|sl|sl.iter().all(|&c|c==b'#')) {
                        let text=s[content_start..j].to_string();
                        i=j+1+hashes;
                        closed=true;
                        out.push(Token{kind:Kind::String(text),start,end:i});
                        break;
                    }
                    j+=1;
                }
                if !closed { return Err(format!("byte {start}: unterminated raw string literal")); }
                continue;
            } else {
                i+=1; while i<b.len() && (b[i].is_ascii_alphanumeric() || b[i]==b'_') {i+=1;}
                Kind::Word(s[start..i].into())
            }
        }
        else if b[i]==b'b' && b.get(i+1)==Some(&b'"') {
            i+=2; let mut text=String::new(); let mut closed=false;
            while i<b.len() {
                if b[i]==b'"' { i+=1; closed=true; break; }
                if b[i]==b'\\' {
                    i+=1;
                    if i>=b.len() { return Err(format!("byte {start}: unterminated byte string escape")); }
                    match b[i] {
                        b'n'=>text.push('\n'), b'r'=>text.push('\r'), b't'=>text.push('\t'),
                        b'\\'=>text.push('\\'), b'"'=>text.push('"'), b'\''=>text.push('\''), b'0'=>text.push('\0'),
                        b'\r'|b'\n'=>{ while i+1<b.len() && b[i+1].is_ascii_whitespace() { i+=1; } }
                        b'x'=>{
                            if i+2>=b.len() { return Err(format!("byte {start}: short hex byte escape")); }
                            let hex=&s[i+1..i+3]; i+=2;
                            let v=u8::from_str_radix(hex,16).map_err(|_|format!("byte {start}: invalid hex byte escape"))?;
                            text.push(v as char);
                        }
                        _=>return Err(format!("byte {i}: unsupported byte string escape")),
                    }
                    i+=1;
                } else {
                    text.push(b[i] as char); i+=1;
                }
            }
            if !closed { return Err(format!("byte {start}: unterminated byte string literal")); }
            Kind::String(text)
        }
        else if b[i]==b'b' && b.get(i+1)==Some(&b'\'') {
            i+=2;
            let byte:u8=if i>=b.len() { return Err(format!("byte {start}: unterminated byte literal")); }
            else if b[i]==b'\\' {
                i+=1;
                if i>=b.len() { return Err(format!("byte {start}: unterminated byte escape")); }
                let v=match b[i] {
                    b'n'=>b'\n', b'r'=>b'\r', b't'=>b'\t', b'\\'=>b'\\', b'\''=>b'\'', b'"'=>b'"', b'0'=>0,
                    b'x'=>{
                        if i+2>=b.len() { return Err(format!("byte {start}: short hex byte escape")); }
                        let hex=&s[i+1..i+3];
                        i+=2;
                        u8::from_str_radix(hex,16).map_err(|_|format!("byte {start}: invalid hex byte escape"))?
                    }
                    _=>return Err(format!("byte {i}: unsupported byte escape")),
                };
                i+=1; v
            } else {
                let v=b[i];
                if v>127 || v==b'\'' { return Err(format!("byte {start}: invalid byte literal")); }
                i+=1; v
            };
            if b.get(i)!=Some(&b'\'') { return Err(format!("byte {start}: expected closing quote in byte literal")); }
            i+=1;
            Kind::Integer(format!("{byte}u8"))
        }
        else if b[i].is_ascii_alphabetic() || b[i]==b'_' || (allow_dollar && b[i]==b'$') { i+=1; while i<b.len() && (b[i].is_ascii_alphanumeric() || b[i]==b'_' || (allow_dollar && b[i]==b'$')) {i+=1;} Kind::Word(s[start..i].into()) }
        else if b[i]==b'\'' {
            if b.get(i+1)==Some(&b'\\') {
                i+=2;
                if i>=b.len() { return Err(format!("byte {start}: unterminated char escape")); }
                let ch:char=match b[i] {
                    b'n'=>'\n', b'r'=>'\r', b't'=>'\t', b'\\'=>'\\', b'\''=>'\'', b'"'=>'"', b'0'=>'\0',
                    b'x'=>{
                        if i+2>=b.len() { return Err(format!("byte {start}: short hex char escape")); }
                        let hex=&s[i+1..i+3]; i+=2;
                        let v=u8::from_str_radix(hex,16).map_err(|_|format!("byte {start}: invalid hex char escape"))?;
                        v as char
                    }
                    b'u'=>{
                        if b.get(i+1)!=Some(&b'{') { return Err(format!("byte {start}: expected '{{' in unicode escape")); }
                        let hs=i+2; let mut he=hs;
                        while he<b.len() && b[he]!=b'}' { he+=1; }
                        if he>=b.len() || he==hs || he-hs>6 { return Err(format!("byte {start}: invalid unicode escape")); }
                        let hex=&s[hs..he];
                        let code=u32::from_str_radix(hex,16).map_err(|_|format!("byte {start}: invalid unicode escape"))?;
                        i=he;
                        char::from_u32(code).ok_or_else(||format!("byte {start}: invalid unicode scalar value"))?
                    }
                    _=>return Err(format!("byte {i}: unsupported char escape")),
                };
                i+=1;
                if b.get(i)!=Some(&b'\'') { return Err(format!("byte {start}: expected closing quote in char literal")); }
                i+=1;
                Kind::Integer(format!("{}u32", ch as u32))
            } else if let Some(ch)=s.get(i+1..).and_then(|t|t.chars().next()).filter(|c|*c!='\'' && b.get(i+1+c.len_utf8())==Some(&b'\'')) {
                i+=1+ch.len_utf8()+1;
                Kind::Integer(format!("{}u32", ch as u32))
            } else {
                i+=1;let a=i;if !b.get(i).is_some_and(|c|c.is_ascii_alphabetic()||*c==b'_'){return Err(format!("byte {start}: expected lifetime name"));}while i<b.len()&&(b[i].is_ascii_alphanumeric()||b[i]==b'_'){i+=1;}Kind::Lifetime(s[a..i].into())
            }
        }
        else if b[i].is_ascii_digit() {
            let radix=b[i..].starts_with(b"0x")||b[i..].starts_with(b"0o")||b[i..].starts_with(b"0b");
            i+=1;while i<b.len() && (b[i].is_ascii_alphanumeric() || b[i]==b'_'){i+=1;}
            if !radix && b.get(i)==Some(&b'.') && b.get(i+1).is_some_and(u8::is_ascii_digit) {i+=1;while i<b.len() && (b[i].is_ascii_alphanumeric()||b[i]==b'_'){i+=1;}}
            if !radix && !s[start..i].ends_with("size") && matches!(b.get(i.wrapping_sub(1)),Some(b'e'|b'E')) && matches!(b.get(i),Some(b'+'|b'-')) {i+=1;while i<b.len() && (b[i].is_ascii_alphanumeric()||b[i]==b'_'){i+=1;}}
            Kind::Integer(s[start..i].into())
        }
        else if b[i]==b'"' {
            i+=1; let mut text=String::new(); let mut closed=false;
            while i<b.len() {
                if b[i]==b'"' { i+=1; closed=true; break; }
                if b[i]==b'\\' {
                    i+=1;
                    if i>=b.len() { return Err(format!("byte {start}: unterminated string escape")); }
                    match b[i] {
                        b'n'=>text.push('\n'), b'r'=>text.push('\r'), b't'=>text.push('\t'),
                        b'\\'=>text.push('\\'), b'"'=>text.push('"'), b'\''=>text.push('\''), b'0'=>text.push('\0'),
                        b'\n'|b'\r'=>{
                            while i+1<b.len() && matches!(b[i+1], b'\n'|b'\r'|b' '|b'\t') { i+=1; }
                        }
                        b'x'=>{
                            if i+2>=b.len() { return Err(format!("byte {start}: short hex string escape")); }
                            let hex=&s[i+1..i+3]; i+=2;
                            let v=u8::from_str_radix(hex,16).map_err(|_|format!("byte {start}: invalid hex string escape"))?;
                            text.push(v as char);
                        }
                        b'u'=>{
                            if b.get(i+1)!=Some(&b'{') { return Err(format!("byte {start}: expected '{{' in unicode escape")); }
                            let hs=i+2; let mut he=hs;
                            while he<b.len() && b[he]!=b'}' { he+=1; }
                            if he>=b.len() || he==hs || he-hs>6 { return Err(format!("byte {start}: invalid unicode escape")); }
                            let hex=&s[hs..he];
                            let code=u32::from_str_radix(hex,16).map_err(|_|format!("byte {start}: invalid unicode escape"))?;
                            i=he;
                            let ch=char::from_u32(code).ok_or_else(||format!("byte {start}: invalid unicode scalar value"))?;
                            text.push(ch);
                        }
                        _=>return Err(format!("byte {i}: unsupported string escape")),
                    }
                    i+=1;
                } else {
                    let ch=s[i..].chars().next().ok_or_else(||format!("byte {i}: invalid utf-8"))?;
                    text.push(ch); i+=ch.len_utf8();
                }
            }
            if !closed { return Err(format!("byte {start}: unterminated string literal")); }
            Kind::String(text)
        }
        else if b[i..].starts_with(b"<<=") || b[i..].starts_with(b">>=") {i+=3;Kind::Compound(b[start] as char)}
        else if b"+-*/%&|^".contains(&b[i]) && b.get(i+1)==Some(&b'=') {i+=2;Kind::Compound(b[start] as char)}
        else if b[i..].starts_with(b"->") {i+=2;Kind::Arrow}
        else if b[i..].starts_with(b"=>") {i+=2;Kind::FatArrow}
        else if b[i..].starts_with(b"::") {i+=2;Kind::ColonColon}
        else if b[i..].starts_with(b"..=") {i+=3;Kind::DotDotEq}
        else if b[i..].starts_with(b"..") {i+=2;Kind::DotDot}
        else if [b"&&",b"||"].iter().any(|x|b[i..].starts_with(*x)) {i+=2;Kind::Logical(s[start..i].into())}
        else if b[i..].starts_with(b"<<") || b[i..].starts_with(b">>") {i+=2;Kind::Symbol(b[start] as char)}
        else if [b"==",b"!=",b"<=",b">="].iter().any(|x|b[i..].starts_with(*x)) {i+=2;Kind::Compare(s[start..i].into())}
        else if b"<>".contains(&b[i]) {i+=1;Kind::Compare(s[start..i].into())}
        else if b"(){}[]:;,.=+-*/%!&|^#?".contains(&b[i]) {i+=1;Kind::Symbol(b[start] as char)}
        else {return Err(format!("byte {i}: unsupported token"));};
        out.push(Token{kind,start,end:i});
    }
    out.push(Token{kind:Kind::Eof,start:i,end:i}); Ok(out)
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchPat {
    Wildcard,
    Bind(String),
    Bool(bool),
    Int(String, bool),
    /// `start..=end` or `start..end` integer/char range pattern.
    Range(String, bool, String, bool, bool),
    Str(String),
    /// `StructName { f1, f2: alias, f3: 0, .. }`
    Struct(String, Vec<(String, Option<String>)>, Vec<(String, Expr)>),
    /// `Enum::Variant`, `Enum::Variant(a, _)`, or `Enum::Variant { x, y: b }`.
    Enum(String, String, Vec<(String, Option<String>)>),
    /// `pat if guard_expr`
    Guard(Box<MatchPat>, Box<Expr>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr { Borrow(String,bool), BorrowTemp(Box<Expr>,bool), Deref(String), Cast(Box<Expr>,String), Record(String,Vec<(String,Expr)>), Array(Vec<Expr>), Repeat(Box<Expr>,usize), Field(String,String), Index(String,Vec<Expr>), Bool(bool), Not(Box<Expr>), Logical(String,Box<Expr>,Box<Expr>), Compare(String,Box<Expr>,Box<Expr>), If(Box<Expr>,Box<Expr>,Box<Expr>), Match(Box<Expr>,Vec<(Vec<MatchPat>,Expr)>), Block(Vec<Stmt>,Option<Box<Expr>>), Closure{is_move:bool,params:Vec<(String,Option<String>)>,ret:Option<String>,statements:Vec<Stmt>,tail:Option<Box<Expr>>}, Try(Box<Expr>), Format(String,Vec<Expr>), Integer(String), StringLit(String), Name(String), Path(String,String), Neg(Box<Expr>), Binary(char,Box<Expr>,Box<Expr>), Call(String,Vec<Expr>), MethodCall(Box<Expr>,String,Vec<Expr>) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt { DerefAssign(String,Expr), Compound(Expr,char,Expr), Let(String,Option<String>,Expr), LetMut(String,Option<String>,Expr), Assign(String,Expr), FieldAssign(String,String,Expr), IndexAssign(String,Vec<Expr>,Expr), While(Expr,Vec<Stmt>), LabeledWhile(String,Expr,Vec<Stmt>), ForIn(String,Expr,Vec<Stmt>), If(Expr,Vec<Stmt>,Vec<Stmt>), Match(Expr,Vec<(Vec<MatchPat>,Vec<Stmt>)>), Print{stderr:bool,newline:bool,format:String,args:Vec<Expr>}, Break, BreakLabel(String), Continue, ContinueLabel(String), Return(Option<Expr>), Expr(Expr) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function { pub name:String, pub source_line:u32, pub is_test:bool, pub test_ignore:bool, pub test_should_panic:bool, pub is_extern_c:bool, pub is_async:bool, pub type_params:Vec<(String,Vec<String>)>, pub lifetime_bounds:Vec<(String,String)>, pub param_lifetimes:Vec<Option<String>>, pub result_lifetime:Option<String>, pub params:Vec<(String,String)>, pub result:Option<String>, pub statements:Vec<Stmt>, pub tail:Option<Expr> }

/// Pure-Rust Wagner-Fischer Levenshtein edit distance for helpful `did you mean '...'?` hints.
pub fn suggest_similar<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<String> {
    if name.len() < 2 { return None; }
    let a: Vec<char> = name.chars().collect();
    let max_dist = if a.len() <= 3 { 1 } else { 2 };
    let mut best: Option<(&str, usize)> = None;
    for cand in candidates {
        if cand == name || cand.starts_with('$') || cand.starts_with("__blitz_") { continue; }
        let b: Vec<char> = cand.chars().collect();
        if a.len().abs_diff(b.len()) > max_dist { continue; }
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        let mut curr = vec![0usize; b.len() + 1];
        for (i, &ca) in a.iter().enumerate() {
            curr[0] = i + 1;
            for (j, &cb) in b.iter().enumerate() {
                let cost = usize::from(ca != cb);
                curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
            }
            std::mem::swap(&mut prev, &mut curr);
        }
        let d = prev[b.len()];
        if d <= max_dist && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((cand, d));
        }
    }
    best.map(|(s, _)| format!("; did you mean '{s}'?"))
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordRepr { Rust, C }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record { pub name:String, pub type_params:Vec<String>, pub fields:Vec<(String,String)>, pub repr:RecordRepr, pub derives:Vec<String> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumVariant { pub name:String, pub discriminant:i32, pub fields:Vec<(String,String)>, pub is_struct:bool }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDef { pub name:String, pub type_params:Vec<String>, pub variants:Vec<EnumVariant>, pub derives:Vec<String> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitDef { pub name:String, pub assoc_types:Vec<String>, pub methods:Vec<(Function,bool)> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraitImpl { pub type_params:Vec<(String,Vec<String>)>, pub trait_name:String, pub target:String, pub assoc_types:Vec<(String,String)>, pub methods:Vec<Function> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternFn { pub name:String, pub params:Vec<(String,String)>, pub result:Option<String>, pub link_lib:Option<String> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CfgPred {
    Flag(String),
    KeyValue(String, String),
    Not(Box<CfgPred>),
    All(Vec<CfgPred>),
    Any(Vec<CfgPred>),
}

#[derive(Debug, Clone)]
pub struct CompileConfig {
    pub features: std::collections::HashSet<String>,
    pub cfgs: std::collections::HashSet<String>,
    pub target_os: String,
    pub target_arch: String,
    pub env_vars: std::collections::HashMap<String, String>,
    pub base_dir: Option<std::path::PathBuf>,
}

impl CompileConfig {
    pub fn host_default() -> Self {
        let mut cfgs = std::collections::HashSet::new();
        if cfg!(windows) { cfgs.insert("windows".into()); } else { cfgs.insert("unix".into()); }
        Self {
            features: std::collections::HashSet::new(),
            cfgs,
            target_os: std::env::consts::OS.to_string(),
            target_arch: std::env::consts::ARCH.to_string(),
            env_vars: std::collections::HashMap::new(),
            base_dir: None,
        }
    }
    pub fn with_base_dir(&self, dir: &std::path::Path) -> Self {
        let mut c = self.clone();
        c.base_dir = Some(dir.to_path_buf());
        c
    }
    pub fn eval_cfg(&self, pred: &CfgPred) -> bool {
        match pred {
            CfgPred::Flag(f) => self.cfgs.contains(f),
            CfgPred::KeyValue(k, v) => match k.as_str() {
                "feature" => self.features.contains(v),
                "target_os" => self.target_os == *v,
                "target_arch" => self.target_arch == *v,
                "target_family" => (v == "windows" && self.target_os == "windows") || (v == "unix" && self.target_os != "windows"),
                "target_pointer_width" => (v == "32" && self.target_arch == "wasm32") || (v == "64" && self.target_arch != "wasm32"),
                _ => self.cfgs.contains(&format!("{k}=\"{v}\"")) || self.cfgs.contains(k),
            },
            CfgPred::Not(inner) => !self.eval_cfg(inner),
            CfgPred::All(list) => list.iter().all(|p| self.eval_cfg(p)),
            CfgPred::Any(list) => list.iter().any(|p| self.eval_cfg(p)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcMacroKind { Func, Derive(String), Attribute }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcMacroDecl { pub kind: ProcMacroKind, pub fn_name: String }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program { pub records:Vec<Record>, pub enums:Vec<EnumDef>, pub traits:Vec<TraitDef>, pub trait_impls:Vec<TraitImpl>, pub externs:Vec<ExternFn>, pub type_aliases:Vec<(String,String)>, pub functions:Vec<Function>, pub constants:Vec<(String,String,Expr)>, pub statics:Vec<String>, pub mods:Vec<String>, pub uses:Vec<(String,String)>, pub proc_macros:Vec<ProcMacroDecl> }
struct Parser { source:String, tokens:Vec<Token>, i:usize, gt_half_pos:Option<usize>, tuples:Vec<Record>, pending:Vec<Stmt>, unsafe_depth:usize, temp_counter:usize, safe_calls:Vec<String>, config:CompileConfig, included_files:Vec<std::path::PathBuf>, impl_lifetimes:Vec<String>, const_ints:std::collections::HashMap<String,usize> }
impl Parser {
    fn peek(&self)->&Kind {&self.tokens[self.i].kind}
    fn err(&self,msg:&str)->String {
        let pos=self.tokens[self.i].start.min(self.source.len());
        let prefix=&self.source[..pos];
        let line_no=prefix.bytes().filter(|&b|b==b'\n').count()+1;
        let line_start=prefix.rfind('\n').map(|i|i+1).unwrap_or(0);
        let col=pos-line_start+1;
        let line_end=self.source[line_start..].find('\n').map(|i|line_start+i).unwrap_or(self.source.len());
        let line_text=self.source[line_start..line_end].trim_end_matches('\r');
        let caret=" ".repeat(col.saturating_sub(1));
        format!("line {line_no}:{col} (byte {pos}): {msg}\n  {line_text}\n  {caret}^")
    }
    fn eat(&mut self,k:Kind)->bool {if *self.peek()==k {self.i+=1;true}else{false}}
    fn sym(&mut self,c:char)->bool {self.eat(Kind::Symbol(c))}
    fn expect(&mut self,c:char)->Result<(),String>{if self.sym(c){Ok(())}else{Err(self.err(&format!("expected '{c}'")))}}
    fn word(&mut self,w:&str)->bool {self.eat(Kind::Word(w.into()))}
    fn parse_cfg_pred(&mut self)->Result<CfgPred,String> {
        let key=self.name()?;
        match key.as_str() {
            "not" => {
                self.expect('(')?;
                let inner=self.parse_cfg_pred()?;
                self.expect(')')?;
                Ok(CfgPred::Not(Box::new(inner)))
            }
            "all" | "any" => {
                self.expect('(')?;
                let mut list=Vec::new();
                while !self.sym(')') {
                    list.push(self.parse_cfg_pred()?);
                    if !self.sym(',') { self.expect(')')?; break; }
                }
                Ok(if key=="all" { CfgPred::All(list) } else { CfgPred::Any(list) })
            }
            _ => {
                if self.sym('=') {
                    let Kind::String(val)=self.peek().clone() else { return Err(self.err("expected string literal in cfg predicate")); };
                    self.i+=1;
                    Ok(CfgPred::KeyValue(key,val))
                } else {
                    Ok(CfgPred::Flag(key))
                }
            }
        }
    }
    fn eval_const_usize(&self, e: &Expr) -> Option<usize> {
        match e {
            Expr::Integer(s) => s.strip_suffix("usize").unwrap_or(s).replace('_', "").parse::<usize>().ok(),
            Expr::Name(n) => self.const_ints.get(n).copied(),
            Expr::Path(h, m) => self.const_ints.get(&format!("{h}::{m}")).copied(),
            Expr::Cast(inner, _) => self.eval_const_usize(inner),
            Expr::MethodCall(recv, method, args) if args.is_empty() && method == "ilog10" => {
                let v = self.eval_const_usize(recv)?;
                if v == 0 { None } else { Some(v.ilog10() as usize) }
            }
            Expr::Call(cn, args) if args.is_empty() && cn.contains("size_of::<") => {
                let inner = cn.split_once("size_of::<").and_then(|(_, r)| r.strip_suffix('>')).unwrap_or("");
                Some(match inner.trim() {
                    "i8" | "u8" | "bool" => 1,
                    "i16" | "u16" => 2,
                    "i32" | "u32" | "f32" | "char" => 4,
                    "i128" | "u128" => 16,
                    "()" => 0,
                    _ => 8,
                })
            }
            Expr::Binary(op, a, b) => {
                let x = self.eval_const_usize(a)?;
                let y = self.eval_const_usize(b)?;
                match op {
                    '+' => x.checked_add(y),
                    '-' => x.checked_sub(y),
                    '*' => x.checked_mul(y),
                    '/' => if y == 0 { None } else { Some(x / y) },
                    '%' => if y == 0 { None } else { Some(x % y) },
                    '&' => Some(x & y),
                    '|' => Some(x | y),
                    '^' => Some(x ^ y),
                    '<' => Some(x.wrapping_shl(y as u32)),
                    '>' => Some(x.wrapping_shr(y as u32)),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    fn array_length(&mut self)->Result<usize,String>{
        if let Kind::Integer(s)=self.peek(){let n=s.strip_suffix("usize").unwrap_or(s).replace('_', "").parse::<usize>().map_err(|_|self.err("expected decimal array length"))?;self.i+=1;if !(1..=256).contains(&n){return Err(self.err("array length must be 1..=256"));}Ok(n)}
        else {
            let saved = self.i;
            if let Ok(e) = self.expr(0, 0) {
                if let Some(n) = self.eval_const_usize(&e) {
                    if !(1..=256).contains(&n) { return Err(self.err("array length must be 1..=256")); }
                    return Ok(n);
                }
            }
            self.i = saved;
            Err(self.err("expected array length"))
        }
    }
    fn tuple_type(&mut self, types:Vec<String>)->Result<String,String>{
        if types.is_empty() || types.len()>256 {return Err(self.err("tuple requires 1..=256 fields"));}
        Ok(format!("$tuple<{}>",types.join(",")))
    }
    fn field(&mut self)->Result<String,String>{if let Kind::Integer(n)=self.peek(){if n.parse::<usize>().is_ok() && (n=="0" || !n.starts_with('0')){let n=n.clone();self.i+=1;return Ok(n);}}self.name()}
    fn tuple_literal(&mut self, values:Vec<Expr>)->Result<Expr,String>{
        if values.is_empty() || values.len()>256 {return Err(self.err("tuple requires 1..=256 fields"));}
        Ok(Expr::Call("$tuple_lit".into(),values))
    }
    fn binding_type(&mut self)->Result<String,String>{
        let saved=self.i;
        if self.sym('&') && self.lifetime().as_deref()==Some("static") {
            let is_mut = self.word("mut");
            let inner = self.local_type()?;
            return Ok(if is_mut { format!("&'static mut {inner}") } else { format!("&'static {inner}") });
        }
        self.i=saved;self.local_type()
    }
    fn eat_gt(&mut self)->bool {
        if self.gt_half_pos == Some(self.i) {
            self.gt_half_pos = None;
            self.i += 1;
            return true;
        }
        if self.eat(Kind::Compare(">".into())) { return true; }
        if *self.peek()==Kind::Compare(">=".into()) {
            let tok=self.tokens[self.i].clone();
            self.tokens[self.i]=Token{kind:Kind::Symbol('='),start:tok.start+1,end:tok.end};
            return true;
        }
        if *self.peek()==Kind::Symbol('>') {
            self.gt_half_pos = Some(self.i);
            return true;
        }
        false
    }
    fn parse_generic_args(&mut self,depth:usize)->Result<Vec<String>,String> {
        let mut args=Vec::new();
        loop {
            if self.lifetime().is_none() {
                if self.word("true") { args.push("true".into()); }
                else if self.word("false") { args.push("false".into()); }
                else if let Kind::Integer(n)=self.peek().clone() { self.i+=1; args.push(n); }
                else { args.push(self.local_type_depth(depth+1)?); }
            }
            if self.eat_gt() { break; }
            self.expect(',')?;
            if self.eat_gt() { break; }
        }
        Ok(args)
    }
    fn parse_trait_bound_with_assocs(&mut self, lhs: &str, assoc_out: &mut Vec<(String, String)>) -> Result<String, String> {
        if self.word("for") && self.eat(Kind::Compare("<".into())) {
            while !self.eat_gt() && self.i < self.tokens.len() { self.i += 1; }
        }
        let is_q = self.sym('?');
        let mut b = self.type_name_plain()?;
        if is_q { b = format!("?{b}"); }
        if self.sym('(') {
            self.skip_balanced('(', ')')?;
            if self.eat(Kind::Arrow) { let _ = self.local_type_depth(1)?; }
        } else if self.eat(Kind::Compare("<".into())) {
            loop {
                if self.eat_gt() { break; }
                if self.lifetime().is_some() {
                    if self.eat_gt() { break; }
                    if self.sym(',') { continue; }
                }
                if matches!(self.peek(), Kind::Word(_)) && self.tokens.get(self.i + 1).is_some_and(|t| t.kind == Kind::Symbol('=')) {
                    let aname = self.name()?;
                    self.expect('=')?;
                    let rhs = self.local_type()?;
                    assoc_out.push((rhs, format!("$assoc:{lhs}:{aname}")));
                } else {
                    let _ = self.local_type()?;
                }
                if self.eat_gt() { break; }
                if !self.sym(',') { break; }
            }
        }
        Ok(b)
    }
    fn parse_trait_bound(&mut self)->Result<String,String> {
        let mut dummy = Vec::new();
        self.parse_trait_bound_with_assocs("", &mut dummy)
    }
    fn parse_where_clause(&mut self, _declared:&[String], lifetime_bounds:&mut Vec<(String,String)>, type_params:&mut Vec<(String,Vec<String>)>)->Result<(),String> {
        if !self.word("where") { return Ok(()); }
        let mut assoc_links = Vec::new();
        loop {
            if matches!(self.peek(), Kind::Symbol('{' | ';')) { break; }
            if self.word("for") && self.eat(Kind::Compare("<".into())) {
                while !self.eat_gt() && self.i < self.tokens.len() { self.i += 1; }
            }
            if let Some(n)=self.lifetime() {
                self.expect(':')?;
                loop {
                    let bound=self.lifetime().ok_or_else(||self.err("expected lifetime bound"))?;
                    lifetime_bounds.push((n.clone(),bound));
                    if !self.sym('+') { break; }
                }
            } else {
                let lhs=self.local_type()?;
                self.expect(':')?;
                let mut bounds=Vec::new();
                loop {
                    if let Some(_lb)=self.lifetime() {
                        // lifetime bound on type like `T: 'a`
                    } else {
                        bounds.push(self.parse_trait_bound_with_assocs(&lhs, &mut assoc_links)?);
                    }
                    if !self.sym('+') { break; }
                }
                if let Some((_,existing))=type_params.iter_mut().find(|(t,_)|t==&lhs) {
                    existing.extend(bounds);
                }
            }
            if !self.sym(',') || matches!(self.peek(), Kind::Symbol('{' | ';')) { break; }
        }
        for (target_tp, tag) in assoc_links {
            if let Some((_, existing)) = type_params.iter_mut().find(|(t, _)| t == &target_tp) {
                existing.push(tag);
            }
        }
        Ok(())
    }
    fn parse_generic_params(&mut self)->Result<(Vec<String>,Vec<(String,String)>,Vec<(String,Vec<String>)>),String> {
        let mut lifetimes=Vec::new();
        let mut lifetime_bounds=Vec::new();
        let mut type_params:Vec<(String,Vec<String>)>=Vec::new();
        if !self.eat(Kind::Compare("<".into())) { return Ok((lifetimes,lifetime_bounds,type_params)); }
        loop {
            if let Some(n)=self.lifetime() {
                if n=="static"||n=="_"||lifetimes.contains(&n){return Err(self.err("invalid lifetime parameter"));}
                lifetimes.push(n.clone());
                if self.sym(':') {
                    loop {
                        let bound=self.lifetime().ok_or_else(||self.err("expected lifetime bound"))?;
                        lifetime_bounds.push((n.clone(),bound));
                        if !self.sym('+'){break;}
                    }
                }
            } else if self.word("const") {
                let cname=self.name()?;
                self.expect(':')?;
                let _cty=self.local_type()?;
                type_params.push((cname,vec![]));
            } else {
                let tp=self.name()?;
                if type_params.iter().any(|(t,_)|t==&tp){return Err(self.err("duplicate type parameter"));}
                let mut bounds=Vec::new();
                if self.sym(':') {
                    loop {
                        if let Some(_lb)=self.lifetime() {
                        } else {
                            bounds.push(self.parse_trait_bound()?);
                        }
                        if !self.sym('+'){break;}
                    }
                }
                type_params.push((tp,bounds));
            }
            if self.eat_gt(){break;}
            self.expect(',')?;
            if self.eat_gt(){break;}
        }
        Ok((lifetimes,lifetime_bounds,type_params))
    }
    fn local_type(&mut self)->Result<String,String>{self.local_type_depth(0)}
    fn local_type_depth(&mut self,depth:usize)->Result<String,String>{if depth>=32{return Err(self.err("array type nesting limit"));}if self.sym('*'){let m=if self.word("mut"){true}else if self.word("const"){false}else{return Err(self.err("expected raw pointer mut or const"));};let t=self.type_name(depth)?;Ok(format!("*{}{t}",if m{"mut "}else{"const "}))}else if self.sym('&'){let _life=self.lifetime();let m=self.word("mut");let t=self.local_type_depth(depth+1)?;Ok(format!("&{}{t}",if m{"mut "}else{""}))}else if self.word("dyn"){let t=self.type_name_plain()?;Ok(format!("dyn {t}"))}else if self.word("impl"){let mut first:Option<String>=None;loop{let b=self.type_name_plain()?;if self.sym('('){let mut d=1usize;while d>0 && self.i<self.tokens.len(){if self.sym('('){d+=1;}else if self.sym(')'){d-=1;}else{self.i+=1;}}if self.eat(Kind::Arrow){let _=self.local_type_depth(depth+1)?;}}else if self.eat(Kind::Compare("<".into())){while !self.eat_gt() && self.i<self.tokens.len(){self.i+=1;}}if first.is_none(){first=Some(b);}if !self.sym('+'){break;}}Ok(format!("impl {}",first.unwrap_or_default()))}else if self.sym('('){if self.sym(')'){return Ok("()".into());}let mut types=vec![self.local_type_depth(depth+1)?];if !self.sym(','){self.expect(')')?;return Ok(types.remove(0));}while !self.sym(')'){types.push(self.local_type_depth(depth+1)?);if !self.sym(','){self.expect(')')?;break;}}self.tuple_type(types)}else if self.sym('['){let t=self.local_type_depth(depth+1)?;if self.sym(';'){let n=self.array_length()?;self.expect(']')?;Ok(format!("[{t};{n}]"))}else{self.expect(']')?;Ok(format!("[{t}]"))}}else if self.word("Box"){if !self.eat(Kind::Compare("<".into())){return Err(self.err("expected Box<T>"));}let t=self.local_type_depth(depth+1)?;if !self.eat_gt(){return Err(self.err("expected >"));}Ok(format!("Box<{t}>"))}else if self.word("_"){Ok("_".into())}else{self.type_name(depth)}}
    fn type_name_plain(&mut self)->Result<String,String>{let mut n=self.name()?;while self.eat(Kind::ColonColon){n.push_str("::");n.push_str(&self.name()?);}Ok(n)}
    fn type_name(&mut self,depth:usize)->Result<String,String>{
        let mut n=self.type_name_plain()?;
        if self.eat(Kind::Compare("<".into())) {
            let args=self.parse_generic_args(depth)?;
            if !args.is_empty() { n=format!("{n}<{}>",args.join(",")); }
        }
        Ok(n)
    }
    fn name(&mut self)->Result<String,String>{if let Kind::Word(w)=self.peek(){if ["fn","let","return","mut","pub","if","else","loop","while","break","continue","match","struct","enum","use","mod","impl","trait","const","static","true","false","_"].contains(&w.as_str()){return Err(self.err("expected identifier"));}let w=w.clone();self.i+=1;Ok(w)}else{Err(self.err("expected identifier"))}}
    #[inline(never)]
    fn try_slice_expr(&mut self, depth: u16) -> Option<Expr> {
        let saved_slice = self.i;
        let vname = self.name().ok()?;
        self.expect('[').ok()?;
        if self.eat(Kind::DotDot) {
            let end_e = if *self.peek() == Kind::Symbol(']') {
                Expr::MethodCall(Box::new(Expr::Name(vname.clone())), "len".into(), vec![])
            } else {
                self.expr(0, depth + 1).ok()?
            };
            if self.expect(']').is_ok() {
                return Some(Expr::MethodCall(
                    Box::new(Expr::Name(vname)),
                    "slice".into(),
                    vec![
                        Expr::Integer("0usize".into()),
                        Expr::Cast(Box::new(end_e), "usize".into()),
                    ],
                ));
            }
        } else {
            let index = self.expr(0, depth + 1).ok()?;
            if self.expect(']').is_ok() {
                match index {
                    Expr::Call(ref cname, mut cargs) if cname == "$range_excl" && cargs.len() == 2 => {
                        let e = cargs.pop().unwrap();
                        let s = cargs.pop().unwrap();
                        return Some(Expr::MethodCall(
                            Box::new(Expr::Name(vname)),
                            "slice".into(),
                            vec![
                                Expr::Cast(Box::new(s), "usize".into()),
                                Expr::Cast(Box::new(e), "usize".into()),
                            ],
                        ));
                    }
                    Expr::Call(ref cname, mut cargs) if cname == "$range_from" && cargs.len() == 1 => {
                        let s = cargs.pop().unwrap();
                        return Some(Expr::MethodCall(
                            Box::new(Expr::Name(vname.clone())),
                            "slice".into(),
                            vec![
                                Expr::Cast(Box::new(s), "usize".into()),
                                Expr::MethodCall(Box::new(Expr::Name(vname)), "len".into(), vec![]),
                            ],
                        ));
                    }
                    _ => {}
                }
            }
        }
        self.i = saved_slice;
        None
    }
    #[inline(never)]
    fn block_expr(&mut self, depth: u16) -> Result<Expr, String> {
        self.expect('{')?;
        let mut stmts = Vec::new();
        let mut tail = None;
        while !self.sym('}') {
            if let Some(st) = self.statement(0)? {
                stmts.push(st);
                stmts.append(&mut self.pending);
            } else {
                let e = self.expr(0, depth + 1)?;
                if self.sym(';') {
                    stmts.push(Stmt::Expr(e));
                } else {
                    while *self.peek()==Kind::Symbol('#') && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('[')) {
                        let sv=self.i;
                        if let Ok(a)=self.parse_outer_attrs() {
                            if !a.cfg_active {
                                if self.sym('{'){self.skip_balanced('{','}')?;let _=self.sym(';');continue;}
                                else if self.statement(0).is_ok(){continue;}
                            }
                        }
                        self.i=sv; break;
                    }
                    self.expect('}')?;
                    tail = Some(Box::new(e));
                    break;
                }
            }
        }
        if stmts.is_empty() {
            if let Some(t) = tail {
                return Ok(*t);
            }
        }
        Ok(Expr::Block(stmts, tail))
    }
    fn expr(&mut self,min:u8,depth:u16)->Result<Expr,String>{
        if depth>128{return Err(self.err("expression nesting limit exceeded"));}
        let mut lhs=if *self.peek()==Kind::Symbol('#') && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('[')){let ea=self.parse_outer_attrs()?;if ea.cfg_active{self.expr(min,depth+1)?}else{if self.sym('{'){self.skip_balanced('{','}')?;}else{while !matches!(self.peek(),Kind::Symbol(','|'}'|')'|';')|Kind::Eof){if self.sym('('){self.skip_balanced('(',')')?;}else if self.sym('['){self.skip_balanced('[',']')?;}else if self.sym('{'){self.skip_balanced('{','}')?;break;}else{self.i+=1;}}}Expr::Record("$Unit".into(),vec![("_u".into(),Expr::Integer("0i32".into()))])}}else if self.word("true"){Expr::Bool(true)}else if self.word("false"){Expr::Bool(false)}else if *self.peek()==Kind::Symbol('{'){self.block_expr(depth+1)?}else if (*self.peek()==Kind::Symbol('|') || *self.peek()==Kind::Logical("||".into())) || (matches!(self.peek(),Kind::Word(w) if w=="move") && matches!(self.tokens.get(self.i+1).map(|t|&t.kind),Some(Kind::Symbol('|')|Kind::Logical(_)))) {
            let is_move=self.word("move");
            let mut params=Vec::new();
            let mut pre_stmts=Vec::new();
            if self.eat(Kind::Logical("||".into())) {
                // zero-parameter closure
            } else {
                self.expect('|')?;
                while !self.sym('|') {
                    let (pn,_pm,mut ps)=self.binding_pattern(false)?;
                    let pt=if self.sym(':'){Some(self.local_type()?)}else{None};
                    params.push((pn,pt));
                    pre_stmts.append(&mut ps);
                    if !self.sym(','){self.expect('|')?;break;}
                }
            }
            let ret=if self.eat(Kind::Arrow){Some(self.local_type()?)}else{None};
            if self.sym('{') {
                let mut stmts=pre_stmts;
                let mut tail=None;
                while !self.sym('}') {
                    if let Some(st)=self.statement(0)? { stmts.push(st); stmts.append(&mut self.pending); }
                    else {
                        let e=self.expr(0,depth+1)?;
                        if self.sym(';'){stmts.push(Stmt::Expr(e));}
                        else {self.expect('}')?;tail=Some(Box::new(e));break;}
                    }
                }
                Expr::Closure{is_move,params,ret,statements:stmts,tail}
            } else {
                let body=self.expr(0,depth+1)?;
                Expr::Closure{is_move,params,ret,statements:pre_stmts,tail:Some(Box::new(body))}
            }
        }else if self.word("if"){if self.word("let"){let pi=self.match_patterns()?;let pats=pi.pats;self.expect('=')?;let scrut=self.expr(0,depth+1)?;let yes=wrap_expr_body(&pi.wraps,self.block_expr(depth+1)?);let no=if self.word("else"){if matches!(self.peek(),Kind::Word(w) if w=="if"){self.expr(0,depth+1)?}else{self.block_expr(depth+1)?}}else{Expr::Record("$Unit".into(),vec![("_u".into(),Expr::Integer("0i32".into()))])};Expr::Match(Box::new(scrut),vec![(pats,yes),(vec![MatchPat::Wildcard],no)])}else{let cond=self.expr(0,depth+1)?;let yes=self.block_expr(depth+1)?;let no=if self.word("else"){if matches!(self.peek(),Kind::Word(w) if w=="if"){self.expr(0,depth+1)?}else{self.block_expr(depth+1)?}}else{Expr::Record("$Unit".into(),vec![("_u".into(),Expr::Integer("0i32".into()))])};Expr::If(Box::new(cond),Box::new(yes),Box::new(no))}}else if self.word("loop"){let body=self.statement_block(depth+1)?;Expr::Block(vec![Stmt::While(Expr::Bool(true),body)],Some(Box::new(Expr::Record("$Unit".into(),vec![("_u".into(),Expr::Integer("0i32".into()))]))))}else if self.word("match"){let scrut=self.expr(0,depth+1)?;self.expect('{')?;while *self.peek()==Kind::Symbol('#') && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('[')?;self.skip_balanced('[',']')?;}let mut arms=Vec::new();while !self.sym('}'){let arm_attr=self.parse_outer_attrs()?;let pi=self.match_patterns()?;if !self.eat(Kind::FatArrow){return Err(self.err("expected '=>' in match arm"));}let braced=*self.peek()==Kind::Symbol('{');let body=if braced{self.block_expr(depth+1)?}else{self.expr(0,depth+1)?};if arm_attr.cfg_active{if pi.alts.len()>1 && pi.alts.iter().any(|(_,w)|!w.is_empty()){for (p,w) in pi.alts{arms.push((vec![p],wrap_expr_body(&w,body.clone())));}}else{arms.push((pi.pats,wrap_expr_body(&pi.wraps,body)));}}if !self.sym(',') && !braced && *self.peek()!=Kind::Symbol('}'){return Err(self.err("expected ',' or '}' after match arm"));}}if arms.is_empty(){return Err(self.err("match expression requires at least one arm"));}Expr::Match(Box::new(scrut),arms)}else if self.word("return"){let v=if matches!(self.peek(),Kind::Symbol(','|'}'|';')){None}else{Some(self.expr(0,depth+1)?)};Expr::Block(vec![Stmt::Return(v)],None)}else if self.word("break"){Expr::Block(vec![Stmt::Break],None)}else if self.word("continue"){Expr::Block(vec![Stmt::Continue],None)}else if self.word("async"){let is_move=self.word("move");let b=self.block_expr(depth+1)?;Expr::Call("$async_block".into(),vec![Expr::Closure{is_move,params:vec![],ret:None,statements:vec![],tail:Some(Box::new(b))}])}else if self.word("unsafe"){self.unsafe_depth+=1;let e=self.block_expr(depth+1)?;self.unsafe_depth-=1;e}else if self.sym('&'){let raw=self.word("raw");let m=if raw{if self.word("mut"){true}else if self.word("const"){false}else{return Err(self.err("expected raw mut or const"));}}else{self.word("mut")};let slice_expr=if !raw && !m && matches!(self.peek(),Kind::Word(_)) && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('[')) { self.try_slice_expr(depth) } else { None };
            if let Some(se)=slice_expr { se } else { let is_complex_index = !raw && !m && matches!(self.peek(),Kind::Word(_)) && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('[')) && !(matches!(self.tokens.get(self.i+2).map(|t|&t.kind), Some(Kind::Integer(_)|Kind::Word(_))) && self.tokens.get(self.i+3).is_some_and(|t|t.kind==Kind::Symbol(']')));
            let saved_borrow=self.i;
            let is_temp=is_complex_index || (!raw && *self.peek()!=Kind::Symbol('*') && (!matches!(self.peek(),Kind::Word(_)) || matches!(self.tokens.get(self.i+1).map(|t|&t.kind),Some(Kind::ColonColon|Kind::Symbol('(')|Kind::Symbol('{')))));if is_temp {Expr::BorrowTemp(Box::new(self.expr(11,depth+1)?),m)}else{let mut boxed=false;while self.sym('*'){boxed=true;}if boxed&&raw{return Err(self.err("raw Box borrow unsupported"));}let mut n=self.name()?;if boxed{n=format!("$box_deref${n}");}while self.sym('.'){n.push('.');n.push_str(&self.field()?);}if !raw && !boxed && (*self.peek()==Kind::Symbol('(') || *self.peek()==Kind::ColonColon){self.i=saved_borrow;Expr::BorrowTemp(Box::new(self.expr(11,depth+1)?),m)}else{let mut fallback_temp=false;while self.sym('['){let k=match self.peek().clone(){
                        Kind::Integer(k) if self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol(']'))=>{self.i+=1;k},
                        Kind::Word(_) if !raw && !boxed && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol(']')) => format!("$dynamic${}",self.name()?),
                        _ if !raw && !boxed => { fallback_temp=true; break; }
                        _=>return Err(self.err("borrow index must be a constant or local identifier")),
                    };self.expect(']')?;n.push('[');n.push_str(&k);}if fallback_temp { self.i=saved_borrow; Expr::BorrowTemp(Box::new(self.expr(11,depth+1)?),m) } else { if raw{n=format!("$raw${n}");}Expr::Borrow(n,m) }}}}}else if self.sym('*'){let sv=self.i;let n=self.name()?;if self.sym('('){let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}Expr::Call(format!("$deref_call${n}"),args)}else if *self.peek()==Kind::Symbol('.'){self.i=sv;let inner=self.expr(11,depth+1)?;self.temp_counter+=1;let dn=format!("$deref_{}",self.temp_counter);Expr::Block(vec![Stmt::Let(dn.clone(),None,inner)],Some(Box::new(Expr::Deref(dn))))}else{Expr::Deref(if self.unsafe_depth>0{format!("$unsafe${n}")}else{n})}}else if self.sym('!'){Expr::Not(Box::new(self.expr(11,depth+1)?))}else if self.sym('-'){Expr::Neg(Box::new(self.expr(11,depth+1)?))}else if self.sym('['){let mut a=Vec::new();if self.sym(']'){Expr::Array(a)}else{let first=self.expr(0,depth+1)?;if self.sym(';'){let n=self.array_length()?;self.expect(']')?;Expr::Repeat(Box::new(first),n)}else{a.push(first);while !self.sym(']'){self.expect(',')?;if self.sym(']'){break;}a.push(self.expr(0,depth+1)?);}Expr::Array(a)}}}else if self.sym('('){if self.sym(')'){Expr::Record("$Unit".into(),vec![("_u".into(),Expr::Integer("0i32".into()))])}else{let e=self.expr(0,depth+1)?;if self.sym(','){let mut values=vec![e];while !self.sym(')'){values.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}self.tuple_literal(values)?}else{self.expect(')')?;e}}}else if let Kind::Integer(n)=self.peek(){let n=n.clone();self.i+=1;Expr::Integer(n)}else if let Kind::String(s)=self.peek(){let s=s.clone();self.i+=1;Expr::StringLit(s)}else if matches!(self.peek(),Kind::Word(w) if w=="cfg") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;let pred=self.parse_cfg_pred()?;self.expect(')')?;Expr::Bool(self.config.eval_cfg(&pred))}else if matches!(self.peek(),Kind::Word(w) if w=="env") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;let Kind::String(key)=self.peek().clone() else {return Err(self.err("env! expects a string literal key"));};self.i+=1;self.expect(')')?;let val=self.config.env_vars.get(&key).cloned().or_else(||std::env::var(&key).ok()).ok_or_else(||self.err(&format!("environment variable '{key}' not defined at compile time")))?;Expr::StringLit(val)}else if matches!(self.peek(),Kind::Word(w) if w=="option_env") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;let Kind::String(key)=self.peek().clone() else {return Err(self.err("option_env! expects a string literal key"));};self.i+=1;self.expect(')')?;if let Some(val)=self.config.env_vars.get(&key).cloned().or_else(||std::env::var(&key).ok()){Expr::Call("Option::Some".into(),vec![Expr::StringLit(val)])}else{self.temp_counter+=1;let on=format!("$oe_{}",self.temp_counter);Expr::Block(vec![Stmt::Let(on.clone(),Some("Option<&str>".into()),Expr::Path("Option".into(),"None".into()))],Some(Box::new(Expr::Name(on))))}}else if matches!(self.peek(),Kind::Word(w) if w=="concat") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;let mut s=String::new();while !self.sym(')'){let arg_e=self.expr(0,depth+1)?;match arg_e{Expr::StringLit(lit)=>s.push_str(&lit),Expr::Integer(lit)=>s.push_str(&lit),Expr::Bool(b)=>s.push_str(if b{"true"}else{"false"}),_=>return Err(self.err("concat! expects literal arguments")),}if !self.sym(','){self.expect(')')?;break;}}Expr::StringLit(s)}else if matches!(self.peek(),Kind::Word(w) if w=="stringify") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;let mut depth_p=1usize;let mut parts=Vec::new();while self.i<self.tokens.len(){match &self.tokens[self.i].kind{Kind::Symbol('(')=>{depth_p+=1;parts.push("(".to_string());self.i+=1;},Kind::Symbol(')')=>{depth_p-=1;self.i+=1;if depth_p==0{break;}parts.push(")".to_string());},Kind::Word(w)=>{parts.push(w.clone());self.i+=1;},Kind::Integer(n)=>{parts.push(n.clone());self.i+=1;},Kind::String(st)=>{parts.push(format!("\"{st}\""));self.i+=1;},Kind::Symbol(c)=>{parts.push(c.to_string());self.i+=1;},Kind::Compare(op)|Kind::Logical(op)=>{parts.push(op.clone());self.i+=1;},Kind::ColonColon=>{parts.push("::".to_string());self.i+=1;},Kind::Arrow=>{parts.push("->".to_string());self.i+=1;},Kind::FatArrow=>{parts.push("=>".to_string());self.i+=1;},Kind::DotDot=>{parts.push("..".to_string());self.i+=1;},Kind::DotDotEq=>{parts.push("..=".to_string());self.i+=1;},_=>{self.i+=1;}}}Expr::StringLit(parts.join(" "))}else if matches!(self.peek(),Kind::Word(w) if w=="line") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){let ln=self.tokens.get(self.i).map(|t|t.start).unwrap_or(0);self.i+=2;self.expect('(')?;self.expect(')')?;let line_num=self.source[..ln.min(self.source.len())].bytes().filter(|&b|b==b'\n').count()+1;Expr::Integer(format!("{line_num}u32"))}else if matches!(self.peek(),Kind::Word(w) if w=="column") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;self.expect(')')?;Expr::Integer("1u32".into())}else if matches!(self.peek(),Kind::Word(w) if w=="file") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;self.expect(')')?;Expr::StringLit(self.config.base_dir.as_ref().map(|p|p.display().to_string()).unwrap_or_else(||"main.rs".into()))}else if matches!(self.peek(),Kind::Word(w) if w=="module_path") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;self.expect(')')?;Expr::StringLit("crate".into())}else if matches!(self.peek(),Kind::Word(w) if w=="include_str") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;let Kind::String(rel)=self.peek().clone() else {return Err(self.err("include_str! expects a string literal path"));};self.i+=1;self.expect(')')?;let resolved=if let Some(rest)=rel.strip_prefix("$OUT_DIR/") {let out=self.config.env_vars.get("OUT_DIR").ok_or_else(||self.err("OUT_DIR not defined for include_str!"))?;std::path::PathBuf::from(out).join(rest)}else if let Some(ref base)=self.config.base_dir {base.join(&rel)}else{std::path::PathBuf::from(&rel)};let text=std::fs::read_to_string(&resolved).map_err(|e|self.err(&format!("include_str!('{}'): {e}",resolved.display())))?;if let Ok(c)=std::fs::canonicalize(&resolved){self.included_files.push(c);}else{self.included_files.push(resolved);}Expr::StringLit(text)}else if matches!(self.peek(),Kind::Word(w) if w=="format") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('(')?;let Kind::String(fmt)=self.peek().clone() else {return Err(self.err("format! expects a string literal format"));};self.i+=1;let mut fargs=Vec::new();while self.sym(','){if *self.peek()==Kind::Symbol(')'){break;}fargs.push(self.expr(0,depth+1)?);}self.expect(')')?;Expr::Format(fmt,fargs)}else if matches!(self.peek(),Kind::Word(w) if matches!(w.as_str(),"write"|"writeln")) && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){let is_ln=matches!(self.peek(),Kind::Word(w) if w=="writeln");self.i+=2;self.expect('(')?;let dst=self.expr(0,depth+1)?;self.expect(',')?;let Kind::String(mut fmt)=self.peek().clone() else {return Err(self.err("write!/writeln! expects a string literal format"));};self.i+=1;if is_ln { fmt.push('\n'); }let mut fargs=Vec::new();while self.sym(','){if *self.peek()==Kind::Symbol(')'){break;}fargs.push(self.expr(0,depth+1)?);}self.expect(')')?;self.temp_counter+=1;let wn=format!("$wr_s_{}",self.temp_counter);let rn=format!("$wr_r_{}",self.temp_counter);Expr::Block(vec![Stmt::Let(wn.clone(),None,Expr::Format(fmt,fargs)),Stmt::Let(rn.clone(),None,Expr::MethodCall(Box::new(dst),"write_str".into(),vec![Expr::MethodCall(Box::new(Expr::Name(wn)),"as_str".into(),vec![])]))],Some(Box::new(Expr::Name(rn))))}else if matches!(self.peek(),Kind::Word(w) if w=="vec") && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')){self.i+=2;self.expect('[')?;if self.sym(']'){Expr::Call("$vec_lit".into(),vec![])}else{let first=self.expr(0,depth+1)?;if self.sym(';'){let count=self.expr(0,depth+1)?;self.expect(']')?;Expr::Call("$vec_rep".into(),vec![first,count])}else{let mut items=vec![first];while !self.sym(']'){self.expect(',')?;if self.sym(']'){break;}items.push(self.expr(0,depth+1)?);}Expr::Call("$vec_lit".into(),items)}}}else{let mut n=self.name()?;let mut path_segments=Vec::new();while self.eat(Kind::ColonColon){if self.eat(Kind::Compare("<".into())){let args=self.parse_generic_args(0)?;if let Some(last)=path_segments.last_mut(){*last=format!("{last}<{}>",args.join(","));}else{n=format!("{n}<{}>",args.join(","));}}else{path_segments.push(self.name()?);}}if !path_segments.is_empty(){if n=="Box" && path_segments.len()==1 && path_segments[0]=="new" {self.expect('(')?;let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}Expr::Call("$box_new".into(),args)}else{let full=format!("{n}::{}",path_segments.join("::"));if self.sym('!'){if self.sym('['){self.skip_balanced('[',']')?;}else if self.sym('('){self.skip_balanced('(',')')?;}else if self.sym('{'){self.skip_balanced('{','}')?;}Expr::Record("$Unit".into(),vec![("_u".into(),Expr::Integer("0i32".into()))])}else if self.sym('('){let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}Expr::Call(full,args)}else if *self.peek()==Kind::Symbol('{') && (self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::DotDot) || self.tokens.get(self.i+2).is_some_and(|t|t.kind==Kind::Symbol(':')) || (matches!(self.tokens.get(self.i+1).map(|t|&t.kind),Some(Kind::Word(_))) && self.tokens.get(self.i+2).is_some_and(|t|t.kind==Kind::Symbol(',')) && matches!(self.tokens.get(self.i+3).map(|t|&t.kind),Some(Kind::Word(_)|Kind::Symbol('}')|Kind::DotDot)))) {self.i+=1;let mut fields=Vec::new();while !self.sym('}'){if self.eat(Kind::DotDot){let base=self.expr(0,depth+1)?;fields.push(("..".into(),base));self.expect('}')?;break;}let field=self.field()?;let val=if self.sym(':'){self.expr(0,depth+1)?}else{Expr::Name(field.clone())};fields.push((field,val));if !self.sym(','){self.expect('}')?;break;}}Expr::Record(full,fields)}else{let last=path_segments.pop().unwrap();let head=if path_segments.is_empty(){n}else{format!("{n}::{}",path_segments.join("::"))};Expr::Path(head,last)}}}else if self.sym('!'){if self.sym('['){self.skip_balanced('[',']')?;}else if self.sym('('){self.skip_balanced('(',')')?;}else if self.sym('{'){self.skip_balanced('{','}')?;}if self.sym('('){let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}Expr::Call(format!("$mac_{n}"),args)}else{Expr::Record("$Unit".into(),vec![("_u".into(),Expr::Integer("0i32".into()))])}}else if self.sym('('){let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}{let n=match n.as_str(){"Some"=>"Option::Some".to_string(),"Ok"=>"Result::Ok".to_string(),"Err"=>"Result::Err".to_string(),_=>n};let n=if matches!(n.as_str(),"blitz_file_write"|"blitz_file_read"|"blitz_get_cmdline"|"blitz_clock_ns"|"blitz_get_env"|"blitz_stdin_read"|"blitz_fs_remove"|"blitz_fs_mkdir"|"blitz_exec_cmd"|"blitz_sys_op"|"blitz_fn_addr"){if self.unsafe_depth==0{return Err(self.err("OS intrinsics require unsafe"));}format!("$os_{}",n.strip_prefix("blitz_").unwrap())}else if matches!(n.as_str(),"blitz_alloc"|"blitz_free"|"blitz_load_u64"|"blitz_store_u64"|"blitz_alloc_bytes"|"blitz_free_bytes"|"blitz_load_i8"|"blitz_store_i8"|"blitz_load_u8"|"blitz_store_u8"|"blitz_load_i16"|"blitz_store_i16"|"blitz_load_u16"|"blitz_store_u16"|"blitz_load_i32"|"blitz_store_i32"|"blitz_load_u32"|"blitz_store_u32"|"blitz_load_i64"|"blitz_store_i64"|"blitz_load_isize"|"blitz_store_isize"|"blitz_load_usize"|"blitz_store_usize"|"blitz_load_f32"|"blitz_store_f32"|"blitz_load_f64"|"blitz_store_f64"){if self.unsafe_depth==0{return Err(self.err("heap intrinsics require unsafe"));}format!("$heap${n}")}else{if self.unsafe_depth==0{self.safe_calls.push(n.clone());}n};Expr::Call(n,args)}}else if self.sym('.') {let field=self.field()?;if self.eat(Kind::ColonColon){if !self.eat(Kind::Compare("<".into())){return Err(self.err("expected turbofish <...> after ::"));}let targs=self.parse_generic_args(0)?;self.expect('(')?;let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}Expr::MethodCall(Box::new(Expr::Name(n)),format!("{field}::<{}>",targs.join(",")),args)}else if self.sym('('){if matches!(field.as_str(),"add"|"sub"|"offset") && self.unsafe_depth>0 {let offset=self.expr(0,depth+1)?;self.expect(')')?;Expr::Call(format!("$pointer_{field}"),vec![Expr::Name(n),offset])}else{let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}Expr::MethodCall(Box::new(Expr::Name(n)),field,args)}}else if field=="await"{Expr::MethodCall(Box::new(Expr::Name(n)),"$await".into(),vec![])}else{let mut field=field;while *self.peek()==Kind::Symbol('.') && self.tokens.get(self.i+2).map(|t|&t.kind)!=Some(&Kind::Symbol('(')) && self.tokens.get(self.i+2).map(|t|&t.kind)!=Some(&Kind::ColonColon) {self.i+=1;field.push('.');field.push_str(&self.field()?);}Expr::Field(n,field)}} else if self.sym('['){if self.eat(Kind::DotDot){let end_e=if *self.peek()==Kind::Symbol(']'){Expr::MethodCall(Box::new(Expr::Name(n.clone())),"len".into(),vec![])}else{self.expr(0,depth+1)?};self.expect(']')?;Expr::MethodCall(Box::new(Expr::Name(n)),"slice".into(),vec![Expr::Integer("0usize".into()),Expr::Cast(Box::new(end_e),"usize".into())])}else{let index=self.expr(0,depth+1)?;self.expect(']')?;match index{Expr::Call(ref cname,mut cargs) if cname=="$range_excl" && cargs.len()==2=>{let e=cargs.pop().unwrap();let s=cargs.pop().unwrap();Expr::MethodCall(Box::new(Expr::Name(n)),"slice".into(),vec![Expr::Cast(Box::new(s),"usize".into()),Expr::Cast(Box::new(e),"usize".into())])},Expr::Call(ref cname,mut cargs) if cname=="$range_from" && cargs.len()==1=>{let s=cargs.pop().unwrap();Expr::MethodCall(Box::new(Expr::Name(n.clone())),"slice".into(),vec![Expr::Cast(Box::new(s),"usize".into()),Expr::MethodCall(Box::new(Expr::Name(n)),"len".into(),vec![])])},index=>{let mut indices=vec![index];while self.sym('['){indices.push(self.expr(0,depth+1)?);self.expect(']')?;}Expr::Index(n,indices)}}}}else if *self.peek()==Kind::Symbol('{') && (self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::DotDot) || self.tokens.get(self.i+2).is_some_and(|t|t.kind==Kind::Symbol(':')) || (matches!(self.tokens.get(self.i+1).map(|t|&t.kind),Some(Kind::Word(_))) && ((self.tokens.get(self.i+2).is_some_and(|t|t.kind==Kind::Symbol(',')) && matches!(self.tokens.get(self.i+3).map(|t|&t.kind),Some(Kind::Word(_)|Kind::Symbol('}')|Kind::DotDot))) || (self.tokens.get(self.i+2).is_some_and(|t|t.kind==Kind::Symbol('}')) && n.chars().next().is_some_and(char::is_uppercase))))) {self.i+=1;let mut fields=Vec::new();while !self.sym('}'){if self.eat(Kind::DotDot){let base=self.expr(0,depth+1)?;fields.push(("..".into(),base));self.expect('}')?;break;}let field=self.field()?;let val=if self.sym(':'){self.expr(0,depth+1)?}else{Expr::Name(field.clone())};fields.push((field,val));if !self.sym(','){self.expect('}')?;break;}}Expr::Record(n,fields)}else if n=="None"{Expr::Path("Option".into(),"None".into())}else{Expr::Name(n)}};
        loop {
            if self.sym('?') {
                lhs=Expr::Try(Box::new(lhs));
                continue;
            }
            if self.sym('[') {
                if self.eat(Kind::DotDot) {
                    let end_e = if *self.peek()==Kind::Symbol(']') { Expr::MethodCall(Box::new(lhs.clone()),"len".into(),vec![]) } else { self.expr(0,depth+1)? };
                    self.expect(']')?;
                    lhs=Expr::MethodCall(Box::new(lhs),"slice".into(),vec![Expr::Integer("0usize".into()),Expr::Cast(Box::new(end_e),"usize".into())]);
                    continue;
                }
                let idx=self.expr(0,depth+1)?;
                self.expect(']')?;
                lhs=match idx {
                    Expr::Call(ref cname, mut cargs) if cname=="$range_excl" && cargs.len()==2 => {
                        let e=cargs.pop().unwrap(); let s=cargs.pop().unwrap();
                        Expr::MethodCall(Box::new(lhs),"slice".into(),vec![Expr::Cast(Box::new(s),"usize".into()),Expr::Cast(Box::new(e),"usize".into())])
                    }
                    Expr::Call(ref cname, mut cargs) if cname=="$range_from" && cargs.len()==1 => {
                        let s=cargs.pop().unwrap();
                        let len_e=Expr::MethodCall(Box::new(lhs.clone()),"len".into(),vec![]);
                        Expr::MethodCall(Box::new(lhs),"slice".into(),vec![Expr::Cast(Box::new(s),"usize".into()),len_e])
                    }
                    other => Expr::MethodCall(Box::new(lhs),"$index".into(),vec![other]),
                };
                continue;
            }
            if self.sym('.') {
                let method=self.field()?;
                if self.eat(Kind::ColonColon) {
                    if !self.eat(Kind::Compare("<".into())) { return Err(self.err("expected turbofish <...> after ::")); }
                    let targs=self.parse_generic_args(0)?;
                    self.expect('(')?;
                    let mut args=Vec::new();
                    while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}
                    lhs=Expr::MethodCall(Box::new(lhs),format!("{method}::<{}>",targs.join(",")),args);
                    continue;
                }
                if self.sym('(') {
                    let mut args=Vec::new();
                    while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}
                    lhs=Expr::MethodCall(Box::new(lhs),method,args);
                    continue;
                } else if method == "await" {
                    lhs=Expr::MethodCall(Box::new(lhs),"$await".into(),vec![]);
                    continue;
                } else {
                    lhs=Expr::MethodCall(Box::new(lhs),format!("$field${method}"),vec![]);
                    continue;
                }
            }
            if min==0 && (self.eat(Kind::DotDotEq) || self.eat(Kind::DotDot)) {
                let incl = self.tokens[self.i-1].kind == Kind::DotDotEq;
                if !incl && matches!(self.peek(), Kind::Symbol(')' | ']' | ',' | ';')) {
                    lhs = Expr::Call("$range_from".into(), vec![lhs]);
                    continue;
                }
                let rhs = self.expr(1,depth+1)?;
                lhs = Expr::Call(if incl{"$range_incl"}else{"$range_excl"}.into(),vec![lhs,rhs]);
                continue;
            }
            if min<=10 && self.word("as"){lhs=Expr::Cast(Box::new(lhs),self.name()?);continue;}if let Kind::Logical(op)=self.peek(){let p=if op=="||"{1}else{2};if min>p{break;}let op=op.clone();self.i+=1;let rhs=self.expr(p+1,depth+1)?;lhs=Expr::Logical(op,Box::new(lhs),Box::new(rhs));continue;}if let Kind::Compare(op)=self.peek(){if min>3{break;}if matches!(lhs,Expr::Compare(..)){return Err(self.err("chained comparisons are unsupported"));}let op=op.clone();self.i+=1;let rhs=self.expr(4,depth+1)?;lhs=Expr::Compare(op,Box::new(lhs),Box::new(rhs));continue;}let (op,p)=match self.peek(){Kind::Symbol(c @ '|')=>(*c,4),Kind::Symbol(c @ '^')=>(*c,5),Kind::Symbol(c @ '&')=>(*c,6),Kind::Symbol(c @ ('<'|'>'))=>(*c,7),Kind::Symbol(c @ ('+'|'-'))=>(*c,8),Kind::Symbol(c @ ('*'|'/'|'%'))=>(*c,9),_=>break};if p<min{break;}self.i+=1;let rhs=self.expr(p+1,depth+1)?;lhs=Expr::Binary(op,Box::new(lhs),Box::new(rhs));}Ok(lhs)
    }
    fn statement_block(&mut self,depth:u16)->Result<Vec<Stmt>,String>{
        self.expect('{')?;let mut body=Vec::new();
        while !self.sym('}') {if let Some(stmt)=self.statement(depth+1)?{body.push(stmt);body.append(&mut self.pending);}else{let e=self.expr(0,0)?;self.expect(';')?;body.push(Stmt::Expr(e));}}
        Ok(body)
    }
    fn conditional_statement(&mut self,depth:u16)->Result<Stmt,String>{
        if depth>128{return Err(self.err("statement nesting limit exceeded"));}
        if self.word("let") {
            let pi=self.match_patterns()?;let pats=pi.pats;
            self.expect('=')?;
            let scrut=self.expr(0,0)?;
            let yes=wrap_stmt_body(&pi.wraps,self.statement_block(depth)?);
            let no=if self.word("else"){if self.word("if"){vec![self.conditional_statement(depth+1)?]}else{self.statement_block(depth)?}}else{Vec::new()};
            return Ok(Stmt::Match(scrut,vec![(pats,yes),(vec![MatchPat::Wildcard],no)]));
        }
        let cond=self.expr(0,0)?;let yes=self.statement_block(depth)?;
        let no=if self.word("else"){if self.word("if"){vec![self.conditional_statement(depth+1)?]}else{self.statement_block(depth)?}}else{Vec::new()};
        Ok(Stmt::If(cond,yes,no))
    }
    fn statement(&mut self,depth:u16)->Result<Option<Stmt>,String>{
        if depth>128{return Err(self.err("statement nesting limit exceeded"));}
        if self.sym(';') { return Ok(Some(Stmt::If(Expr::Bool(false),vec![],vec![]))); }
        if *self.peek()==Kind::Symbol('#') {
            let saved_attr=self.i;
            let attrs=self.parse_outer_attrs()?;
            let cfg_active=attrs.cfg_active;
            if !cfg_active {
                if self.sym('{') {
                    self.skip_balanced('{', '}')?;
                    let _ = self.sym(';');
                } else {
                    while !matches!(self.peek(), Kind::Symbol(';') | Kind::Symbol('}') | Kind::Eof) {
                        if self.sym('(') { self.skip_balanced('(', ')')?; }
                        else if self.sym('[') { self.skip_balanced('[', ']')?; }
                        else if self.sym('{') { self.skip_balanced('{', '}')?; break; }
                        else { self.i += 1; }
                    }
                    let _ = self.sym(';');
                }
                return Ok(Some(Stmt::If(Expr::Bool(false),vec![],vec![])));
            }
            let pending_len=self.pending.len();
            let safe_len=self.safe_calls.len();
            if let Some(s)=self.statement(depth+1)? {
                if !cfg_active {
                    self.pending.truncate(pending_len);
                    self.safe_calls.truncate(safe_len);
                    return Ok(Some(Stmt::If(Expr::Bool(false),vec![],vec![])));
                }
                return Ok(Some(s));
            } else {
                let e=self.expr(0,0)?;
                if self.sym(';') {
                    if !cfg_active {
                        self.pending.truncate(pending_len);
                        self.safe_calls.truncate(safe_len);
                        return Ok(Some(Stmt::If(Expr::Bool(false),vec![],vec![])));
                    }
                    return Ok(Some(Stmt::Expr(e)));
                }
                // Tail expression with `#[cfg(...)]` (e.g. `#[cfg(not(...))] { expr }`)
                self.pending.truncate(pending_len);
                self.safe_calls.truncate(safe_len);
                if cfg_active {
                    // Leave the expression tokens for the caller's tail-expression path.
                    let after_attrs = {
                        self.i = saved_attr;
                        let _ = self.parse_outer_attrs()?;
                        self.i
                    };
                    self.i = after_attrs;
                    return Ok(None);
                }
                return Ok(Some(Stmt::If(Expr::Bool(false),vec![],vec![])));
            }
        }
        if matches!(self.peek(), Kind::Word(w) if w == "fn") {
            let (inner_fn, _) = self.function(None, &[], false)?;
            let cparams = inner_fn.params.into_iter().map(|(n, t)| (n, Some(t))).collect();
            return Ok(Some(Stmt::Let(
                inner_fn.name,
                None,
                Expr::Closure {
                    is_move: false,
                    params: cparams,
                    ret: inner_fn.result,
                    statements: inner_fn.statements,
                    tail: inner_fn.tail.map(Box::new),
                },
            )));
        }
        if matches!(self.peek(),Kind::Word(w) if w=="if") {
            let saved=self.i;let pending=self.pending.len();self.i+=1;
            match self.conditional_statement(depth){Ok(stmt)=>{self.sym(';');return Ok(Some(stmt));},Err(_)=>{self.i=saved;self.pending.truncate(pending);}}
        }
        if matches!(self.peek(),Kind::Word(w) if w=="match") {
            let saved=self.i;let pending=self.pending.len();self.i+=1;
            let attempt=(||->Result<Stmt,String>{
                let scrut=self.expr(0,0)?;
                self.expect('{')?;
                let mut arms=Vec::new();
                while !self.sym('}') {
                    let pi=self.match_patterns()?;let pats=pi.pats;
                    if !self.eat(Kind::FatArrow){return Err(self.err("expected '=>' in match arm"));}
                    let body=if *self.peek()==Kind::Symbol('{'){
                        let b=self.statement_block(depth+1)?;
                        self.sym(',');
                        b
                    }else{
                        let s=if self.word("return"){
                            let e=if matches!(self.peek(),Kind::Symbol(','|'}'|';')){None}else{Some(self.expr(0,0)?)};
                            self.sym(';');
                            vec![Stmt::Return(e)]
                        }else if self.word("break"){
                            let lbl=self.lifetime();
                            self.sym(';');
                            vec![if let Some(l)=lbl{Stmt::BreakLabel(l)}else{Stmt::Break}]
                        }else if self.word("continue"){
                            let lbl=self.lifetime();
                            self.sym(';');
                            vec![if let Some(l)=lbl{Stmt::ContinueLabel(l)}else{Stmt::Continue}]
                        }else if let Some(st)=self.statement(depth+1)?{vec![st]}else{let e=self.expr(0,0)?;vec![Stmt::Expr(e)]};
                        if !self.sym(',') && *self.peek()!=Kind::Symbol('}') { return Err(self.err("expected ',' or '}' after match arm")); }
                        s
                    };
                    arms.push((pats,wrap_stmt_body(&pi.wraps,body)));
                }
                if arms.is_empty(){return Err(self.err("match requires at least one arm"));}
                Ok(Stmt::Match(scrut,arms))
            })();
            match attempt {
                Ok(stmt)=>{
                    if self.sym(';') || *self.peek()!=Kind::Symbol('}') {
                        return Ok(Some(stmt));
                    }
                    // If the match is the tail expression of a function (followed directly by '}'),
                    // backtrack unless it uses statement blocks.
                    let has_stmt_only=matches!(&stmt,Stmt::Match(_,arms) if arms.iter().all(|(_,b)|b.len()!=1 || !matches!(b[0],Stmt::Expr(_))));
                    if has_stmt_only { return Ok(Some(stmt)); }
                    self.i=saved;self.pending.truncate(pending);
                }
                Err(_)=>{self.i=saved;self.pending.truncate(pending);}
            }
        }
        if matches!(self.peek(),Kind::Word(w) if matches!(w.as_str(),"print"|"println"|"eprint"|"eprintln"))
            && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!'))
        {
            let Kind::Word(macro_name)=self.peek().clone() else {unreachable!()};
            self.i+=2;
            let stderr=macro_name.starts_with('e');
            let newline=macro_name.ends_with("ln");
            self.expect('(')?;
            let (format,args)=if self.sym(')') {
                if !newline { return Err(self.err("print!/eprint! requires a format string")); }
                (String::new(),Vec::new())
            } else {
                let Kind::String(fmt)=self.peek().clone() else { return Err(self.err("print macro expects string literal format")); };
                self.i+=1;
                let mut args=Vec::new();
                while self.sym(',') {
                    if *self.peek()==Kind::Symbol(')') { break; }
                    if let Kind::String(s)=self.peek().clone() { self.i+=1; args.push(Expr::StringLit(s)); }
                    else { args.push(self.expr(0,0)?); }
                }
                self.expect(')')?;
                (fmt,args)
            };
            self.expect(';')?;
            return Ok(Some(Stmt::Print{stderr,newline,format,args}));
        }
        if matches!(self.peek(),Kind::Word(w) if matches!(w.as_str(),"assert"|"assert_eq"|"assert_ne"|"debug_assert"|"debug_assert_eq"|"debug_assert_ne"|"panic"|"todo"|"unreachable"))
            && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('!'))
        {
            let Kind::Word(mname)=self.peek().clone() else {unreachable!()};
            let mname=mname.strip_prefix("debug_").unwrap_or(&mname).to_string();
            self.i+=2;
            self.expect('(')?;
            let parse_msg=|p:&mut Self,default_msg:&str|->Result<(String,Vec<Expr>),String>{
                if *p.peek()==Kind::Symbol(')') {
                    Ok((default_msg.to_string(),vec![]))
                } else {
                    let Kind::String(fmt)=p.peek().clone() else { return Err(p.err("expected string literal message")); };
                    p.i+=1;
                    let mut margs=Vec::new();
                    while p.sym(',') {
                        if *p.peek()==Kind::Symbol(')') { break; }
                        if let Kind::String(s)=p.peek().clone() { p.i+=1; margs.push(Expr::StringLit(s)); }
                        else { margs.push(p.expr(0,0)?); }
                    }
                    Ok((fmt,margs))
                }
            };
            let exit_stmt=Stmt::Expr(Expr::Call("$blitz_exit".into(),vec![Expr::Integer("101i32".into())]));
            let stmt=match mname.as_str() {
                "panic"|"todo"|"unreachable" => {
                    let default_msg=match mname.as_str() {
                        "todo"=>"not yet implemented",
                        "unreachable"=>"entered unreachable code",
                        _=>"explicit panic",
                    };
                    let (fmt,margs)=parse_msg(self,default_msg)?;
                    self.expect(')')?;
                    self.expect(';')?;
                    Stmt::If(
                        Expr::Bool(true),
                        vec![
                            Stmt::Print{stderr:true,newline:true,format:format!("panicked: {fmt}"),args:margs},
                            exit_stmt,
                        ],
                        vec![],
                    )
                }
                "assert" => {
                    let cond=self.expr(0,0)?;
                    let (fmt,margs)=if self.sym(',') { parse_msg(self,"assertion failed")? } else { ("assertion failed".into(),vec![]) };
                    self.expect(')')?;
                    self.expect(';')?;
                    Stmt::If(
                        Expr::Not(Box::new(cond)),
                        vec![
                            Stmt::Print{stderr:true,newline:true,format:format!("panicked: {fmt}"),args:margs},
                            exit_stmt,
                        ],
                        vec![],
                    )
                }
                "assert_eq"|"assert_ne" => {
                    let is_eq=mname=="assert_eq";
                    let lhs=self.expr(0,0)?;
                    self.expect(',')?;
                    let rhs=self.expr(0,0)?;
                    let default_msg=if is_eq{"assertion `left == right` failed"}else{"assertion `left != right` failed"};
                    let (fmt,margs)=if self.sym(',') { parse_msg(self,default_msg)? } else { (default_msg.into(),vec![]) };
                    self.expect(')')?;
                    self.expect(';')?;
                    self.temp_counter+=1;
                    let id=self.temp_counter;
                    let ln=format!("$assert_l_{id}");
                    let rn=format!("$assert_r_{id}");
                    let cmp=Expr::Compare(if is_eq{"!="}else{"=="}.into(),Box::new(Expr::Name(ln.clone())),Box::new(Expr::Name(rn.clone())));
                    Stmt::If(
                        Expr::Bool(true),
                        vec![
                            Stmt::Let(ln,None,lhs),
                            Stmt::Let(rn,None,rhs),
                            Stmt::If(
                                cmp,
                                vec![
                                    Stmt::Print{stderr:true,newline:true,format:format!("panicked: {fmt}"),args:margs},
                                    exit_stmt,
                                ],
                                vec![],
                            ),
                        ],
                        vec![],
                    )
                }
                _=>unreachable!(),
            };
            return Ok(Some(stmt));
        }
        if *self.peek()==Kind::Symbol('{'){let saved=self.i;let pending=self.pending.len();if let Ok(body)=self.statement_block(depth){self.sym(';');return Ok(Some(Stmt::If(Expr::Bool(true),body,vec![])));}self.i=saved;self.pending.truncate(pending);}
        if self.word("let"){
            if self.sym('('){let mut names=vec![];while !self.sym(')'){let mutable=self.word("mut");let name=if self.word("_"){None}else{Some(self.name()?)};names.push((name,mutable));if !self.sym(','){self.expect(')')?;break;}}let ty=if self.sym(':'){Some(self.local_type()?)}else{None};self.expect('=')?;let e=self.expr(0,0)?;self.expect(';')?;let temp=format!("$destructure_{}_{}",names.len(),self.i);for (i,(name,mutable)) in names.into_iter().enumerate(){if let Some(name)=name{let e=Expr::Field(temp.clone(),i.to_string());self.pending.push(if mutable{Stmt::LetMut(name,None,e)}else{Stmt::Let(name,None,e)});}}return Ok(Some(Stmt::Let(temp,ty,e)));}
            // Struct destructuring: `let Point { x, y: b, .. } = expr;`
            if matches!(self.peek(), Kind::Word(_)) && self.tokens.get(self.i+1).is_some_and(|t| t.kind == Kind::Symbol('{')) {
                let saved = self.i;
                let sname = self.name()?;
                self.expect('{')?;
                let mut fields: Vec<(String, Option<String>, bool)> = Vec::new();
                while !self.sym('}') {
                    if self.eat(Kind::DotDot) { self.expect('}')?; break; }
                    let mutable = self.word("mut");
                    let fname = self.name()?;
                    if self.sym(':') {
                        let m2 = self.word("mut");
                        let alias = if self.word("_") { None } else { Some(self.name()?) };
                        fields.push((fname, alias, mutable || m2));
                    } else {
                        fields.push((fname.clone(), Some(fname), mutable));
                    }
                    if !self.sym(',') { self.expect('}')?; break; }
                }
                if self.sym('=') {
                    let e = self.expr(0, 0)?;
                    self.expect(';')?;
                    let temp = format!("$sdestr_{}_{}", sname, self.i);
                    for (fname, alias, mutable) in fields {
                        if let Some(bname) = alias {
                            let fe = Expr::Field(temp.clone(), fname);
                            self.pending.push(if mutable { Stmt::LetMut(bname, None, fe) } else { Stmt::Let(bname, None, fe) });
                        }
                    }
                    return Ok(Some(Stmt::Let(temp, None, e)));
                }
                self.i = saved;
            }
            let saved_le = self.i;
            if let Ok(pi) = self.match_patterns() {
                if self.sym('=') {
                    if let Ok(scrut) = self.expr(0, 0) {
                        if self.word("else") {
                            let else_body = self.block_expr(0)?;
                            self.expect(';')?;
                            fn collect_pat_binds(mp: &MatchPat, out: &mut Vec<String>) {
                                match mp {
                                    MatchPat::Bind(b) => out.push(b.clone()),
                                    MatchPat::Enum(_, _, f) | MatchPat::Struct(_, f, _) => {
                                        for (_, opt) in f { if let Some(b) = opt { out.push(b.clone()); } }
                                    }
                                    MatchPat::Guard(inner, _) => collect_pat_binds(inner, out),
                                    _ => {}
                                }
                            }
                            let mut binds = Vec::new();
                            if let Some(first_p) = pi.pats.first() {
                                collect_pat_binds(first_p, &mut binds);
                            }
                            for w in &pi.wraps {
                                if let PWrap::Let(bn, _, _) = w { binds.push(bn.clone()); }
                            }
                            if binds.len() == 1 {
                                let bn = binds.remove(0);
                                let ok_arm = wrap_expr_body(&pi.wraps, Expr::Name(bn.clone()));
                                let m = Expr::Match(Box::new(scrut), vec![(pi.pats, ok_arm), (vec![MatchPat::Wildcard], else_body)]);
                                return Ok(Some(Stmt::Let(bn, None, m)));
                            } else {
                                let unit_e = Expr::Record("$Unit".into(), vec![("_u".into(), Expr::Integer("0i32".into()))]);
                                let ok_arm = wrap_expr_body(&pi.wraps, unit_e);
                                let m = Expr::Match(Box::new(scrut), vec![(pi.pats, ok_arm), (vec![MatchPat::Wildcard], else_body)]);
                                return Ok(Some(Stmt::Expr(m)));
                            }
                        }
                    }
                }
            }
            self.i = saved_le;
            let mutable=self.word("mut");let n=if self.word("_"){self.temp_counter+=1;format!("$wild_{}",self.temp_counter)}else{self.name()?};let ty=if self.sym(':'){Some(self.binding_type()?)}else{None};if self.sym(';'){let def_e=match ty.as_deref(){Some("bool")=>Expr::Bool(false),Some(t @ ("f32"|"f64"))=>Expr::Integer(format!("0.0{t}")),Some(t @ ("i8"|"u8"|"i16"|"u16"|"i32"|"u32"|"i64"|"u64"|"isize"|"usize"))=>Expr::Integer(format!("0{t}")),_=>Expr::Integer("0i32".into())};return Ok(Some(if mutable{Stmt::LetMut(n,ty,def_e)}else{Stmt::Let(n,ty,def_e)}));}self.expect('=')?;let e=self.expr(0,0)?;self.expect(';')?;return Ok(Some(if mutable{Stmt::LetMut(n,ty,e)}else{Stmt::Let(n,ty,e)}));
        }
        if self.word("return"){let e=if self.sym(';'){None}else{let e=self.expr(0,0)?;self.expect(';')?;Some(e)};return Ok(Some(Stmt::Return(e)));}
        if self.word("break"){
            let lbl=self.lifetime();
            self.expect(';')?;
            return Ok(Some(if let Some(l)=lbl{Stmt::BreakLabel(l)}else{Stmt::Break}));
        }
        if self.word("continue"){
            let lbl=self.lifetime();
            self.expect(';')?;
            return Ok(Some(if let Some(l)=lbl{Stmt::ContinueLabel(l)}else{Stmt::Continue}));
        }
        if let Kind::Lifetime(lbl)=self.peek().clone() {
            if self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol(':')) {
                self.i+=2;
                let inner=self.statement(depth+1)?.ok_or_else(||self.err("expected loop, while, or for after loop label"))?;
                let wrapped=match inner {
                    Stmt::While(c,b)=>Stmt::LabeledWhile(lbl,c,b),
                    Stmt::If(Expr::Bool(true),mut block,empty) if empty.is_empty() && matches!(block.last(),Some(Stmt::While(..))) => {
                        if let Some(Stmt::While(c,b))=block.pop() {
                            block.push(Stmt::LabeledWhile(lbl,c,b));
                        }
                        Stmt::If(Expr::Bool(true),block,vec![])
                    }
                    _=>return Err(self.err("loop label only applies to loop, while, or for")),
                };
                return Ok(Some(wrapped));
            }
        }
        if self.word("loop"){let body=self.statement_block(depth)?;return Ok(Some(Stmt::While(Expr::Bool(true),body)));}
        if matches!(self.peek(),Kind::Word(w) if w=="for") {
            let saved=self.i;
            self.i+=1;
            let mut bind_prelude:Vec<Stmt>=Vec::new();
            let _ = self.sym('&');
            let loop_var:Option<String>=if self.sym('(') {
                self.temp_counter+=1;
                let tv=format!("$for_tup_{}",self.temp_counter);
                let mut idx=0usize;
                let mut ok=true;
                while !self.sym(')') {
                    let is_mut=self.word("mut");
                    if self.word("_") {
                        // ignore element
                    } else if let Ok(en)=self.name() {
                        let fe=Expr::Field(tv.clone(),idx.to_string());
                        bind_prelude.push(if is_mut{Stmt::LetMut(en,None,fe)}else{Stmt::Let(en,None,fe)});
                    } else { ok=false; break; }
                    idx+=1;
                    if !self.sym(',') { if self.expect(')').is_err() { ok=false; } break; }
                }
                if ok { Some(tv) } else { None }
            } else if self.word("_") {
                self.temp_counter+=1;
                Some(format!("$for_wild_{}",self.temp_counter))
            } else if self.word("mut") {
                if let Ok(vn)=self.name() {
                    self.temp_counter+=1;
                    let tv=format!("$for_mut_{}",self.temp_counter);
                    bind_prelude.push(Stmt::LetMut(vn,None,Expr::Name(tv.clone())));
                    Some(tv)
                } else { None }
            } else {
                self.name().ok()
            };
            if let Some(var)=loop_var {
                if self.word("in") {
                    let raw_start=self.expr(0,0)?;
                    let (start, range_pair) = match raw_start {
                        Expr::Call(ref cname, mut cargs) if (cname == "$range_excl" || cname == "$range_incl") && cargs.len() == 2 => {
                            let end_e = cargs.pop().unwrap();
                            let start_e = cargs.pop().unwrap();
                            (start_e, Some((cname == "$range_incl", end_e)))
                        }
                        other => (other, None),
                    };
                    let (start, end, inclusive) = if let Some((incl, end_e)) = range_pair {
                        (start, end_e, incl)
                    } else {
                        let range_kind=if self.eat(Kind::DotDotEq){Some(true)}else if self.eat(Kind::DotDot){Some(false)}else{None};
                        let Some(inclusive)=range_kind else {
                            let mut body=bind_prelude;
                            body.extend(self.statement_block(depth)?);
                            return Ok(Some(Stmt::ForIn(var,start,body)));
                        };
                        let end=self.expr(0,0)?;
                        (start, end, inclusive)
                    };
                    let body=self.statement_block(depth)?;
                    self.temp_counter+=1;
                    let id=self.temp_counter;
                    let next_name=format!("$for_next_{id}");
                    let end_name=format!("$for_end_{id}");
                    let mut block=vec![
                        Stmt::LetMut(next_name.clone(),None,start),
                        Stmt::Let(end_name.clone(),None,end),
                    ];
                    if inclusive {
                        let go_name=format!("$for_go_{id}");
                        block.push(Stmt::LetMut(go_name.clone(),Some("bool".into()),Expr::Compare("<=".into(),Box::new(Expr::Name(next_name.clone())),Box::new(Expr::Name(end_name.clone())))));
                        let mut loop_body=vec![
                            Stmt::Let(var,None,Expr::Name(next_name.clone())),
                            Stmt::If(
                                Expr::Compare("==".into(),Box::new(Expr::Name(next_name.clone())),Box::new(Expr::Name(end_name))),
                                vec![Stmt::Assign(go_name.clone(),Expr::Bool(false))],
                                vec![Stmt::Assign(next_name.clone(),Expr::Binary('+',Box::new(Expr::Name(next_name)),Box::new(Expr::Integer("1".into()))))],
                            ),
                        ];
                        loop_body.extend(bind_prelude);
                        loop_body.extend(body);
                        block.push(Stmt::While(Expr::Name(go_name),loop_body));
                    } else {
                        let mut loop_body=vec![
                            Stmt::Let(var,None,Expr::Name(next_name.clone())),
                            Stmt::Assign(next_name.clone(),Expr::Binary('+',Box::new(Expr::Name(next_name.clone())),Box::new(Expr::Integer("1".into())))),
                        ];
                        loop_body.extend(bind_prelude);
                        loop_body.extend(body);
                        block.push(Stmt::While(Expr::Compare("<".into(),Box::new(Expr::Name(next_name)),Box::new(Expr::Name(end_name))),loop_body));
                    }
                    return Ok(Some(Stmt::If(Expr::Bool(true),block,vec![])));
                }
            }
            self.i=saved;
        }
        if self.word("while"){
            if self.word("let") {
                let pi=self.match_patterns()?;let pats=pi.pats;
                self.expect('=')?;
                let scrut=self.expr(0,0)?;
                let body=wrap_stmt_body(&pi.wraps,self.statement_block(depth)?);
                return Ok(Some(Stmt::While(Expr::Bool(true),vec![Stmt::Match(scrut,vec![(pats,body),(vec![MatchPat::Wildcard],vec![Stmt::Break])])])));
            }
            let cond=self.expr(0,0)?;self.expect('{')?;let mut body=Vec::new();while !self.sym('}'){if let Some(stmt)=self.statement(depth+1)?{body.push(stmt);body.append(&mut self.pending);}else{let e=self.expr(0,0)?;self.expect(';')?;body.push(Stmt::Expr(e));}}return Ok(Some(Stmt::While(cond,body)));
        }
        if self.word("mod") {
            let _mn = self.name()?;
            if self.sym('{') { self.skip_balanced('{', '}')?; }
            else { self.expect(';')?; }
            return Ok(Some(Stmt::If(Expr::Bool(false), vec![], vec![])));
        }
        if self.word("trait") || self.word("impl") {
            while !matches!(self.peek(), Kind::Symbol('{') | Kind::Eof) { self.i += 1; }
            if self.sym('{') { self.skip_balanced('{', '}')?; }
            return Ok(Some(Stmt::If(Expr::Bool(false), vec![], vec![])));
        }
        if self.word("struct") {
            let sname = self.name()?;
            let _ = self.parse_generic_params()?;
            let mut fields = Vec::new();
            if self.sym('(') {
                let mut idx = 0usize;
                while !self.sym(')') {
                    let _ = self.parse_outer_attrs()?;
                    let _ = self.parse_pub();
                    let fty = self.local_type()?;
                    fields.push((idx.to_string(), fty));
                    idx += 1;
                    if !self.sym(',') { self.expect(')')?; break; }
                }
                self.expect(';')?;
            } else if self.sym('{') {
                while !self.sym('}') {
                    let _ = self.parse_outer_attrs()?;
                    let _ = self.parse_pub();
                    let fnm = self.name()?;
                    self.expect(':')?;
                    let fty = self.local_type()?;
                    fields.push((fnm, fty));
                    if !self.sym(',') { self.expect('}')?; break; }
                }
            } else {
                self.expect(';')?;
                fields.push(("_u".into(), "i32".into()));
            }
            self.tuples.push(Record { name: sname, type_params: vec![], fields, repr: RecordRepr::Rust, derives: vec![] });
            return Ok(Some(Stmt::If(Expr::Bool(false), vec![], vec![])));
        }
        if self.peek()==&Kind::Word("const".into()) && self.tokens.get(self.i+1).is_some_and(|t|t.kind!=Kind::Word("fn".into())){
            self.i+=1;
            let cn=self.name()?;
            self.expect(':')?;
            let ct=self.local_type()?;
            self.expect('=')?;
            let ce=self.expr(0,0)?;
            self.expect(';')?;
            if let Some(cv) = self.eval_const_usize(&ce) { self.const_ints.insert(cn.clone(), cv); }
            return Ok(Some(Stmt::Let(cn,Some(ct),ce)));
        }
        if matches!(self.peek(),Kind::Word(w) if w=="unsafe"){let saved=self.i;self.i+=1;self.unsafe_depth+=1;let body=self.statement_block(depth);self.unsafe_depth-=1;if let Ok(body)=body{self.sym(';');return Ok(Some(Stmt::If(Expr::Bool(true),body,vec![])));}self.i=saved;}
        if *self.peek()==Kind::Symbol('*') {
            let saved=self.i;self.i+=1;
            if let Ok(n)=self.name(){
                let n=if self.unsafe_depth>0{format!("$unsafe${n}")}else{n};
                if self.sym('='){let e=self.expr(0,0)?;self.expect(';')?;return Ok(Some(Stmt::DerefAssign(n,e)));}
                if let Kind::Compound(op)=self.peek(){let op=*op;self.i+=1;let e=self.expr(0,0)?;self.expect(';')?;return Ok(Some(Stmt::DerefAssign(n.clone(),Expr::Binary(op,Box::new(Expr::Deref(n)),Box::new(e)))));}
            }
            self.i=saved+1;
            if let Ok(place)=self.expr(11,0) {
                if self.sym('=') {
                    let e=self.expr(0,0)?;self.expect(';')?;
                    self.temp_counter+=1;let tmp=format!("$da_{}",self.temp_counter);
                    return Ok(Some(Stmt::If(Expr::Bool(true),vec![Stmt::LetMut(tmp.clone(),None,place),Stmt::DerefAssign(tmp,e)],vec![])));
                }
                if let Kind::Compound(op)=self.peek() {
                    let op=*op;self.i+=1;let e=self.expr(0,0)?;self.expect(';')?;
                    self.temp_counter+=1;let tmp=format!("$da_{}",self.temp_counter);
                    return Ok(Some(Stmt::If(Expr::Bool(true),vec![Stmt::LetMut(tmp.clone(),None,place),Stmt::DerefAssign(tmp.clone(),Expr::Binary(op,Box::new(Expr::Deref(tmp)),Box::new(e)))],vec![])));
                }
            }
            self.i=saved;
        }
        if matches!(self.peek(),Kind::Word(_)) {
            let saved=self.i;
            if let Ok(place)=self.expr(11,0) {
                if let Kind::Compound(op)=self.peek() {
                    let op=*op;self.i+=1;
                    if !matches!(place,Expr::Name(..)|Expr::Field(..)|Expr::Index(..)){return Err(self.err("invalid compound assignment target"));}
                    let rhs=self.expr(0,0)?;self.expect(';')?;
                    return Ok(Some(Stmt::Compound(place,op,rhs)));
                }
                if self.sym('=') {
                    if let Expr::MethodCall(recv, method, args) = place {
                        if args.is_empty() {
                            if let Some(fld) = method.strip_prefix("$field$") {
                                let rhs = self.expr(0,0)?; self.expect(';')?;
                                self.temp_counter+=1; let tmp=format!("$fa_{}",self.temp_counter);
                                return Ok(Some(Stmt::If(Expr::Bool(true),vec![Stmt::LetMut(tmp.clone(),None,*recv),Stmt::FieldAssign(tmp,fld.to_string(),rhs)],vec![])));
                            }
                        }
                    }
                }
            }
            self.i=saved;
        }
        if matches!(self.peek(),Kind::Word(_)) && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('=')){let n=self.name()?;self.expect('=')?;let e=self.expr(0,0)?;self.expect(';')?;return Ok(Some(Stmt::Assign(n,e)));}
        if matches!(self.peek(),Kind::Word(_)) && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('.')) {
            let saved=self.i;
            let n=self.name()?;self.expect('.')?;let mut f=self.field()?;
            while self.sym('.') { f.push('.');f.push_str(&self.field()?); }
            if self.sym('=') {let e=self.expr(0,0)?;self.expect(';')?;return Ok(Some(Stmt::FieldAssign(n,f,e)));}
            self.i=saved;
        }
        if matches!(self.peek(),Kind::Word(_)) && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('[')) {
            let saved=self.i; let n=self.name()?; self.expect('[')?; let index=self.expr(0,0)?; self.expect(']')?;
            let mut indices=vec![index];while self.sym('['){indices.push(self.expr(0,0)?);self.expect(']')?;}if self.sym('='){let value=self.expr(0,0)?;self.expect(';')?;return Ok(Some(Stmt::IndexAssign(n,indices,value)));} self.i=saved;
        }
        Ok(None)
    }
    fn lifetime(&mut self)->Option<String>{if let Kind::Lifetime(n)=self.peek(){let n=n.clone();self.i+=1;Some(n)}else{None}}
    fn signature_type(&mut self, declared:&[String])->Result<(String,Option<String>),String>{
        if self.sym('&'){let lifetime=self.lifetime();if lifetime.as_ref().is_some_and(|n|n!="static"&&n!="_"&&!declared.contains(n)){return Err(self.err("undeclared or unsupported lifetime"));}let m=self.word("mut");let t=self.local_type()?;Ok((format!("&{}{t}",if m{"mut "}else{""}),lifetime))}else{Ok((self.local_type()?,None))}
    }
    fn function(&mut self, impl_target: Option<&str>, impl_type_params: &[(String,Vec<String>)], allow_empty_body: bool)->Result<(Function,bool),String>{
        let fn_start_byte = self.tokens[self.i].start.min(self.source.len());
        let source_line = (self.source[..fn_start_byte].bytes().filter(|&b| b == b'\n').count() + 1) as u32;
        let _is_const = self.word("const");
        let is_async = self.word("async");
        let _is_unsafe = self.word("unsafe");
        if !self.word("fn"){return Err(self.err("expected fn"));}
        let raw_name=self.name()?;
        let name=if let Some(target)=impl_target{format!("{target}::{raw_name}")}else{raw_name};
        let (mut declared,mut lifetime_bounds,fn_type_params)=self.parse_generic_params()?;
        for l in &self.impl_lifetimes {
            if !declared.contains(l) { declared.push(l.clone()); }
        }
        let mut type_params=impl_type_params.to_vec();
        for (tp,bounds) in fn_type_params {
            if !type_params.iter().any(|(t,_)|t==&tp) { type_params.push((tp,bounds)); }
        }
        self.expect('(')?;let mut params=Vec::new();let mut param_lifetimes=Vec::new();let mut mut_param_inits=Vec::new();
        while !self.sym(')'){
            if let Some(target)=impl_target {
                if params.is_empty() {
                    let saved=self.i;
                    if self.sym('&') {
                        let life=self.lifetime();
                        if life.as_ref().is_some_and(|n|n!="static"&&n!="_"&&!declared.contains(n)){return Err(self.err("undeclared or unsupported lifetime"));}
                        let m=self.word("mut");
                        if self.word("self") {
                            params.push(("self".into(),format!("&{}{target}",if m{"mut "}else{""})));
                            param_lifetimes.push(life);
                            if !self.sym(','){self.expect(')')?;break;}
                            continue;
                        }
                        self.i=saved;
                    } else if self.word("mut") {
                        if self.word("self") {
                            params.push(("self".into(),target.into()));
                            param_lifetimes.push(None);
                            if !self.sym(','){self.expect(')')?;break;}
                            continue;
                        }
                        self.i=saved;
                    } else if self.word("self") {
                        params.push(("self".into(),target.into()));
                        param_lifetimes.push(None);
                        if !self.sym(','){self.expect(')')?;break;}
                        continue;
                    }
                }
            }
            let is_mut_param=self.word("mut");
            let n=self.name()?;self.expect(':')?;
            let (mut t,l)=if self.word("impl") {
                let mut bounds=Vec::new();
                loop { if self.lifetime().is_none() { bounds.push(self.parse_trait_bound()?); } if !self.sym('+'){break;} }
                let tp=format!("$Impl{}",type_params.len());
                type_params.push((tp.clone(),bounds));
                (tp,None)
            } else if *self.peek()==Kind::Symbol('&') {
                let saved=self.i;
                self.i+=1;
                let life=self.lifetime();
                let m=self.word("mut");
                if self.word("impl") {
                    if life.as_ref().is_some_and(|n|n!="static"&&n!="_"&&!declared.contains(n)){return Err(self.err("undeclared or unsupported lifetime"));}
                    let mut bounds=Vec::new();
                    loop { if self.lifetime().is_none() { bounds.push(self.parse_trait_bound()?); } if !self.sym('+'){break;} }
                    let tp=format!("$Impl{}",type_params.len());
                    type_params.push((tp.clone(),bounds));
                    (format!("&{}{tp}",if m{"mut "}else{""}),life)
                } else {
                    self.i=saved;
                    self.signature_type(&declared)?
                }
            } else {
                self.signature_type(&declared)?
            };
            if let Some(target)=impl_target { t=replace_self_type(&t,target); }
            if is_mut_param {
                let pn=format!("$pmut_{n}");
                mut_param_inits.push(Stmt::LetMut(n,Some(t.clone()),Expr::Name(pn.clone())));
                params.push((pn,t));
            } else {
                params.push((n,t));
            }
            param_lifetimes.push(l);
            if !self.sym(','){self.expect(')')?;break;}
        }
        let (result,result_lifetime)=if self.eat(Kind::Arrow){let (mut t,l)=self.signature_type(&declared)?;if let Some(target)=impl_target{t=replace_self_type(&t,target);}(Some(t),l)}else{(None,None)};
        self.parse_where_clause(&declared,&mut lifetime_bounds,&mut type_params)?;
        if lifetime_bounds.iter().any(|(a,b)|!declared.contains(a)||!declared.contains(b)){return Err(self.err("undeclared lifetime bound"));}
        if allow_empty_body && self.sym(';') {
            return Ok((Function{name,source_line,is_test:false,test_ignore:false,test_should_panic:false,is_extern_c:false,is_async,type_params,params,result,statements:vec![],tail:None,param_lifetimes,result_lifetime,lifetime_bounds},false));
        }
        self.expect('{')?;let mut statements=mut_param_inits;let mut tail=None;
        while !self.sym('}') {if let Some(stmt)=self.statement(0)? {statements.push(stmt);statements.append(&mut self.pending);}else{let e=self.expr(0,0)?;if self.sym(';'){statements.push(Stmt::Expr(e));}else{while *self.peek()==Kind::Symbol('#') && self.tokens.get(self.i+1).is_some_and(|t|t.kind==Kind::Symbol('[')){let sv=self.i;if let Ok(a)=self.parse_outer_attrs(){if !a.cfg_active{if self.sym('{'){self.skip_balanced('{','}')?;let _=self.sym(';');continue;}else if self.statement(0).is_ok(){continue;}}}self.i=sv;break;}self.expect('}')?;tail=Some(e);break;}}}
        if let Some(target)=impl_target {
            for s in &mut statements { rewrite_self_stmt(s,target); }
            if let Some(e)=&mut tail { rewrite_self_expr(e,target); }
        }
        Ok((Function{name,source_line,is_test:false,test_ignore:false,test_should_panic:false,is_extern_c:false,is_async,type_params,params,result,statements,tail,param_lifetimes,result_lifetime,lifetime_bounds},true))
    }
}
fn replace_self_type(ty:&str,target:&str)->String {
    if ty=="Self" { target.into() }
    else if let Some(rest)=ty.strip_prefix("Self::") { format!("{target}::{rest}") }
    else if let Some(rest)=ty.strip_prefix("&'static ") { format!("&'static {}",replace_self_type(rest,target)) }
    else if let Some(rest)=ty.strip_prefix("&mut ") { format!("&mut {}",replace_self_type(rest,target)) }
    else if let Some(rest)=ty.strip_prefix('&') { format!("&{}",replace_self_type(rest,target)) }
    else if let Some(inner)=ty.strip_prefix("Box<").and_then(|s|s.strip_suffix('>')) { format!("Box<{}>",replace_self_type(inner,target)) }
    else if let Some(open)=ty.find('<') {
        if ty.ends_with('>') {
            let base=&ty[..open];
            let inner=&ty[open+1..ty.len()-1];
            let mut parts=Vec::new(); let mut d=0usize; let mut s=0usize;
            for (idx,ch) in inner.char_indices() {
                match ch { '<'|'('|'['=>d+=1, '>'|')'|']'=>d=d.saturating_sub(1), ',' if d==0=>{parts.push(replace_self_type(inner[s..idx].trim(),target)); s=idx+1;}, _=>{} }
            }
            let last=inner[s..].trim();
            if !last.is_empty() { parts.push(replace_self_type(last,target)); }
            format!("{base}<{}>",parts.join(","))
        } else { ty.into() }
    }
    else { ty.into() }
}
fn rewrite_self_pat(p:&mut MatchPat,target:&str) {
    match p {
        MatchPat::Enum(h,_,_)=>{ if h=="Self" { *h=target.into(); } }
        MatchPat::Struct(h,_,checks)=>{ if h=="Self" { *h=target.into(); } for (_,e) in checks { rewrite_self_expr(e,target); } }
        MatchPat::Guard(inner,guard)=>{ rewrite_self_pat(inner,target); rewrite_self_expr(guard,target); }
        _=>{}
    }
}
fn rewrite_self_expr(e:&mut Expr,target:&str) {
    match e {
        Expr::Record(name,fields)=>{ if name=="Self" { *name=target.into(); } for (_,v) in fields { rewrite_self_expr(v,target); } }
        Expr::Call(name,args)=>{ if let Some(rest)=name.strip_prefix("Self::") { *name=format!("{target}::{rest}"); } for a in args { rewrite_self_expr(a,target); } }
        Expr::Path(head,_)=>{ if head=="Self" { *head=target.into(); } }
        Expr::MethodCall(recv,_,args)=>{ rewrite_self_expr(recv,target); for a in args { rewrite_self_expr(a,target); } }
        Expr::Cast(inner,_)|Expr::Neg(inner)|Expr::Not(inner)|Expr::Repeat(inner,_)|Expr::BorrowTemp(inner,_)|Expr::Try(inner)=>rewrite_self_expr(inner,target),
        Expr::Format(_,args)=>{ for a in args { rewrite_self_expr(a,target); } }
        Expr::Binary(_,a,b)|Expr::Compare(_,a,b)|Expr::Logical(_,a,b)=>{ rewrite_self_expr(a,target); rewrite_self_expr(b,target); }
        Expr::If(c,a,b)=>{ rewrite_self_expr(c,target); rewrite_self_expr(a,target); rewrite_self_expr(b,target); }
        Expr::Match(s,arms)=>{ rewrite_self_expr(s,target); for (pats,b) in arms { for p in pats { rewrite_self_pat(p,target); } rewrite_self_expr(b,target); } }
        Expr::Block(stmts,tail)=>{ for st in stmts { rewrite_self_stmt(st,target); } if let Some(t)=tail { rewrite_self_expr(t,target); } }
        Expr::Array(items)|Expr::Index(_,items)=>{ for x in items { rewrite_self_expr(x,target); } }
        Expr::Closure{params,ret,statements,tail,..}=>{
            for (_,t) in params { if let Some(t)=t { *t=replace_self_type(t,target); } }
            if let Some(r)=ret { *r=replace_self_type(r,target); }
            for st in statements { rewrite_self_stmt(st,target); }
            if let Some(t)=tail { rewrite_self_expr(t,target); }
        }
        _=>{}
    }
}
fn rewrite_self_stmt(s:&mut Stmt,target:&str) {
    match s {
        Stmt::Let(_,ty,e)|Stmt::LetMut(_,ty,e)=>{ if let Some(t)=ty { *t=replace_self_type(t,target); } rewrite_self_expr(e,target); }
        Stmt::Assign(_,e)|Stmt::DerefAssign(_,e)|Stmt::FieldAssign(_,_,e)|Stmt::Expr(e)=>rewrite_self_expr(e,target),
        Stmt::Compound(p,_,e)=>{ rewrite_self_expr(p,target); rewrite_self_expr(e,target); }
        Stmt::IndexAssign(_,idx,e)=>{ for x in idx { rewrite_self_expr(x,target); } rewrite_self_expr(e,target); }
        Stmt::Return(Some(e))=>rewrite_self_expr(e,target),
        Stmt::While(c,body)|Stmt::LabeledWhile(_,c,body)=>{ rewrite_self_expr(c,target); for st in body { rewrite_self_stmt(st,target); } }
        Stmt::ForIn(_,iter,body)=>{ rewrite_self_expr(iter,target); for st in body { rewrite_self_stmt(st,target); } }
        Stmt::If(c,a,b)=>{ rewrite_self_expr(c,target); for st in a.iter_mut().chain(b) { rewrite_self_stmt(st,target); } }
        Stmt::Match(sc,arms)=>{ rewrite_self_expr(sc,target); for (pats,body) in arms { for p in pats { rewrite_self_pat(p,target); } for st in body { rewrite_self_stmt(st,target); } } }
        Stmt::Print{args,..}=>{ for a in args { rewrite_self_expr(a,target); } }
        _=>{}
    }
}
struct ItemAttrs {
    repr: RecordRepr,
    has_repr: bool,
    has_inline: bool,
    no_mangle: bool,
    is_test: bool,
    test_ignore: bool,
    test_should_panic: bool,
    derives: Vec<String>,
    link_lib: Option<String>,
    cfg_active: bool,
    proc_macro: Option<ProcMacroKind>,
}
impl Default for ItemAttrs {
    fn default() -> Self {
        Self { repr: RecordRepr::Rust, has_repr: false, has_inline: false, no_mangle: false, is_test: false, test_ignore: false, test_should_panic: false, derives: vec![], link_lib: None, cfg_active: true, proc_macro: None }
    }
}
/// Rich (nested) pattern as written in source, lowered to flat `MatchPat`s plus guards and body wrappers.
#[derive(Clone)]
enum RPat { Wild, Bind(String,bool), Lit(MatchPat), Tuple(Vec<RPat>), Enum(String,String,Vec<(String,RPat)>), Struct(String,Vec<(String,RPat)>) }
/// Body wrapper produced by nested pattern lowering.
#[derive(Clone)]
enum PWrap { Let(String,bool,Expr), Match(Expr,MatchPat,Vec<PWrap>) }
struct PatInfo { pats: Vec<MatchPat>, wraps: Vec<PWrap>, alts: Vec<(MatchPat, Vec<PWrap>)> }
fn pat_field_of(e:&Expr,f:&str)->Expr{
    match e {
        Expr::Name(n)=>Expr::Field(n.clone(),f.into()),
        Expr::Field(n,p)=>Expr::Field(n.clone(),format!("{p}.{f}")),
        other=>Expr::MethodCall(Box::new(other.clone()),format!("$field${f}"),vec![]),
    }
}
fn pat_and_all(mut v:Vec<Expr>)->Expr{
    let mut acc=v.remove(0);
    for e in v { acc=Expr::Logical("&&".into(),Box::new(acc),Box::new(e)); }
    acc
}
fn pat_lit_expr(lp:&MatchPat)->Option<Expr>{
    match lp {
        MatchPat::Int(n,neg)=>Some(if *neg{Expr::Neg(Box::new(Expr::Integer(n.clone())))}else{Expr::Integer(n.clone())}),
        MatchPat::Str(s)=>Some(Expr::StringLit(s.clone())),
        MatchPat::Bool(b)=>Some(Expr::Bool(*b)),
        _=>None,
    }
}
fn pat_lit_cond(e:&Expr,lp:&MatchPat)->Expr{
    if let MatchPat::Range(s,sn,en,enn,incl)=lp {
        let lo=if *sn{Expr::Neg(Box::new(Expr::Integer(s.clone())))}else{Expr::Integer(s.clone())};
        let hi=if *enn{Expr::Neg(Box::new(Expr::Integer(en.clone())))}else{Expr::Integer(en.clone())};
        let c1=Expr::Compare(">=".into(),Box::new(e.clone()),Box::new(lo));
        let c2=Expr::Compare((if *incl{"<="}else{"<"}).into(),Box::new(e.clone()),Box::new(hi));
        return Expr::Logical("&&".into(),Box::new(c1),Box::new(c2));
    }
    Expr::Compare("==".into(),Box::new(e.clone()),Box::new(pat_lit_expr(lp).unwrap_or(Expr::Bool(true))))
}
fn pat_has_bindings(mp:&MatchPat)->bool{
    match mp {
        MatchPat::Bind(_)=>true,
        MatchPat::Enum(_,_,b)|MatchPat::Struct(_,b,_)=>b.iter().any(|(_,x)|x.is_some()),
        MatchPat::Guard(i,_)=>pat_has_bindings(i),
        _=>false,
    }
}
/// Marker for compiler-synthesized pattern guards: `true && cond` (trusted for exhaustiveness).
pub fn is_trusted_guard(g:&Expr)->bool{
    matches!(g,Expr::Bool(true)) || matches!(g,Expr::Logical(op,a,_) if op=="&&" && matches!(**a,Expr::Bool(true)))
}
fn wrap_expr_body(wraps:&[PWrap],body:Expr)->Expr{
    let mut b=body;
    for w in wraps.iter().rev() {
        b=match w {
            PWrap::Let(n,m,e)=>Expr::Block(vec![if *m{Stmt::LetMut(n.clone(),None,e.clone())}else{Stmt::Let(n.clone(),None,e.clone())}],Some(Box::new(b))),
            PWrap::Match(e,mp,inner)=>{
                let ib=wrap_expr_body(inner,b);
                Expr::Match(Box::new(e.clone()),vec![(vec![MatchPat::Guard(Box::new(mp.clone()),Box::new(Expr::Bool(true)))],ib)])
            }
        };
    }
    b
}
fn wrap_stmt_body(wraps:&[PWrap],body:Vec<Stmt>)->Vec<Stmt>{
    let mut b=body;
    for w in wraps.iter().rev() {
        b=match w {
            PWrap::Let(n,m,e)=>{let mut v=vec![if *m{Stmt::LetMut(n.clone(),None,e.clone())}else{Stmt::Let(n.clone(),None,e.clone())}];v.extend(b);v}
            PWrap::Match(e,mp,inner)=>{
                let ib=wrap_stmt_body(inner,b);
                vec![Stmt::Match(e.clone(),vec![(vec![MatchPat::Guard(Box::new(mp.clone()),Box::new(Expr::Bool(true)))],ib)])]
            }
        };
    }
    b
}
fn subst_pat_names(e:Expr,map:&std::collections::HashMap<String,Expr>)->Expr{
    let r=|x:Box<Expr>|Box::new(subst_pat_names(*x,map));
    match e {
        Expr::Name(n)=>map.get(&n).cloned().unwrap_or(Expr::Name(n)),
        Expr::Field(n,p)=>match map.get(&n) { Some(base)=>{let mut cur=base.clone();for seg in p.split('.'){cur=pat_field_of(&cur,seg);}cur}, None=>Expr::Field(n,p) },
        Expr::Binary(op,a,b)=>Expr::Binary(op,r(a),r(b)),
        Expr::Compare(op,a,b)=>Expr::Compare(op,r(a),r(b)),
        Expr::Logical(op,a,b)=>Expr::Logical(op,r(a),r(b)),
        Expr::Not(a)=>Expr::Not(r(a)),
        Expr::Neg(a)=>Expr::Neg(r(a)),
        Expr::Cast(a,t)=>Expr::Cast(r(a),t),
        Expr::BorrowTemp(a,m)=>Expr::BorrowTemp(r(a),m),
        Expr::Borrow(n,m) if map.contains_key(&n)=>Expr::BorrowTemp(Box::new(map[&n].clone()),m),
        Expr::MethodCall(recv,m,args)=>Expr::MethodCall(r(recv),m,args.into_iter().map(|a|subst_pat_names(a,map)).collect()),
        Expr::Call(n,args)=>Expr::Call(n,args.into_iter().map(|a|subst_pat_names(a,map)).collect()),
        Expr::If(c,a,b)=>Expr::If(r(c),r(a),r(b)),
        other=>other,
    }
}
impl Parser {
    fn fresh_pat_name(&mut self)->String{ self.temp_counter+=1; format!("$np_{}",self.temp_counter) }
    fn parse_rpat(&mut self,depth:usize)->Result<RPat,String>{
        if depth>32 { return Err(self.err("pattern nesting limit exceeded")); }
        if self.word("_") { return Ok(RPat::Wild); }
        if self.sym('&') { let _=self.word("mut"); return self.parse_rpat(depth+1); }
        if *self.peek()==Kind::Logical("&&".into()) { self.i+=1; let _=self.word("mut"); return self.parse_rpat(depth+1); }
        if matches!(self.peek(),Kind::Word(w) if w=="ref") { self.i+=1; let _=self.word("mut"); let n=self.name()?; return Ok(RPat::Bind(n,false)); }
        if self.word("mut") { let n=self.name()?; return Ok(RPat::Bind(n,true)); }
        if self.sym('(') {
            if self.sym(')') { return Ok(RPat::Wild); }
            let mut items=Vec::new(); let mut trailing=false;
            loop {
                if self.eat(Kind::DotDot) { items.push(RPat::Wild); } else { items.push(self.parse_rpat(depth+1)?); }
                if self.sym(',') { if self.sym(')') { trailing=true; break; } continue; }
                self.expect(')')?; break;
            }
            if items.len()==1 && !trailing { return Ok(items.pop().unwrap()); }
            return Ok(RPat::Tuple(items));
        }
        if self.word("true") { return Ok(RPat::Lit(MatchPat::Bool(true))); }
        if self.word("false") { return Ok(RPat::Lit(MatchPat::Bool(false))); }
        if *self.peek()==Kind::Symbol('-') || matches!(self.peek(),Kind::Integer(_)) {
            let neg=self.sym('-');
            let Kind::Integer(n)=self.peek().clone() else { return Err(self.err("expected integer pattern after '-'")); };
            self.i+=1;
            if self.eat(Kind::DotDotEq) || self.eat(Kind::DotDot) {
                let inclusive=self.tokens[self.i-1].kind==Kind::DotDotEq;
                let eneg=self.sym('-');
                let Kind::Integer(end_n)=self.peek().clone() else { return Err(self.err("expected end integer in range pattern")); };
                self.i+=1;
                return Ok(RPat::Lit(MatchPat::Range(n,neg,end_n,eneg,inclusive)));
            }
            return Ok(RPat::Lit(MatchPat::Int(n,neg)));
        }
        if let Kind::String(s)=self.peek().clone() { self.i+=1; return Ok(RPat::Lit(MatchPat::Str(s))); }
        let _=self.eat(Kind::ColonColon);
        let mut segs=vec![self.name()?];
        while self.eat(Kind::ColonColon) {
            if self.eat(Kind::Compare("<".into())) {
                let args=self.parse_generic_args(0)?;
                let last=segs.last_mut().unwrap();
                *last=format!("{last}<{}>",args.join(","));
            } else { segs.push(self.name()?); }
        }
        if self.sym('@') { let sub=self.parse_rpat(depth+1)?; let _=sub; return Ok(RPat::Bind(segs.remove(0),false)); }
        let (head,member)=if segs.len()==1 {
            match segs[0].as_str() { "Some"|"None"=>("Option".to_string(),Some(segs[0].clone())), "Ok"|"Err"=>("Result".to_string(),Some(segs[0].clone())), _=>(segs[0].clone(),None) }
        } else { let m=segs.pop().unwrap(); (segs.join("::"),Some(m)) };
        if self.sym('(') {
            let mut subs=Vec::new(); let mut idx=0usize;
            while !self.sym(')') {
                if self.eat(Kind::DotDot) { if !self.sym(','){self.expect(')')?;break;} continue; }
                subs.push((idx.to_string(),self.parse_rpat(depth+1)?)); idx+=1;
                if !self.sym(','){self.expect(')')?;break;}
            }
            return Ok(match member { Some(m)=>RPat::Enum(head,m,subs), None=>RPat::Struct(head,subs) });
        }
        if *self.peek()==Kind::Symbol('{') && (member.is_some() || head.chars().next().is_some_and(char::is_uppercase)) {
            self.i+=1;
            let mut subs=Vec::new();
            while !self.sym('}') {
                if self.eat(Kind::DotDot) { self.expect('}')?; break; }
                let is_ref=matches!(self.peek(),Kind::Word(w) if w=="ref"); if is_ref { self.i+=1; }
                let m=self.word("mut");
                let fname=self.field()?;
                let sp=if self.sym(':') { self.parse_rpat(depth+1)? } else { RPat::Bind(fname.clone(),m) };
                subs.push((fname,sp));
                if !self.sym(','){self.expect('}')?;break;}
            }
            return Ok(match member { Some(m)=>RPat::Enum(head,m,subs), None=>RPat::Struct(head,subs) });
        }
        Ok(match member { Some(m)=>RPat::Enum(head,m,vec![]), None=>RPat::Bind(head,false) })
    }
    fn pat_slot(&mut self,p:RPat,conds:&mut Vec<Expr>,wraps:&mut Vec<PWrap>)->Result<Option<String>,String>{
        match p {
            RPat::Wild=>Ok(None),
            RPat::Bind(n,false)=>Ok(Some(n)),
            other=>{ let np=self.fresh_pat_name(); self.pat_refine(Expr::Name(np.clone()),other,conds,wraps)?; Ok(Some(np)) }
        }
    }
    fn pat_refine(&mut self,e:Expr,p:RPat,conds:&mut Vec<Expr>,wraps:&mut Vec<PWrap>)->Result<(),String>{
        match p {
            RPat::Wild=>{}
            RPat::Bind(n,m)=>wraps.push(PWrap::Let(n,m,e)),
            RPat::Lit(lp)=>conds.push(pat_lit_cond(&e,&lp)),
            RPat::Tuple(items)=>{ for (i,it) in items.into_iter().enumerate() { self.pat_refine(pat_field_of(&e,&i.to_string()),it,conds,wraps)?; } }
            RPat::Struct(_,subs)=>{ for (k,sp) in subs { self.pat_refine(pat_field_of(&e,&k),sp,conds,wraps)?; } }
            p=>{
                let is_enum=matches!(p,RPat::Enum(..));
                let mut ic=Vec::new(); let mut iw=Vec::new();
                let mp=self.pat_lower(p,&mut ic,&mut iw)?;
                if is_enum || !ic.is_empty() {
                    let guarded=if ic.is_empty(){mp.clone()}else{MatchPat::Guard(Box::new(mp.clone()),Box::new(pat_and_all(ic)))};
                    conds.push(Expr::Match(Box::new(e.clone()),vec![(vec![guarded],Expr::Bool(true)),(vec![MatchPat::Wildcard],Expr::Bool(false))]));
                }
                if pat_has_bindings(&mp) || !iw.is_empty() { wraps.push(PWrap::Match(e,mp,iw)); }
            }
        }
        Ok(())
    }
    fn pat_lower(&mut self,p:RPat,conds:&mut Vec<Expr>,wraps:&mut Vec<PWrap>)->Result<MatchPat,String>{
        Ok(match p {
            RPat::Wild=>MatchPat::Wildcard,
            RPat::Bind(n,false)=>MatchPat::Bind(n),
            RPat::Bind(n,true)=>{ let np=self.fresh_pat_name(); wraps.push(PWrap::Let(n,true,Expr::Name(np.clone()))); MatchPat::Bind(np) }
            RPat::Lit(lp)=>lp,
            RPat::Tuple(items)=>{
                if items.iter().all(|x|matches!(x,RPat::Wild)) { MatchPat::Wildcard }
                else { let np=self.fresh_pat_name(); self.pat_refine(Expr::Name(np.clone()),RPat::Tuple(items),conds,wraps)?; MatchPat::Bind(np) }
            }
            RPat::Enum(head,member,subs)=>{
                let mut b=Vec::with_capacity(subs.len());
                for (k,sp) in subs { b.push((k,self.pat_slot(sp,conds,wraps)?)); }
                MatchPat::Enum(head,member,b)
            }
            RPat::Struct(head,subs)=>{
                let mut b=Vec::new(); let mut checks=Vec::new();
                for (k,sp) in subs {
                    if let RPat::Lit(lp)=&sp { if let Some(le)=pat_lit_expr(lp) { checks.push((k,le)); continue; } }
                    b.push((k,self.pat_slot(sp,conds,wraps)?));
                }
                MatchPat::Struct(head,b,checks)
            }
        })
    }
    fn match_patterns(&mut self)->Result<PatInfo,String>{
        let _=self.sym('|');
        let mut alts=Vec::new();
        loop { alts.push(self.parse_rpat(0)?); if !self.sym('|'){break;} }
        let user_guard=if self.word("if") { Some(self.expr(0,0)?) } else { None };
        let mut pats=Vec::new(); let mut wraps=Vec::new();
        let mut alt_pairs=Vec::new();
        for a in alts {
            let mut conds=Vec::new(); let mut w=Vec::new();
            let mp=self.pat_lower(a,&mut conds,&mut w)?;
            let ug=user_guard.clone().map(|g|{
                let mut m=std::collections::HashMap::new();
                for x in &w { if let PWrap::Let(n,_,e)=x { m.insert(n.clone(),e.clone()); } }
                if m.is_empty(){g}else{subst_pat_names(g,&m)}
            });
            let pat=match (conds.is_empty(),ug) {
                (true,None)=>mp,
                (true,Some(g))=>MatchPat::Guard(Box::new(mp),Box::new(g)),
                (false,None)=>MatchPat::Guard(Box::new(mp),Box::new(Expr::Logical("&&".into(),Box::new(Expr::Bool(true)),Box::new(pat_and_all(conds))))),
                (false,Some(g))=>{ let mut c=conds; c.push(g); MatchPat::Guard(Box::new(mp),Box::new(pat_and_all(c))) }
            };
            pats.push(pat.clone());
            wraps.extend(w.clone());
            alt_pairs.push((pat, w));
        }
        Ok(PatInfo{pats,wraps,alts:alt_pairs})
    }
    /// Parse a closure / for-loop / let binding pattern into a simple name plus prelude statements.
    fn binding_pattern(&mut self,allow_or:bool)->Result<(String,bool,Vec<Stmt>),String>{
        let _=allow_or;
        let p=self.parse_rpat(0)?;
        match p {
            RPat::Bind(n,m)=>Ok((n,m,vec![])),
            RPat::Wild=>{ let n=self.fresh_pat_name(); Ok((n,false,vec![])) }
            other=>{
                let np=self.fresh_pat_name();
                let mut conds=Vec::new(); let mut wraps=Vec::new();
                self.pat_refine(Expr::Name(np.clone()),other,&mut conds,&mut wraps)?;
                Ok((np,false,wrap_stmt_body(&wraps,vec![])))
            }
        }
    }
    fn parse_pub(&mut self)->bool{
        if !self.word("pub"){return false;}
        if self.sym('('){
            let mut depth=1usize;
            while depth>0 && self.i<self.tokens.len(){
                if self.sym('('){depth+=1;}
                else if self.sym(')'){depth-=1;}
                else{self.i+=1;}
            }
        }
        true
    }
    fn skip_balanced(&mut self, open: char, close: char) -> Result<(), String> {
        let mut depth = 1usize;
        while depth > 0 {
            if *self.peek() == Kind::Eof { return Err(self.err(&format!("unclosed '{open}'"))); }
            if self.sym(open) { depth += 1; }
            else if self.sym(close) { depth -= 1; }
            else { self.i += 1; }
        }
        Ok(())
    }
    fn skip_attr_payload(&mut self) -> Result<(), String> {
        if self.sym('(') { self.skip_balanced('(', ')')?; }
        else if self.sym('=') {
            while !matches!(self.peek(), Kind::Symbol(']' | ',' | ')') | Kind::Eof) {
                if self.sym('(') { self.skip_balanced('(', ')')?; }
                else if self.sym('[') { self.skip_balanced('[', ']')?; }
                else if self.sym('{') { self.skip_balanced('{', '}')?; }
                else { self.i += 1; }
            }
        }
        Ok(())
    }
    fn parse_one_attr(&mut self, attrs: &mut ItemAttrs) -> Result<(), String> {
        let key = if self.word("cfg") { "cfg".to_string() }
            else if self.word("cfg_attr") { "cfg_attr".to_string() }
            else { self.name()? };
        match key.as_str() {
            "cfg" => {
                self.expect('(')?;
                let pred = self.parse_cfg_pred()?;
                self.expect(')')?;
                attrs.cfg_active &= self.config.eval_cfg(&pred);
            }
            "cfg_attr" => {
                self.expect('(')?;
                let pred = self.parse_cfg_pred()?;
                if self.config.eval_cfg(&pred) {
                    while self.sym(',') {
                        if *self.peek() == Kind::Symbol(')') { break; }
                        self.parse_one_attr(attrs)?;
                    }
                    self.expect(')')?;
                } else {
                    self.skip_balanced('(', ')')?;
                }
            }
            "repr" => {
                if attrs.has_repr { return Err(self.err("duplicate repr attribute")); }
                self.expect('(')?;
                if self.word("transparent") {
                    self.expect(')')?;
                    attrs.repr = RecordRepr::C;
                    attrs.has_repr = true;
                } else {
                    if !self.word("C") { return Err(self.err("only repr(C) is supported")); }
                    if self.sym(',') {
                        if !self.word("align") { return Err(self.err("only repr(C) or repr(C, align(N)) is supported")); }
                        self.expect('(')?;
                        self.skip_balanced('(', ')')?;
                    }
                    self.expect(')')?;
                    attrs.repr = RecordRepr::C;
                    attrs.has_repr = true;
                }
            }
            "no_mangle" => {
                if attrs.no_mangle { return Err(self.err("duplicate no_mangle attribute")); }
                attrs.no_mangle = true;
            }
            "test" => {
                if attrs.is_test { return Err(self.err("duplicate test attribute")); }
                attrs.is_test = true;
            }
            "ignore" => {
                attrs.test_ignore = true;
                self.skip_attr_payload()?;
            }
            "should_panic" => {
                attrs.test_should_panic = true;
                self.skip_attr_payload()?;
            }
            "derive" => {
                self.expect('(')?;
                while !self.sym(')') {
                    let mut d = self.name()?;
                    while self.eat(Kind::ColonColon) { d = self.name()?; }
                    if !matches!(d.as_str(),"Clone"|"Copy"|"PartialEq"|"Eq"|"PartialOrd"|"Ord"|"Default"|"Debug"|"Hash") {
                        return Err(self.err(&format!("unsupported derive trait '{d}' (supported: Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug, Hash)")));
                    }
                    if d != "Hash" && !attrs.derives.contains(&d) { attrs.derives.push(d); }
                    if !self.sym(',') { self.expect(')')?; break; }
                }
            }
            "link" => {
                if attrs.link_lib.is_some() { return Err(self.err("duplicate link attribute")); }
                self.expect('(')?;
                if !self.word("name") { return Err(self.err("expected name = \"...\" inside #[link(...)]")); }
                self.expect('=')?;
                let Kind::String(lib) = self.peek().clone() else { return Err(self.err("expected string literal in #[link(name = \"...\")]")); };
                self.i += 1;
                self.expect(')')?;
                attrs.link_lib = Some(lib);
            }
            "inline" => {
                attrs.has_inline = true;
                self.skip_attr_payload()?;
            }
            "proc_macro" => {
                attrs.proc_macro = Some(ProcMacroKind::Func);
                self.skip_attr_payload()?;
            }
            "proc_macro_attribute" => {
                attrs.proc_macro = Some(ProcMacroKind::Attribute);
                self.skip_attr_payload()?;
            }
            "proc_macro_derive" => {
                self.expect('(')?;
                let dname = self.name()?;
                while self.sym(',') {
                    if *self.peek() == Kind::Symbol(')') { break; }
                    let _ = self.name()?;
                    self.skip_attr_payload()?;
                }
                self.expect(')')?;
                attrs.proc_macro = Some(ProcMacroKind::Derive(dname));
            }
            "allow"|"warn"|"deny"|"forbid"|"expect"|"cold"|"must_use"|"track_caller"|"doc"|"non_exhaustive"|"default"|"macro_export"|"macro_use"|"path"|"rustfmt"|"clippy"|"no_std"|"no_main"|"feature"|"deprecated"|"cfg_trace" => {
                while self.eat(Kind::ColonColon) { let _ = self.name()?; }
                self.skip_attr_payload()?;
            }
            _ => {
                if self.eat(Kind::ColonColon) {
                    while { let _ = self.name()?; self.eat(Kind::ColonColon) } {}
                    self.skip_attr_payload()?;
                } else {
                    return Err(self.err(&format!("unsupported attribute '#[{key}]' (supported: cfg, cfg_attr, repr, no_mangle, test, ignore, should_panic, derive, link, allow, warn, deny, inline, must_use, doc, ...)")));
                }
            }
        }
        Ok(())
    }
    fn parse_outer_attrs(&mut self) -> Result<ItemAttrs, String> {
        let mut attrs = ItemAttrs::default();
        while *self.peek() == Kind::Symbol('#') && self.tokens.get(self.i + 1).is_some_and(|t| t.kind == Kind::Symbol('[')) {
            self.i += 2;
            self.parse_one_attr(&mut attrs)?;
            self.expect(']')?;
        }
        Ok(attrs)
    }
    fn parse_use_tree(&mut self, prefix: &str, uses: &mut Vec<(String, String)>) -> Result<(), String> {
        if prefix.is_empty() { let _ = self.eat(Kind::ColonColon); }
        if self.sym('*') {
            if !prefix.is_empty() && !matches!(prefix, "super"|"crate"|"self") && !prefix.starts_with("std::") && !prefix.starts_with("core::") && !prefix.starts_with("alloc::") && !matches!(prefix, "std"|"core"|"alloc") {
                uses.push(("$glob$".into(), prefix.to_owned()));
            }
            return Ok(());
        }
        if self.sym('{') {
            while !self.sym('}') {
                if self.word("self") {
                    if !prefix.is_empty() {
                        let clean = prefix.strip_prefix("crate::").or_else(|| prefix.strip_prefix("self::")).unwrap_or(prefix);
                        let alias = if self.word("as") { if self.word("_") { "_".into() } else { self.name()? } } else { clean.rsplit("::").next().unwrap_or(clean).to_owned() };
                        if alias != "_" { if let Some(pair) = map_use_item(&alias, clean) { uses.push(pair); } }
                    }
                } else {
                    self.parse_use_tree(prefix, uses)?;
                }
                if !self.sym(',') { self.expect('}')?; break; }
            }
            return Ok(());
        }
        let mut seg = self.name()?;
        while self.eat(Kind::ColonColon) {
            if *self.peek() == Kind::Symbol('{') || *self.peek() == Kind::Symbol('*') {
                let next_prefix = if prefix.is_empty() { seg } else { format!("{prefix}::{seg}") };
                return self.parse_use_tree(&next_prefix, uses);
            }
            seg.push_str("::");
            seg.push_str(&self.name()?);
        }
        let mut full = if prefix.is_empty() { seg } else { format!("{prefix}::{seg}") };
        if let Some(rest) = full.strip_prefix("crate::") { full = rest.to_owned(); }
        else if let Some(rest) = full.strip_prefix("self::") { full = rest.to_owned(); }
        else if let Some(rest) = full.strip_prefix("super::") { full = rest.to_owned(); }
        let alias = if self.word("as") { if self.word("_") { "_".into() } else { self.name()? } } else { full.rsplit("::").next().unwrap().to_owned() };
        if alias != "_" { if let Some(pair) = map_use_item(&alias, &full) { uses.push(pair); } }
        Ok(())
    }
}
fn map_use_item(alias: &str, full: &str) -> Option<(String, String)> {
    let std_rest = full.strip_prefix("std::").or_else(|| full.strip_prefix("core::")).or_else(|| full.strip_prefix("alloc::"));
    if let Some(rest) = std_rest {
        let leaf = rest.rsplit("::").next().unwrap_or(rest);
        let mapped = match rest {
            "cmp::min" => "$std_cmp_min",
            "cmp::max" => "$std_cmp_max",
            "mem::swap" => "$std_mem_swap",
            "mem::replace" => "$std_mem_replace",
            "option::Option::Some" | "Option::Some" => "Some",
            "option::Option::None" | "Option::None" => "None",
            "result::Result::Ok" | "Result::Ok" => "Ok",
            "result::Result::Err" | "Result::Err" => "Err",
            _ => match leaf {
                "Vec"|"String"|"Box"|"Option"|"Result"|"HashMap"|"HashSet"|"BTreeMap"|"BTreeSet"|"VecDeque"|"Mutex"|"Arc"|"Rc"|"Cell"|"RefCell"|"AtomicI64"|"AtomicBool"|"Instant"|"SystemTime"|"Command"|"Output"|"JoinHandle"|"TcpStream"|"TcpListener"|"UdpSocket"|"fs"|"env"|"os"|"thread" => leaf,
                _ => return None,
            },
        };
        if alias == mapped && !mapped.starts_with('$') { return None; }
        return Some((alias.to_owned(), mapped.to_owned()));
    }
    if alias == full { return None; }
    Some((alias.to_owned(), full.to_owned()))
}
fn apply_uses_with_globs(prog: &mut Program, uses: Vec<(String, String)>) {
    let mut alias_map = std::collections::HashMap::<String, String>::new();
    let mut globs = Vec::<String>::new();
    for (k, v) in uses {
        if k == "$glob$" { globs.push(v); }
        else { alias_map.insert(k, v); }
    }
    for gm in globs {
        let pfx = format!("{gm}::");
        for r in &prog.records {
            if let Some(short) = r.name.strip_prefix(&pfx) {
                if !short.contains("::") { alias_map.entry(short.to_owned()).or_insert_with(|| r.name.clone()); }
            }
        }
        for e in &prog.enums {
            if let Some(short) = e.name.strip_prefix(&pfx) {
                if !short.contains("::") { alias_map.entry(short.to_owned()).or_insert_with(|| e.name.clone()); }
            }
        }
        for f in &prog.functions {
            if let Some(short) = f.name.strip_prefix(&pfx) {
                if !short.contains("::") { alias_map.entry(short.to_owned()).or_insert_with(|| f.name.clone()); }
            }
        }
        for (c, _, _) in &prog.constants {
            if let Some(short) = c.strip_prefix(&pfx) {
                if !short.contains("::") { alias_map.entry(short.to_owned()).or_insert_with(|| c.clone()); }
            }
        }
    }
    if !alias_map.is_empty() {
        apply_aliases_program(prog, &alias_map);
    }
}
pub fn parse_program(s:&str)->Result<Program,String>{
    parse_program_with_config(s,&CompileConfig::host_default())
}
pub fn parse_program_with_config(s:&str,config:&CompileConfig)->Result<Program,String>{
    let (mut prog, _)=parse_program_inner(s,config)?;
    let uses=std::mem::take(&mut prog.uses);
    if !uses.is_empty(){
        apply_uses_with_globs(&mut prog,uses);
    }
    Ok(prog)
}
pub fn parse_internal_program(s:&str)->Result<Program,String>{
    let tokens=lex_mode(s,true)?;
    Ok(parse_program_tokens(s,tokens,&CompileConfig::host_default())?.0)
}
fn parse_program_inner(s:&str,config:&CompileConfig)->Result<(Program,Vec<std::path::PathBuf>),String>{
    let expanded=crate::macros::expand_source(s)?;
    let tokens=lex(&expanded)?;
    parse_program_tokens(&expanded,tokens,config)
}
fn parse_program_tokens(s:&str,tokens:Vec<Token>,config:&CompileConfig)->Result<(Program,Vec<std::path::PathBuf>),String>{
    let mut const_ints = std::collections::HashMap::new();
    const_ints.insert("i128::MAX_STR_LEN".into(), 40usize);
    const_ints.insert("u128::MAX_STR_LEN".into(), 39usize);
    const_ints.insert("i64::MAX_STR_LEN".into(), 20usize);
    const_ints.insert("u64::MAX_STR_LEN".into(), 20usize);
    const_ints.insert("u8::MAX".into(), 255usize);
    const_ints.insert("i8::MAX".into(), 127usize);
    const_ints.insert("u16::MAX".into(), 65535usize);
    const_ints.insert("i16::MAX".into(), 32767usize);
    const_ints.insert("u32::MAX".into(), 4294967295usize);
    const_ints.insert("i32::MAX".into(), 2147483647usize);
    let mut p=Parser{source:s.to_owned(),tokens,i:0,gt_half_pos:None,tuples:vec![],pending:vec![],unsafe_depth:0,temp_counter:0,safe_calls:vec![],config:config.clone(),included_files:vec![],impl_lifetimes:vec![],const_ints};
    let mut functions=Vec::new();let mut records=Vec::new();let mut enums=Vec::new();let mut traits=Vec::new();let mut trait_impls=Vec::new();let mut externs=Vec::new();let mut type_aliases=Vec::new();let mut constants=Vec::new();let mut statics=Vec::new();let mut mods=Vec::new();let mut uses=Vec::new();let mut proc_macros=Vec::new();
    while *p.peek()!=Kind::Eof{
        if p.sym(';') { continue; }
        if *p.peek()==Kind::Symbol('#') && p.tokens.get(p.i+1).is_some_and(|t|t.kind==Kind::Symbol('!')) && p.tokens.get(p.i+2).is_some_and(|t|t.kind==Kind::Symbol('[')) {
            p.i+=3;
            let ia=ItemAttrs::default();
            if p.word("cfg") {
                p.expect('(')?;
                let pred=p.parse_cfg_pred()?;
                p.expect(')')?;
                p.expect(']')?;
                if !p.config.eval_cfg(&pred) {
                    return Ok((Program{records:vec![],enums:vec![],traits:vec![],trait_impls:vec![],externs:vec![],type_aliases:vec![],functions:vec![],constants:vec![],statics:vec![],mods:vec![],uses:vec![],proc_macros:vec![]}, p.included_files));
                }
            } else {
                p.skip_balanced('[',']')?;
                let _ = ia;
            }
            continue;
        }
        let attrs=p.parse_outer_attrs()?;
        if *p.peek()==Kind::Eof { break; }
        let repr=attrs.repr;
        let has_inline=attrs.has_inline;
        let no_mangle=attrs.no_mangle;
        let is_test=attrs.is_test;
        let test_ignore=attrs.test_ignore;
        let test_should_panic=attrs.test_should_panic;
        let derives=attrs.derives;
        let link_lib=attrs.link_lib;
        let cfg_active=attrs.cfg_active;
        let safe_len=p.safe_calls.len();
        let tuple_len=p.tuples.len();
        let _pub=p.parse_pub();
        if p.word("extern") {
            if p.word("crate") {
                let _cname = p.name()?;
                if p.word("as") { let _alias = p.name()?; }
                p.expect(';')?;
                continue;
            }
            if let Kind::String(abi)=p.peek().clone() {
                p.i+=1;
                if abi!="C" { return Err(p.err("only extern \"C\" ABI is supported")); }
            }
            if *p.peek()==Kind::Symbol('{') {
                if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
                if repr!=RecordRepr::Rust || no_mangle { return Err(p.err("extern block only supports #[link(name = \"...\")] attribute")); }
                p.expect('{')?;
                while !p.sym('}') {
                    let _epub=p.parse_pub();
                    let (f,has_body)=p.function(None,&[],true)?;
                    if has_body { return Err(p.err("extern \"C\" declaration cannot have a function body")); }
                    if !f.type_params.is_empty() { return Err(p.err("extern \"C\" functions cannot be generic")); }
                    if cfg_active {
                        externs.push(ExternFn{name:f.name,params:f.params,result:f.result,link_lib:link_lib.clone()});
                    }
                }
            } else {
                if repr!=RecordRepr::Rust { return Err(p.err("repr(C) requires a struct declaration")); }
                if link_lib.is_some() { return Err(p.err("#[link(...)] is only valid on extern blocks")); }
                let mut f=p.function(None,&[],false)?.0;
                f.is_extern_c=true;
                if cfg_active { functions.push(f); }
            }
            if !cfg_active { p.safe_calls.truncate(safe_len); p.tuples.truncate(tuple_len); }
            continue;
        }
        if link_lib.is_some() { return Err(p.err("#[link(...)] is only valid on extern blocks")); }
        let _is_unsafe_item = if p.peek() == &Kind::Word("unsafe".into())
            && matches!(p.tokens.get(p.i + 1).map(|t| &t.kind), Some(Kind::Word(w)) if w == "trait" || w == "impl")
        {
            p.i += 1;
            true
        } else {
            false
        };
        if p.word("type") {
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if repr!=RecordRepr::Rust || no_mangle {return Err(p.err("invalid attribute on type alias"));}
            let alias=p.name()?;
            let _=p.parse_generic_params()?;
            p.expect('=')?;
            let target=p.binding_type()?;
            p.expect(';')?;
            if cfg_active { type_aliases.push((alias,target)); }
        } else if p.word("mod"){
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if repr!=RecordRepr::Rust || no_mangle {return Err(p.err("invalid attribute on mod declaration"));}
            let m=p.name()?;
            if p.sym('{'){
                let mut depth=1usize;
                let mut sub_tokens=Vec::new();
                while depth>0 && p.i<p.tokens.len(){
                    let tok=p.tokens[p.i].clone();
                    p.i+=1;
                    match tok.kind {
                        Kind::Symbol('{') => { depth+=1; sub_tokens.push(tok); }
                        Kind::Symbol('}') => {
                            depth-=1;
                            if depth>0 { sub_tokens.push(tok); }
                            else { sub_tokens.push(Token{kind:Kind::Eof,start:tok.start,end:tok.end}); }
                        }
                        Kind::Eof => return Err(p.err("unclosed inline mod block")),
                        _ => sub_tokens.push(tok),
                    }
                }
                if depth>0 { return Err(p.err("unclosed inline mod block")); }
                let (mut sub_prog, sub_inc)=parse_program_tokens(&p.source,sub_tokens,&p.config)?;
                p.included_files.extend(sub_inc);
                let sub_uses=std::mem::take(&mut sub_prog.uses);
                if !sub_uses.is_empty(){
                    apply_uses_with_globs(&mut sub_prog,sub_uses);
                }
                namespace_program(&mut sub_prog,&m,true);
                if cfg_active {
                    records.extend(sub_prog.records);
                    enums.extend(sub_prog.enums);
                    traits.extend(sub_prog.traits);
                    trait_impls.extend(sub_prog.trait_impls);
                    externs.extend(sub_prog.externs);
                    type_aliases.extend(sub_prog.type_aliases);
                    functions.extend(sub_prog.functions);
                    constants.extend(sub_prog.constants);
                    statics.extend(sub_prog.statics);
                }
            } else {
                p.expect(';')?;
                if cfg_active { mods.push(m); }
            }
        } else if p.word("use"){
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if repr!=RecordRepr::Rust{return Err(p.err("repr(C) requires a struct declaration"));}
            let mut parsed_uses=Vec::new();
            p.parse_use_tree("",&mut parsed_uses)?;
            p.expect(';')?;
            if cfg_active { uses.extend(parsed_uses); }
        } else if (p.peek()==&Kind::Word("const".into()) && p.tokens.get(p.i+1).is_some_and(|t|t.kind!=Kind::Word("fn".into()))) || p.peek()==&Kind::Word("static".into()){
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if repr!=RecordRepr::Rust{return Err(p.err("repr(C) requires a struct declaration"));}
            let is_static=p.word("static");
            if !is_static { let _ = p.word("const"); }
            let n=p.name()?;p.expect(':')?;let t=p.local_type()?;p.expect('=')?;let mut e=p.expr(0,0)?;p.expect(';')?;
            if cfg_active {
                if !is_static {
                    if let Some(cv) = p.eval_const_usize(&e) {
                        p.const_ints.insert(n.clone(), cv);
                        if t == "usize" {
                            e = Expr::Integer(format!("{cv}usize"));
                        }
                    }
                }
                if is_static{statics.push(n.clone());} constants.push((n,t,e));
            }
        } else if p.word("struct"){
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if no_mangle || is_test {return Err(p.err("#[no_mangle] and #[test] are only valid on functions"));}
            let name=p.name()?;
            let (s_life,mut s_lb,mut tp)=p.parse_generic_params()?;
            p.parse_where_clause(&s_life,&mut s_lb,&mut tp)?;
            let type_params:Vec<String>=tp.iter().map(|(t,_)|t.clone()).collect();
            let mut fields=Vec::new();
            let mut is_tuple=false;
            if p.sym('(') {
                is_tuple=true;
                let mut idx=0usize;
                while !p.sym(')') {
                    let fa=p.parse_outer_attrs()?;
                    let _fpub=p.parse_pub();
                    let fty=p.local_type()?;
                    if fa.cfg_active { fields.push((idx.to_string(),fty)); idx+=1; }
                    if !p.sym(','){p.expect(')')?;break;}
                }
                p.expect(';')?;
            } else if p.sym(';') {
                fields.push(("_u".into(),"i32".into()));
            } else {
                p.expect('{')?;
                while !p.sym('}'){
                    let fa=p.parse_outer_attrs()?;
                    let _fpub=p.parse_pub();
                    let field=p.name()?;p.expect(':')?;let fty=p.local_type()?;
                    if fa.cfg_active { fields.push((field,fty)); }
                    if !p.sym(','){p.expect('}')?;break;}
                }
            }
            if cfg_active {
                if is_tuple {
                    let ret_ty=if type_params.is_empty(){name.clone()}else{format!("{name}<{}>",type_params.join(","))};
                    let ctor_params:Vec<(String,String)>=fields.iter().map(|(k,t)|(format!("_{k}"),t.clone())).collect();
                    let ctor_inits:Vec<(String,Expr)>=fields.iter().map(|(k,_)|(k.clone(),Expr::Name(format!("_{k}")))).collect();
                    let param_lifetimes=vec![None;ctor_params.len()];
                    functions.push(Function{
                        name:name.clone(),source_line:0,is_test:false,test_ignore:false,test_should_panic:false,is_extern_c:false,is_async:false,
                        type_params:tp,lifetime_bounds:vec![],param_lifetimes,result_lifetime:None,
                        params:ctor_params,result:Some(ret_ty.clone()),
                        statements:vec![],tail:Some(Expr::Record(ret_ty,ctor_inits)),
                    });
                }
                records.push(Record{name,type_params,fields,repr,derives});
            }
        } else if p.word("union"){
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if no_mangle || is_test {return Err(p.err("#[no_mangle] and #[test] are only valid on functions"));}
            let name=p.name()?;
            let (u_life,mut u_lb,mut tp)=p.parse_generic_params()?;
            p.parse_where_clause(&u_life,&mut u_lb,&mut tp)?;
            let type_params:Vec<String>=tp.iter().map(|(t,_)|t.clone()).collect();
            let mut fields=Vec::new();
            p.expect('{')?;
            while !p.sym('}'){
                let fa=p.parse_outer_attrs()?;
                let _fpub=p.parse_pub();
                let field=p.name()?;p.expect(':')?;let fty=p.local_type()?;
                if fa.cfg_active { fields.push((field,fty)); }
                if !p.sym(','){p.expect('}')?;break;}
            }
            if cfg_active {
                let mut u_derives = derives;
                u_derives.push("$union".into());
                records.push(Record{name,type_params,fields,repr:RecordRepr::C,derives:u_derives});
            }
        } else if p.word("enum"){
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if repr!=RecordRepr::Rust || no_mangle || is_test {return Err(p.err("invalid attribute on enum declaration"));}
            let name=p.name()?;
            let (e_life,mut e_lb,mut tp)=p.parse_generic_params()?;
            p.parse_where_clause(&e_life,&mut e_lb,&mut tp)?;
            let type_params:Vec<String>=tp.into_iter().map(|(t,_)|t).collect();
            p.expect('{')?;let mut variants:Vec<EnumVariant>=Vec::new();let mut next_val=0i32;
            while !p.sym('}'){
                let va=p.parse_outer_attrs()?;
                let vname=p.name()?;
                if va.cfg_active && variants.iter().any(|v|v.name==vname){return Err(p.err("duplicate enum variant"));}
                let mut fields=Vec::new();
                let mut is_struct=false;
                if p.sym('(') {
                    let mut idx=0usize;
                    while !p.sym(')') {
                        let _fa=p.parse_outer_attrs()?;
                        let fty=p.local_type()?;
                        fields.push((idx.to_string(),fty));
                        idx+=1;
                        if !p.sym(','){p.expect(')')?;break;}
                    }
                } else if p.sym('{') {
                    is_struct=true;
                    while !p.sym('}') {
                        let fa=p.parse_outer_attrs()?;
                        let _fpub=p.parse_pub();
                        let fname=p.name()?;p.expect(':')?;let fty=p.local_type()?;
                        if fa.cfg_active { fields.push((fname,fty)); }
                        if !p.sym(','){p.expect('}')?;break;}
                    }
                }
                let disc=if p.sym('='){
                    let neg=p.sym('-');
                    let Kind::Integer(digits)=p.peek().clone() else {return Err(p.err("expected integer discriminant"));};
                    p.i+=1;
                    let raw=digits.replace('_',"");
                    let n:i64=raw.parse().map_err(|_|p.err("invalid enum discriminant"))?;
                    let signed=if neg{-n}else{n};
                    i32::try_from(signed).map_err(|_|p.err("enum discriminant out of i32 range"))?
                }else{next_val};
                next_val=disc.checked_add(1).ok_or_else(||p.err("enum discriminant overflow"))?;
                if va.cfg_active { variants.push(EnumVariant{name:vname,discriminant:disc,fields,is_struct}); }
                if !p.sym(','){p.expect('}')?;break;}
            }
            if variants.is_empty(){return Err(p.err("enum requires at least one variant"));}
            if cfg_active { enums.push(EnumDef{name,type_params,variants,derives}); }
        } else if p.word("trait"){
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if repr!=RecordRepr::Rust{return Err(p.err("repr(C) requires a struct declaration"));}
            let name=p.name()?;
            let (t_life,mut t_lb,mut t_tp)=p.parse_generic_params()?;
            if p.sym(':') {
                loop {
                    if let Some(_lb)=p.lifetime() {} else { let _=p.parse_trait_bound()?; }
                    if !p.sym('+') { break; }
                }
            }
            p.parse_where_clause(&t_life,&mut t_lb,&mut t_tp)?;
            p.expect('{')?;
            let mut assoc_types=Vec::new();
            let mut methods=Vec::new();
            while !p.sym('}') {
                let ma=p.parse_outer_attrs()?;
                let _mpub=p.parse_pub();
                let _is_unsafe_item = if p.peek() == &Kind::Word("unsafe".into())
            && matches!(p.tokens.get(p.i + 1).map(|t| &t.kind), Some(Kind::Word(w)) if w == "trait" || w == "impl")
        {
            p.i += 1;
            true
        } else {
            false
        };
        if p.word("type") {
                    let aname=p.name()?;
                    if p.eat(Kind::Compare("<".into())) {
                        while !p.eat_gt() && p.i < p.tokens.len() { p.i += 1; }
                    }
                    if p.sym(':') {
                        loop {
                            if let Some(_lb)=p.lifetime() {} else { let _=p.parse_trait_bound()?; }
                            if !p.sym('+') { break; }
                        }
                    }
                    p.expect(';')?;
                    if ma.cfg_active { assoc_types.push(aname); }
                    continue;
                }
                if p.peek()==&Kind::Word("const".into()) && p.tokens.get(p.i+1).is_some_and(|t|t.kind!=Kind::Word("fn".into())) {
                    p.i+=1;
                    let _cn=p.name()?;
                    p.expect(':')?;
                    let _ct=p.local_type()?;
                    if p.sym('=') { let _=p.expr(0,0)?; }
                    p.expect(';')?;
                    continue;
                }
                let (mut f,has_body)=p.function(Some("Self"),&[],true)?;
                if let Some(m)=f.name.strip_prefix("Self::") { f.name=m.to_owned(); }
                if ma.cfg_active { methods.push((f,has_body)); }
            }
            if cfg_active { traits.push(TraitDef{name,assoc_types,methods}); }
        } else if p.word("impl"){
            if has_inline { return Err(p.err("#[inline] is only valid on functions")); }
            if repr!=RecordRepr::Rust{return Err(p.err("repr(C) requires a struct declaration"));}
            let (impl_life,mut impl_lb,mut impl_tp)=p.parse_generic_params()?;
            let first=p.local_type()?;
            if p.word("for") {
                let target=p.local_type()?;
                p.parse_where_clause(&impl_life,&mut impl_lb,&mut impl_tp)?;
                p.expect('{')?;
                p.impl_lifetimes = impl_life.clone();
                let mut assoc_types=Vec::new();
                let mut methods=Vec::new();
                while !p.sym('}') {
                    let ma=p.parse_outer_attrs()?;
                    let _mpub=p.parse_pub();
                    let _is_unsafe_item = if p.peek() == &Kind::Word("unsafe".into())
            && matches!(p.tokens.get(p.i + 1).map(|t| &t.kind), Some(Kind::Word(w)) if w == "trait" || w == "impl")
        {
            p.i += 1;
            true
        } else {
            false
        };
        if p.word("type") {
                        let aname=p.name()?;
                        if p.eat(Kind::Compare("<".into())) {
                            while !p.eat_gt() && p.i < p.tokens.len() { p.i += 1; }
                        }
                        if p.word("where") {
                            while !matches!(p.peek(), Kind::Symbol('=' | ';') | Kind::Eof) { p.i += 1; }
                        }
                        p.expect('=')?;
                        let aty=p.binding_type()?;
                        p.expect(';')?;
                        if ma.cfg_active { assoc_types.push((aname,aty)); }
                        continue;
                    }
                    if p.peek()==&Kind::Word("const".into()) && p.tokens.get(p.i+1).is_some_and(|t|t.kind!=Kind::Word("fn".into())) {
                        p.i+=1;
                        let cn=p.name()?;
                        p.expect(':')?;
                        let _ct=p.local_type()?;
                        p.expect('=')?;
                        let ce=p.expr(0,0)?;
                        p.expect(';')?;
                        if let Some(cv)=p.eval_const_usize(&ce) {
                            p.const_ints.insert(cn.clone(),cv);
                            p.const_ints.insert(format!("{target}::{cn}"),cv);
                            p.const_ints.insert(format!("Self::{cn}"),cv);
                        }
                        continue;
                    }
                    let m=p.function(Some(&target),&impl_tp,false)?.0;
                    if ma.cfg_active { methods.push(m); }
                }
                if cfg_active { trait_impls.push(TraitImpl{type_params:impl_tp,trait_name:first,target,assoc_types,methods}); }
                p.impl_lifetimes.clear();
            } else {
                let target=first;
                p.parse_where_clause(&impl_life,&mut impl_lb,&mut impl_tp)?;
                p.expect('{')?;
                p.impl_lifetimes = impl_life;
                while !p.sym('}'){
                    let ma=p.parse_outer_attrs()?;
                    let _mpub=p.parse_pub();
                    if p.peek()==&Kind::Word("const".into()) && p.tokens.get(p.i+1).is_some_and(|t|t.kind!=Kind::Word("fn".into())) {
                        p.i+=1;
                        let cn=p.name()?;
                        p.expect(':')?;
                        let _ct=p.local_type()?;
                        p.expect('=')?;
                        let ce=p.expr(0,0)?;
                        p.expect(';')?;
                        if let Some(cv)=p.eval_const_usize(&ce) {
                            p.const_ints.insert(cn.clone(),cv);
                            p.const_ints.insert(format!("{target}::{cn}"),cv);
                            p.const_ints.insert(format!("Self::{cn}"),cv);
                        }
                        continue;
                    }
                    let m=p.function(Some(&target),&impl_tp,false)?.0;
                    if cfg_active && ma.cfg_active { functions.push(m); }
                }
                p.impl_lifetimes.clear();
            }
        } else {
            if repr!=RecordRepr::Rust || !derives.is_empty() {return Err(p.err("repr(C) and derive require a struct or enum declaration"));}
            let mut f=p.function(None,&[],false)?.0;
            f.is_test=is_test;
            f.test_ignore=test_ignore;
            f.test_should_panic=test_should_panic;
            if cfg_active && (!is_test || p.config.cfgs.contains("test")) {
                if let Some(pk) = attrs.proc_macro {
                    proc_macros.push(ProcMacroDecl { kind: pk, fn_name: f.name.clone() });
                }
                functions.push(f);
            }
            else { p.safe_calls.truncate(safe_len); p.tuples.truncate(tuple_len); }
        }
        if !cfg_active {
            p.safe_calls.truncate(safe_len);
            p.tuples.truncate(tuple_len);
        }
    }
    if !externs.is_empty() {
        for call in &p.safe_calls {
            if externs.iter().any(|e| e.name == *call) {
                return Err(format!("call to extern \"C\" function '{call}' requires unsafe block"));
            }
        }
    }
    records.extend(p.tuples);
    Ok((Program{records,enums,traits,trait_impls,externs,type_aliases,functions,constants,statics,mods,uses,proc_macros}, p.included_files))
}

/// Load a source file and recursively resolve external `mod foo;` declarations
/// and `use mod::item;` aliases into a single flat Blitz `Program`.
pub fn parse_file(path:&std::path::Path)->Result<Program,String> {
    parse_file_with_deps(path,&[])
}
/// Load a source file together with local dependency crates `[(crate_name, lib_entry_path)]`,
/// exposing each dependency's items under `crate_name::item` (usable directly or via `use`).
pub fn parse_file_with_deps(path:&std::path::Path,deps:&[(String,std::path::PathBuf)])->Result<Program,String> {
    Ok(parse_file_with_config(path,deps,&CompileConfig::host_default())?.0)
}
/// Load a source file with explicit `CompileConfig` (features, cfg flags, env vars)
/// and return both the merged `Program` and the full list of loaded/included files.
pub fn parse_file_with_config(
    path:&std::path::Path,
    deps:&[(String,std::path::PathBuf)],
    config:&CompileConfig,
)->Result<(Program,Vec<std::path::PathBuf>),String> {
    let mut visited=std::collections::HashSet::new();
    let mut loaded=Vec::new();
    let mut prog=load_module(path,"",&mut visited,&mut loaded,config)?;
    for (dep_name,dep_entry) in deps {
        let dep=load_module(dep_entry,dep_name,&mut visited,&mut loaded,config)?;
        prog.records.extend(dep.records);
        prog.enums.extend(dep.enums);
        prog.traits.extend(dep.traits);
        prog.trait_impls.extend(dep.trait_impls);
        prog.externs.extend(dep.externs);
        prog.type_aliases.extend(dep.type_aliases);
        prog.functions.extend(dep.functions);
        prog.constants.extend(dep.constants);
        prog.statics.extend(dep.statics);
    }
    Ok((prog,loaded))
}
fn load_module(
    path:&std::path::Path,
    prefix:&str,
    visited:&mut std::collections::HashSet<std::path::PathBuf>,
    loaded:&mut Vec<std::path::PathBuf>,
    config:&CompileConfig,
)->Result<Program,String> {
    let canon=std::fs::canonicalize(path).map_err(|e|format!("{}: {e}",path.display()))?;
    if !visited.insert(canon.clone()){return Err(format!("cyclic module import: {}",path.display()));}
    loaded.push(canon.clone());
    let source=std::fs::read_to_string(&canon).map_err(|e|format!("{}: {e}",path.display()))?;
    let dir=canon.parent().unwrap_or(std::path::Path::new("."));
    let mod_cfg=config.with_base_dir(dir);
    let (mut prog,included)=parse_program_inner(&source,&mod_cfg)?;
    loaded.extend(included);
    let mods=std::mem::take(&mut prog.mods);
    let uses=std::mem::take(&mut prog.uses);
    // Apply `use a::b;` aliases within this module before prefixing.
    if !uses.is_empty() {
        apply_uses_with_globs(&mut prog,uses);
    }
    // Load child modules and merge them.
    for m in mods {
        let candidate_file=dir.join(format!("{m}.rs"));
        let candidate_dir=dir.join(&m).join("mod.rs");
        let child_path=if candidate_file.is_file(){candidate_file}else if candidate_dir.is_file(){candidate_dir}else if let Some(base_f)=config.base_dir.as_ref().map(|b|b.join(format!("{m}.rs"))).filter(|p|p.is_file()){base_f}else if let Some(base_d)=config.base_dir.as_ref().map(|b|b.join(&m).join("mod.rs")).filter(|p|p.is_file()){base_d}else{return Err(format!("module '{m}' not found (expected {} or {})",candidate_file.display(),candidate_dir.display()));};
        let child_prefix=if prefix.is_empty(){m.clone()}else{format!("{prefix}::{m}")};
        let child=load_module(&child_path,&child_prefix,visited,loaded,config)?;
        prog.records.extend(child.records);
        prog.enums.extend(child.enums);
        prog.traits.extend(child.traits);
        prog.trait_impls.extend(child.trait_impls);
        prog.externs.extend(child.externs);
        prog.type_aliases.extend(child.type_aliases);
        prog.functions.extend(child.functions);
        prog.constants.extend(child.constants);
        prog.statics.extend(child.statics);
    }
    if !prefix.is_empty() {
        namespace_program(&mut prog,prefix,false);
    }
    Ok(prog)
}
fn namespace_program(prog:&mut Program,prefix:&str,include_nested:bool){
    let mut local_map=std::collections::HashMap::new();
    let mut type_names=std::collections::HashSet::new();
    for r in &prog.records {
        type_names.insert(r.name.clone());
        if !r.name.starts_with('$') && (include_nested || !r.name.contains("::")) { local_map.insert(r.name.clone(),format!("{prefix}::{}",r.name)); }
    }
    for e in &prog.enums {
        type_names.insert(e.name.clone());
        if include_nested || !e.name.contains("::") { local_map.insert(e.name.clone(),format!("{prefix}::{}",e.name)); }
    }
    for f in &prog.functions {
        if !f.name.starts_with('$') && (include_nested || !f.name.contains("::")) {
            let is_method=f.name.split_once("::").is_some_and(|(ty,_)|type_names.contains(ty));
            if !is_method {
                local_map.insert(f.name.clone(),format!("{prefix}::{}",f.name));
            }
        }
    }
    for (c,_,_) in &prog.constants { if include_nested || !c.contains("::") { local_map.insert(c.clone(),format!("{prefix}::{c}")); } }
    apply_aliases_program(prog,&local_map);
    for r in &mut prog.records { if let Some(n)=local_map.get(&r.name) { r.name=n.clone(); } }
    for e in &mut prog.enums { if let Some(n)=local_map.get(&e.name) { e.name=n.clone(); } }
    for f in &mut prog.functions {
        if let Some(n)=local_map.get(&f.name) { f.name=n.clone(); }
        else if let Some((ty,method))=f.name.split_once("::") {
            if let Some(nt)=local_map.get(ty) { f.name=format!("{nt}::{method}"); }
        }
    }
    for (c,_,_) in &mut prog.constants { if let Some(n)=local_map.get(c) { *c=n.clone(); } }
    for s in &mut prog.statics { if let Some(n)=local_map.get(s) { *s=n.clone(); } }
}
fn alias_type(ty:&str,map:&std::collections::HashMap<String,String>)->String {
    if let Some(n)=map.get(ty) { n.clone() }
    else if let Some(r)=ty.strip_prefix("&'static ") { format!("&'static {}",alias_type(r,map)) }
    else if let Some(r)=ty.strip_prefix("&mut ") { format!("&mut {}",alias_type(r,map)) }
    else if let Some(r)=ty.strip_prefix('&') { format!("&{}",alias_type(r,map)) }
    else if let Some(r)=ty.strip_prefix("Box<").and_then(|s|s.strip_suffix('>')) { format!("Box<{}>",alias_type(r,map)) }
    else if let Some(r)=ty.strip_prefix('[').and_then(|s|s.strip_suffix(']')) {
        if let Some((el,len))=r.rsplit_once(';') { format!("[{};{len}]",alias_type(el,map)) }
        else { format!("[{}]",alias_type(r,map)) }
    }
    else if let Some(inner)=ty.strip_prefix('[').and_then(|s|s.strip_suffix(']')) {
        if let Some((el,len))=inner.rsplit_once(';') {
            format!("[{};{}]",alias_type(el.trim(),map),len.trim())
        } else { ty.into() }
    }
    else if let Some((base,rest))=ty.split_once('<').and_then(|(b,r)|r.strip_suffix('>').map(|inner|(b,inner))) {
        let new_base=map.get(base).map(String::as_str).unwrap_or(base);
        let mut args=Vec::new();
        let mut depth=0usize;
        let mut start=0usize;
        for (i,ch) in rest.char_indices() {
            match ch {
                '<'|'['|'('=>depth+=1,
                '>'|']'|')'=>depth=depth.saturating_sub(1),
                ',' if depth==0 => { args.push(alias_type(rest[start..i].trim(),map)); start=i+1; }
                _=>{}
            }
        }
        args.push(alias_type(rest[start..].trim(),map));
        format!("{new_base}<{}>",args.join(","))
    }
    else { ty.into() }
}
fn alias_pat(p:&mut MatchPat,map:&std::collections::HashMap<String,String>) {
    match p {
        MatchPat::Enum(h,_,_)=>{ if let Some(m)=map.get(h) { *h=m.clone(); } }
        MatchPat::Struct(h,_,checks)=>{ if let Some(m)=map.get(h) { *h=m.clone(); } for (_,e) in checks { alias_expr(e,map); } }
        MatchPat::Guard(inner,guard)=>{ alias_pat(inner,map); alias_expr(guard,map); }
        _=>{}
    }
}
fn alias_expr(e:&mut Expr,map:&std::collections::HashMap<String,String>) {
    match e {
        Expr::Call(n,args)=>{
            if let Some(m)=map.get(n) { *n=m.clone(); }
            else if let Some((h,t))=n.split_once("::") { if let Some(mh)=map.get(h) { *n=format!("{mh}::{t}"); } }
            for a in args { alias_expr(a,map); }
        }
        Expr::Record(n,fields)=>{ if let Some(m)=map.get(n) { *n=m.clone(); } for (_,v) in fields { alias_expr(v,map); } }
        Expr::Path(h,_)=>{ if let Some(m)=map.get(h) { *h=m.clone(); } }
        Expr::Name(n)=>{ if let Some(m)=map.get(n) { *n=m.clone(); } }
        Expr::MethodCall(r,_,args)=>{ alias_expr(r,map); for a in args { alias_expr(a,map); } }
        Expr::Cast(x,_)|Expr::Neg(x)|Expr::Not(x)|Expr::Repeat(x,_)|Expr::BorrowTemp(x,_)|Expr::Try(x)=>alias_expr(x,map),
        Expr::Format(_,args)=>{ for a in args { alias_expr(a,map); } }
        Expr::Binary(_,a,b)|Expr::Compare(_,a,b)|Expr::Logical(_,a,b)=>{ alias_expr(a,map); alias_expr(b,map); }
        Expr::If(c,a,b)=>{ alias_expr(c,map); alias_expr(a,map); alias_expr(b,map); }
        Expr::Match(s,arms)=>{ alias_expr(s,map); for (pats,b) in arms { for p in pats { alias_pat(p,map); } alias_expr(b,map); } }
        Expr::Block(stmts,tail)=>{ for st in stmts { alias_stmt(st,map); } if let Some(t)=tail { alias_expr(t,map); } }
        Expr::Array(v)|Expr::Index(_,v)=>{ for x in v { alias_expr(x,map); } }
        Expr::Closure{params,ret,statements,tail,..}=>{
            for (_,t) in params { if let Some(t)=t { *t=alias_type(t,map); } }
            if let Some(r)=ret { *r=alias_type(r,map); }
            for st in statements { alias_stmt(st,map); }
            if let Some(t)=tail { alias_expr(t,map); }
        }
        _=>{}
    }
}
fn alias_stmt(s:&mut Stmt,map:&std::collections::HashMap<String,String>) {
    match s {
        Stmt::Let(_,ty,e)|Stmt::LetMut(_,ty,e)=>{ if let Some(t)=ty { *t=alias_type(t,map); } alias_expr(e,map); }
        Stmt::Assign(_,e)|Stmt::DerefAssign(_,e)|Stmt::FieldAssign(_,_,e)|Stmt::Expr(e)=>alias_expr(e,map),
        Stmt::Compound(p,_,e)=>{ alias_expr(p,map); alias_expr(e,map); }
        Stmt::IndexAssign(_,idx,e)=>{ for x in idx { alias_expr(x,map); } alias_expr(e,map); }
        Stmt::Return(Some(e))=>alias_expr(e,map),
        Stmt::While(c,body)|Stmt::LabeledWhile(_,c,body)=>{ alias_expr(c,map); for st in body { alias_stmt(st,map); } }
        Stmt::ForIn(_,iter,body)=>{ alias_expr(iter,map); for st in body { alias_stmt(st,map); } }
        Stmt::If(c,a,b)=>{ alias_expr(c,map); for st in a.iter_mut().chain(b) { alias_stmt(st,map); } }
        Stmt::Match(sc,arms)=>{ alias_expr(sc,map); for (pats,body) in arms { for p in pats { alias_pat(p,map); } for st in body { alias_stmt(st,map); } } }
        Stmt::Print{args,..}=>{ for a in args { alias_expr(a,map); } }
        _=>{}
    }
}
fn apply_aliases_program(prog:&mut Program,map:&std::collections::HashMap<String,String>) {
    for r in &mut prog.records { for (_,t) in &mut r.fields { *t=alias_type(t,map); } }
    for e in &mut prog.enums { for v in &mut e.variants { for (_,t) in &mut v.fields { *t=alias_type(t,map); } } }
    for (_,t) in &mut prog.type_aliases { *t=alias_type(t,map); }
    for (_,t,e) in &mut prog.constants { *t=alias_type(t,map); alias_expr(e,map); }
    for f in &mut prog.functions {
        for (_,t) in &mut f.params { *t=alias_type(t,map); }
        if let Some(t)=&mut f.result { *t=alias_type(t,map); }
        for s in &mut f.statements { alias_stmt(s,map); }
        if let Some(e)=&mut f.tail { alias_expr(e,map); }
    }
}
pub fn parse(s:&str)->Result<Vec<Function>,String>{Ok(parse_program(s)?.functions)}
#[cfg(test)] mod tests {use super::*;
#[test] fn repr_c_record_parsing(){
    let p=parse_program("#[repr(C)] struct A { z:u8, a:i64 } struct B { x:i32 } fn main()->i32{0}").unwrap();
    assert_eq!(p.records[0].repr,RecordRepr::C);
    assert_eq!(p.records[0].fields[0].0,"z");
    assert_eq!(p.records[1].repr,RecordRepr::Rust);
}
#[test] fn precedence(){let f=parse("fn f(x:i32)->i32 { let y=2; x+y*3 }").unwrap();assert_eq!(f[0].tail,Some(Expr::Binary('+',Box::new(Expr::Name("x".into())),Box::new(Expr::Binary('*',Box::new(Expr::Name("y".into())),Box::new(Expr::Integer("3".into())))))));}
#[test] fn comments_calls(){assert!(parse("/* a /* b */ c */ fn f(){g(1,2,);return;}").is_ok());}
#[test] fn invalid(){for s in ["fn f( {", "fn f(){let x=;}","/*", "fn f(){x", "fn f(){\"unterminated}"]{assert!(parse(s).is_err(),"{s}");}}
}
