//! Experimental independent frontend for a deliberately small Rust subset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind { Word(String), Integer(String), StringLiteral(Vec<u8>), Symbol(char), Lifetime(String), Arrow, Compound(char), Compare(String), Logical(String), Eof }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token { pub kind: Kind, pub start: usize, pub end: usize }
// A literal token carries the Rust UTF-8 string bytes after lexing escapes.
// Producing this token does not make string values generally supported.
fn string_literal(s: &str, start: usize) -> Result<Option<(Vec<u8>, usize)>, String> {
    let bytes = s.as_bytes();
    let error = |message| format!("byte {start}: {message}");
    if bytes[start] == b'r' {
        let mut cursor = start + 1;
        while bytes.get(cursor) == Some(&b'#') {
            cursor += 1;
        }
        if bytes.get(cursor) != Some(&b'"') {
            return Ok(None);
        }
        let hashes = cursor - start - 1;
        if hashes > 255 {
            return Err(error("raw string exceeds 255 delimiter hashes"));
        }
        let content = cursor + 1;
        for (end, &b) in bytes.iter().enumerate().skip(content) {
            if b == b'"' && bytes.get(end + 1..end + 1 + hashes)
                .is_some_and(|suffix| suffix.iter().all(|&b| b == b'#'))
            {
                let value = s[content..end].replace("\r\n", "\n");
                if value.contains('\r') { return Err(error("bare carriage return in raw string")); }
                return Ok(Some((value.into_bytes(), end + 1 + hashes)));
            }
        }
        return Err(error("unterminated raw string"));
    }
    if bytes[start] != b'"' {
        return Ok(None);
    }
    let mut value = Vec::new();
    let mut cursor = start + 1;
    while let Some(&b) = bytes.get(cursor) {
        cursor += 1;
        match b {
            b'"' => return Ok(Some((value, cursor))),
            b'\r' if bytes.get(cursor) == Some(&b'\n') => {}
            b'\r' => return Err(error("bare carriage return in string")),
            b'\\' => {
                let escape = bytes.get(cursor).copied().ok_or_else(|| error("unterminated string escape"))?;
                cursor += 1;
                match escape {
                    b'\\' | b'"' | b'\'' => value.push(escape),
                    b'0' => value.push(0),
                    b'n' => value.push(b'\n'),
                    b'r' => value.push(b'\r'),
                    b't' => value.push(b'\t'),
                    b'x' => {
                        let digit = |at| bytes.get(at).copied()
                            .and_then(|b: u8| char::from(b).to_digit(16))
                            .ok_or_else(|| error("invalid two-digit ASCII escape"));
                        let byte = digit(cursor)? * 16 + digit(cursor + 1)?;
                        if byte > 127 { return Err(error("string hex escape exceeds ASCII")); }
                        value.push(byte as u8);
                        cursor += 2;
                    }
                    b'u' => {
                        if bytes.get(cursor) != Some(&b'{') {
                            return Err(error("Unicode escape requires braces"));
                        }
                        cursor += 1;
                        let mut scalar = 0;
                        let mut digits = 0;
                        while let Some(&b) = bytes.get(cursor) {
                            if b == b'}' { break; }
                            cursor += 1;
                            if b == b'_' && digits > 0 { continue; }
                            let digit = char::from(b).to_digit(16)
                                .ok_or_else(|| error("invalid Unicode escape digit"))?;
                            digits += 1;
                            if digits > 6 { return Err(error("Unicode escape has more than six digits")); }
                            scalar = scalar * 16 + digit;
                        }
                        if digits == 0 || bytes.get(cursor) != Some(&b'}') {
                            return Err(error("unterminated or empty Unicode escape"));
                        }
                        cursor += 1;
                        let scalar = char::from_u32(scalar).ok_or_else(|| error("invalid Unicode scalar"))?;
                        value.extend_from_slice(scalar.encode_utf8(&mut [0; 4]).as_bytes());
                    }
                    b'\n' | b'\r' if escape == b'\n' || bytes.get(cursor) == Some(&b'\n') => {
                        while bytes.get(cursor).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')) {
                            if bytes[cursor] == b'\r' && bytes.get(cursor + 1) != Some(&b'\n') {
                                return Err(error("bare carriage return in string continuation"));
                            }
                            cursor += 1;
                        }
                    }
                    _ => return Err(error("unsupported string escape")),
                }
            }
            _ => value.push(b),
        }
    }
    Err(error("unterminated string"))
}

pub fn lex(s: &str) -> Result<Vec<Token>, String> {
    let b=s.as_bytes(); let mut i=0; let mut out=Vec::new();
    while i<b.len() {
        let start=i;
        if b[i].is_ascii_whitespace() { i+=1; continue; }
        if b[i..].starts_with(b"//") { while i<b.len() && b[i]!=b'\n' {i+=1;} continue; }
        if b[i..].starts_with(b"/*") { i+=2; let mut depth=1; while i<b.len() && depth>0 { if b[i..].starts_with(b"/*") {depth+=1;i+=2;} else if b[i..].starts_with(b"*/") {depth-=1;i+=2;} else {i+=1;} } if depth!=0 {return Err(format!("byte {start}: unterminated comment"));} continue; }
        let kind=if let Some((value, end)) = string_literal(s, i)? {
            i=end;
            Kind::StringLiteral(value)
        } else if b[i].is_ascii_alphabetic() || b[i]==b'_' { i+=1; while i<b.len() && (b[i].is_ascii_alphanumeric() || b[i]==b'_') {i+=1;} Kind::Word(s[start..i].into()) }
        else if b[i]==b'\'' {i+=1;let a=i;if !b.get(i).is_some_and(|c|c.is_ascii_alphabetic()||*c==b'_'){return Err(format!("byte {start}: expected lifetime name"));}while i<b.len()&&(b[i].is_ascii_alphanumeric()||b[i]==b'_'){i+=1;}Kind::Lifetime(s[a..i].into())}
        else if b[i].is_ascii_digit() {
            let radix=b[i..].starts_with(b"0x")||b[i..].starts_with(b"0o")||b[i..].starts_with(b"0b");
            i+=1;while i<b.len() && (b[i].is_ascii_alphanumeric() || b[i]==b'_'){i+=1;}
            if !radix && b.get(i)==Some(&b'.') && b.get(i+1).is_some_and(u8::is_ascii_digit) {i+=1;while i<b.len() && (b[i].is_ascii_alphanumeric()||b[i]==b'_'){i+=1;}}
            if !radix && !s[start..i].ends_with("size") && matches!(b.get(i.wrapping_sub(1)),Some(b'e'|b'E')) && matches!(b.get(i),Some(b'+'|b'-')) {i+=1;while i<b.len() && (b[i].is_ascii_alphanumeric()||b[i]==b'_'){i+=1;}}
            Kind::Integer(s[start..i].into())
        }
        else if b[i..].starts_with(b"<<=") || b[i..].starts_with(b">>=") {i+=3;Kind::Compound(b[start] as char)}
        else if b"+-*/%&|^".contains(&b[i]) && b.get(i+1)==Some(&b'=') {i+=2;Kind::Compound(b[start] as char)}
        else if b[i..].starts_with(b"->") {i+=2;Kind::Arrow}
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputStream { Stdout, Stderr }
impl OutputStream {
    pub(crate) fn fd(self) -> i32 {
        match self { Self::Stdout => 1, Self::Stderr => 2 }
    }
}
#[derive(Debug, PartialEq, Eq)]
#[derive(Clone)]
pub enum Expr { WriteLiteral(OutputStream, Vec<u8>), Borrow(String,bool), Deref(String), Cast(Box<Expr>,String), Record(String,Vec<(String,Expr)>), Array(Vec<Expr>), Repeat(Box<Expr>,usize), Field(String,String), Index(String,Vec<Expr>), Bool(bool), Not(Box<Expr>), Logical(String,Box<Expr>,Box<Expr>), Compare(String,Box<Expr>,Box<Expr>), If(Box<Expr>,Box<Expr>,Box<Expr>), Integer(String), Name(String), Neg(Box<Expr>), Binary(char,Box<Expr>,Box<Expr>), Call(String,Vec<Expr>) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt { ByteSliceIter { binding: String, name: String, body: Vec<Stmt> }, DerefAssign(String,Expr), Compound(Expr,char,Expr), Let(String,Option<String>,Expr), LetMut(String,Option<String>,Expr), Assign(String,Expr), FieldAssign(String,String,Expr), IndexAssign(String,Vec<Expr>,Expr), While(Expr,Vec<Stmt>), If(Expr,Vec<Stmt>,Vec<Stmt>), Break, Continue, Return(Option<Expr>), Expr(Expr) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function { pub name:String, pub lifetime_bounds:Vec<(String,String)>, pub param_lifetimes:Vec<Option<String>>, pub result_lifetime:Option<String>, pub params:Vec<(String,String)>, pub result:Option<String>, pub statements:Vec<Stmt>, pub tail:Option<Expr> }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordRepr { Rust, C }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record { pub name:String, pub fields:Vec<(String,String)>, pub repr:RecordRepr }
#[derive(Debug, PartialEq, Eq)]
pub struct Program { pub records:Vec<Record>, pub functions:Vec<Function>, pub constants:Vec<(String,String,Expr)>, pub statics:Vec<String> }
struct Parser { tokens:Vec<Token>, i:usize, tuples:Vec<Record>, pending:Vec<Stmt>, unsafe_depth:usize }
impl Parser {
    fn peek(&self)->&Kind {&self.tokens[self.i].kind}
    fn err(&self,msg:&str)->String {format!("byte {}: {msg}",self.tokens[self.i].start)}
    fn eat(&mut self,k:Kind)->bool {if *self.peek()==k {self.i+=1;true}else{false}}
    fn sym(&mut self,c:char)->bool {self.eat(Kind::Symbol(c))}
    fn expect(&mut self,c:char)->Result<(),String>{if self.sym(c){Ok(())}else{Err(self.err(&format!("expected '{c}'")))}}
    fn word(&mut self,w:&str)->bool {self.eat(Kind::Word(w.into()))}
    fn array_length(&mut self)->Result<usize,String>{
        if let Kind::Integer(s)=self.peek(){let n=s.strip_suffix("usize").unwrap_or(s).replace('_', "").parse::<usize>().map_err(|_|self.err("expected decimal array length"))?;self.i+=1;if !(1..=256).contains(&n){return Err(self.err("array length must be 1..=256"));}Ok(n)}else{Err(self.err("expected array length"))}
    }
    fn tuple_type(&mut self, types:Vec<String>)->Result<String,String>{
        if types.is_empty() || types.len()>256 || types.iter().any(|t|!matches!(t.as_str(),"i8"|"u8"|"i16"|"u16"|"i32"|"i64"|"u32"|"u64"|"usize"|"isize"|"bool")){return Err(self.err("tuple requires 1..=256 scalar fields"));}
        let name=format!("$tuple_{}",types.join("_"));
        if !self.tuples.iter().any(|r|r.name==name){self.tuples.push(Record{name:name.clone(),fields:types.into_iter().enumerate().map(|(i,t)|(i.to_string(),t)).collect(),repr:RecordRepr::Rust});}Ok(name)
    }
    fn field(&mut self)->Result<String,String>{if let Kind::Integer(n)=self.peek(){if n.parse::<usize>().is_ok() && (n=="0" || !n.starts_with('0')){let n=n.clone();self.i+=1;return Ok(n);}}self.name()}
    fn tuple_literal(&mut self, values:Vec<Expr>)->Result<Expr,String>{let types=values.iter().map(|e|match e{Expr::Bool(_)=>"bool",Expr::Integer(n)=>["i8","u8","i16","u16","usize","isize","i64","u64","u32","i32"].into_iter().find(|t|n.ends_with(t)).unwrap_or("i32"),_=>"i32"}.to_string()).collect();let name=self.tuple_type(types)?;Ok(Expr::Record(name,values.into_iter().enumerate().map(|(i,e)|(i.to_string(),e)).collect()))}
    fn binding_type(&mut self)->Result<String,String>{
        let saved=self.i;
        if self.sym('&') && self.lifetime().as_deref()==Some("static") {
            if self.word("mut"){return Err(self.err("mutable static binding unsupported"));}
            return Ok(format!("&'static {}",self.local_type()?));
        }
        self.i=saved;self.local_type()
    }
    fn local_type(&mut self)->Result<String,String>{self.local_type_depth(0)}
    fn local_type_depth(&mut self,depth:usize)->Result<String,String>{if depth>=32{return Err(self.err("array type nesting limit"));}if self.sym('*'){let m=if self.word("mut"){true}else if self.word("const"){false}else{return Err(self.err("expected raw pointer mut or const"));};let t=self.name()?;Ok(format!("*{}{t}",if m{"mut "}else{"const "}))}else if self.sym('&'){let m=self.word("mut");let t=self.local_type_depth(depth+1)?;Ok(format!("&{}{t}",if m{"mut "}else{""}))}else if self.sym('('){let mut types=vec![self.local_type_depth(depth+1)?];if !self.sym(','){self.expect(')')?;return Ok(types.remove(0));}while !self.sym(')'){types.push(self.local_type_depth(depth+1)?);if !self.sym(','){self.expect(')')?;break;}}self.tuple_type(types)}else if self.sym('['){let t=self.local_type_depth(depth+1)?;if self.sym(']'){return Ok(format!("[{t}]"));}self.expect(';')?;let n=self.array_length()?;self.expect(']')?;Ok(format!("[{t};{n}]"))}else if self.word("Box"){if self.peek()!=&Kind::Compare("<".into()){return Err(self.err("expected Box<T>"));}self.i+=1;let t=self.local_type_depth(depth+1)?;if self.peek()!=&Kind::Compare(">".into()){return Err(self.err("expected >"));}self.i+=1;Ok(format!("Box<{t}>"))}else{self.name()}}
    fn name(&mut self)->Result<String,String>{if let Kind::Word(w)=self.peek(){if ["fn","let","return","mut","pub","if","else","loop","while","for","in","break","continue","match","struct","enum","use","mod","impl","trait","const","static","true","false","_"].contains(&w.as_str()){return Err(self.err("expected identifier"));}let w=w.clone();self.i+=1;Ok(w)}else{Err(self.err("expected identifier"))}}
    fn literal_output(&mut self, macro_name: &str) -> Result<Expr, String> {
        let (stream, newline) = match macro_name {
            "print" => (OutputStream::Stdout, false),
            "println" => (OutputStream::Stdout, true),
            "eprint" => (OutputStream::Stderr, false),
            "eprintln" => (OutputStream::Stderr, true),
            _ => return Err(self.err("unsupported macro in independent compilation")),
        };
        let closing = match self.peek() {
            Kind::Symbol('(') => ')',
            Kind::Symbol('[') => ']',
            Kind::Symbol('{') => '}',
            _ => return Err(self.err("expected macro delimiters")),
        };
        self.i += 1;
        let mut output = Vec::new();
        if self.sym(closing) {
            if !newline { return Err(self.err("print macro requires a string literal")); }
        } else {
            let Kind::StringLiteral(bytes) = self.peek() else {
                return Err(self.err("native print macros require a string literal"));
            };
            let mut content = bytes.iter();
            while let Some(&b) = content.next() {
                if matches!(b, b'{' | b'}') && content.next() != Some(&b) {
                    return Err(self.err("native print macros do not support format fields; escape literal braces as {{ or }}"));
                }
                output.push(b);
            }
            self.i += 1;
            self.sym(',');
            if !self.sym(closing) {
                return Err(self.err("native print macros do not support format arguments"));
            }
        }
        if newline { output.push(b'\n'); }
        Ok(Expr::WriteLiteral(stream, output))
    }
    fn expr(&mut self,min:u8,depth:u16)->Result<Expr,String>{
        if depth>128{return Err(self.err("expression nesting limit exceeded"));}
        let mut lhs=if self.word("true"){Expr::Bool(true)}else if self.word("false"){Expr::Bool(false)}else if self.word("if"){let cond=self.expr(0,depth+1)?;self.expect('{')?;let yes=self.expr(0,depth+1)?;self.expect('}')?;if !self.word("else"){return Err(self.err("expected else"));}self.expect('{')?;let no=self.expr(0,depth+1)?;self.expect('}')?;Expr::If(Box::new(cond),Box::new(yes),Box::new(no))}else if self.word("unsafe"){self.expect('{')?;self.unsafe_depth+=1;let e=self.expr(0,depth+1)?;self.unsafe_depth-=1;self.expect('}')?;e}else if self.sym('&'){let raw=self.word("raw");let m=if raw{if self.word("mut"){true}else if self.word("const"){false}else{return Err(self.err("expected raw mut or const"));}}else{self.word("mut")};{let boxed=self.sym('*');if boxed&&raw{return Err(self.err("raw Box borrow unsupported"));}let mut n=self.name()?;if boxed{n=format!("$box_deref${n}");}while self.sym('.'){n.push('.');n.push_str(&self.field()?);}if !n.contains('.') {while self.sym('['){let k=match self.peek().clone(){
                        Kind::Integer(k)=>{self.i+=1;k},
                        Kind::Word(_) if !raw && !boxed => format!("$dynamic${}",self.name()?),
                        _=>return Err(self.err("borrow index must be a constant or local identifier")),
                    };self.expect(']')?;n.push('[');n.push_str(&k);}}if raw{n=format!("$raw${n}");}Expr::Borrow(n,m)}}else if self.sym('*'){let n=self.name()?;if self.sym('('){let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}Expr::Call(format!("$deref_call${n}"),args)}else{Expr::Deref(if self.unsafe_depth>0{format!("$unsafe${n}")}else{n})}}else if self.sym('!'){Expr::Not(Box::new(self.expr(11,depth+1)?))}else if self.sym('-'){Expr::Neg(Box::new(self.expr(11,depth+1)?))}else if self.sym('['){let mut a=Vec::new();if self.sym(']'){Expr::Array(a)}else{let first=self.expr(0,depth+1)?;if self.sym(';'){let n=self.array_length()?;self.expect(']')?;Expr::Repeat(Box::new(first),n)}else{a.push(first);while !self.sym(']'){self.expect(',')?;if self.sym(']'){break;}a.push(self.expr(0,depth+1)?);}Expr::Array(a)}}}else if self.sym('('){let e=self.expr(0,depth+1)?;if self.sym(','){let mut values=vec![e];while !self.sym(')'){values.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}self.tuple_literal(values)?}else{self.expect(')')?;e}}else if let Kind::Integer(n)=self.peek(){let n=n.clone();self.i+=1;Expr::Integer(n)}else{let mut n=self.name()?;if n=="Box" && self.sym(':'){self.expect(':')?;if !self.word("new"){return Err(self.err("expected Box::new"));}n="$box_new".into();}if self.sym('!'){self.literal_output(&n)?}else if self.sym('('){let mut args=Vec::new();while !self.sym(')'){args.push(self.expr(0,depth+1)?);if !self.sym(','){self.expect(')')?;break;}}{let n=if matches!(n.as_str(),"blitz_alloc"|"blitz_free"|"blitz_load_u64"|"blitz_store_u64"|"blitz_alloc_bytes"|"blitz_free_bytes"|"blitz_load_i8"|"blitz_store_i8"|"blitz_load_u8"|"blitz_store_u8"|"blitz_load_i16"|"blitz_store_i16"|"blitz_load_u16"|"blitz_store_u16"|"blitz_load_i32"|"blitz_store_i32"|"blitz_load_u32"|"blitz_store_u32"|"blitz_load_i64"|"blitz_store_i64"|"blitz_load_isize"|"blitz_store_isize"|"blitz_load_usize"|"blitz_store_usize"|"blitz_load_f32"|"blitz_store_f32"|"blitz_load_f64"|"blitz_store_f64"){if self.unsafe_depth==0{return Err(self.err("heap intrinsics require unsafe"));}format!("$heap${n}")}else{n};Expr::Call(n,args)}}else if self.sym('.') {let field=self.field()?;if self.sym('('){if field=="len"{self.expect(')')?;Expr::Call(format!("$byte_slice_len${n}"),vec![])}else{if !matches!(field.as_str(),"add"|"sub"|"offset")||self.unsafe_depth==0{return Err(self.err("supported pointer offsets require unsafe"));}let offset=self.expr(0,depth+1)?;self.expect(')')?;Expr::Call(format!("$pointer_{field}"),vec![Expr::Name(n),offset])}}else{let mut field=field;while self.sym('.') {field.push('.');field.push_str(&self.field()?);}Expr::Field(n,field)}} else if self.sym('['){let index=self.expr(0,depth+1)?;self.expect(']')?;{let mut indices=vec![index];while self.sym('['){indices.push(self.expr(0,depth+1)?);self.expect(']')?;}Expr::Index(n,indices)}}else if *self.peek()==Kind::Symbol('{') && self.tokens.get(self.i+2).is_some_and(|t|t.kind==Kind::Symbol(':')) {self.i+=1;let mut fields=Vec::new();while !self.sym('}'){let field=self.name()?;self.expect(':')?;fields.push((field,self.expr(0,depth+1)?));if !self.sym(','){self.expect('}')?;break;}}Expr::Record(n,fields)}else{Expr::Name(n)}};
        loop {if min<=10 && self.word("as"){lhs=Expr::Cast(Box::new(lhs),self.name()?);continue;}if let Kind::Logical(op)=self.peek(){let p=if op=="||"{1}else{2};if min>p{break;}let op=op.clone();self.i+=1;let rhs=self.expr(p+1,depth+1)?;lhs=Expr::Logical(op,Box::new(lhs),Box::new(rhs));continue;}if let Kind::Compare(op)=self.peek(){if min>3{break;}if matches!(lhs,Expr::Compare(..)){return Err(self.err("chained comparisons are unsupported"));}let op=op.clone();self.i+=1;let rhs=self.expr(4,depth+1)?;lhs=Expr::Compare(op,Box::new(lhs),Box::new(rhs));continue;}let (op,p)=match self.peek(){Kind::Symbol(c @ '|')=>(*c,4),Kind::Symbol(c @ '^')=>(*c,5),Kind::Symbol(c @ '&')=>(*c,6),Kind::Symbol(c @ ('<'|'>'))=>(*c,7),Kind::Symbol(c @ ('+'|'-'))=>(*c,8),Kind::Symbol(c @ ('*'|'/'|'%'))=>(*c,9),_=>break};if p<min{break;}self.i+=1;let rhs=self.expr(p+1,depth+1)?;lhs=Expr::Binary(op,Box::new(lhs),Box::new(rhs));}Ok(lhs)
    }
    fn statement_block(&mut self,depth:u16)->Result<Vec<Stmt>,String>{
        self.expect('{')?;let mut body=Vec::new();
        while !self.sym('}') {if let Some(stmt)=self.statement(depth+1)?{body.push(stmt);body.append(&mut self.pending);}else{let e=self.expr(0,0)?;self.expect(';')?;body.push(Stmt::Expr(e));}}
        Ok(body)
    }
    fn conditional_statement(&mut self,depth:u16)->Result<Stmt,String>{
        if depth>128{return Err(self.err("statement nesting limit exceeded"));}
        let cond=self.expr(0,0)?;let yes=self.statement_block(depth)?;
        let no=if self.word("else"){if self.word("if"){vec![self.conditional_statement(depth+1)?]}else{self.statement_block(depth)?}}else{Vec::new()};
        Ok(Stmt::If(cond,yes,no))
    }
    fn statement(&mut self,depth:u16)->Result<Option<Stmt>,String>{
        if depth>128{return Err(self.err("statement nesting limit exceeded"));}
        if matches!(self.peek(),Kind::Word(w) if w=="if") {
            let saved=self.i;let pending=self.pending.len();self.i+=1;
            match self.conditional_statement(depth){Ok(stmt)=>{self.sym(';');return Ok(Some(stmt));},Err(_)=>{self.i=saved;self.pending.truncate(pending);}}
        }
        if *self.peek()==Kind::Symbol('{'){let saved=self.i;let pending=self.pending.len();if let Ok(body)=self.statement_block(depth){self.sym(';');return Ok(Some(Stmt::If(Expr::Bool(true),body,vec![])));}self.i=saved;self.pending.truncate(pending);}
        if self.word("let"){if self.sym('('){let mut names=vec![];while !self.sym(')'){let mutable=self.word("mut");let name=if self.word("_"){None}else{Some(self.name()?)};names.push((name,mutable));if !self.sym(','){self.expect(')')?;break;}}let ty=if self.sym(':'){Some(self.local_type()?)}else{None};self.expect('=')?;let e=self.expr(0,0)?;self.expect(';')?;let temp=format!("$destructure_{}_{}",names.len(),self.i);for (i,(name,mutable)) in names.into_iter().enumerate(){if let Some(name)=name{let e=Expr::Field(temp.clone(),i.to_string());self.pending.push(if mutable{Stmt::LetMut(name,None,e)}else{Stmt::Let(name,None,e)});}}return Ok(Some(Stmt::Let(temp,ty,e)));}let mutable=self.word("mut");let n=self.name()?;let ty=if self.sym(':'){Some(self.binding_type()?)}else{None};self.expect('=')?;let e=self.expr(0,0)?;self.expect(';')?;return Ok(Some(if mutable{Stmt::LetMut(n,ty,e)}else{Stmt::Let(n,ty,e)}));}
        if self.word("return"){let e=if self.sym(';'){None}else{let e=self.expr(0,0)?;self.expect(';')?;Some(e)};return Ok(Some(Stmt::Return(e)));}
        if self.word("break"){self.expect(';')?;return Ok(Some(Stmt::Break));}
        if self.word("continue"){self.expect(';')?;return Ok(Some(Stmt::Continue));}
        if self.word("for") {
            let binding = self.name()?;
            if !self.word("in") { return Err(self.err("expected 'in' after iterator binding")); }
            let name = self.name()?;
            if !self.sym('.') || !self.word("iter_mut") {
                return Err(self.err("only 'for item in slice.iter_mut()' is supported"));
            }
            self.expect('(')?;
            self.expect(')')?;
            let body = self.statement_block(depth)?;
            self.sym(';');
            return Ok(Some(Stmt::ByteSliceIter { binding, name, body }));
        }
        if self.word("while"){let cond=self.expr(0,0)?;self.expect('{')?;let mut body=Vec::new();while !self.sym('}'){if let Some(stmt)=self.statement(depth+1)?{body.push(stmt);body.append(&mut self.pending);}else{let e=self.expr(0,0)?;self.expect(';')?;body.push(Stmt::Expr(e));}}return Ok(Some(Stmt::While(cond,body)));}
        if matches!(self.peek(),Kind::Word(w) if w=="unsafe"){let saved=self.i;self.i+=1;self.unsafe_depth+=1;let body=self.statement_block(depth);self.unsafe_depth-=1;if let Ok(body)=body{self.sym(';');return Ok(Some(Stmt::If(Expr::Bool(true),body,vec![])));}self.i=saved;}
        if *self.peek()==Kind::Symbol('*') {let saved=self.i;self.i+=1;if let Ok(n)=self.name(){let n=if self.unsafe_depth>0{format!("$unsafe${n}")}else{n};if self.sym('='){let e=self.expr(0,0)?;self.expect(';')?;return Ok(Some(Stmt::DerefAssign(n,e)));}if let Kind::Compound(op)=self.peek(){let op=*op;self.i+=1;let e=self.expr(0,0)?;self.expect(';')?;return Ok(Some(Stmt::DerefAssign(n.clone(),Expr::Binary(op,Box::new(Expr::Deref(n)),Box::new(e)))));}}self.i=saved;}
        if matches!(self.peek(),Kind::Word(_)) {
            let saved=self.i;
            if let Ok(place)=self.expr(11,0) {
                if let Kind::Compound(op)=self.peek() {
                    let op=*op;self.i+=1;
                    if !matches!(place,Expr::Name(..)|Expr::Field(..)|Expr::Index(..)){return Err(self.err("invalid compound assignment target"));}
                    let rhs=self.expr(0,0)?;self.expect(';')?;
                    return Ok(Some(Stmt::Compound(place,op,rhs)));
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
        if self.sym('&'){let lifetime=self.lifetime();if lifetime.as_ref().is_some_and(|n|n!="static"&&!declared.contains(n)){return Err(self.err("undeclared or unsupported lifetime"));}let m=self.word("mut");let t=self.local_type()?;Ok((format!("&{}{t}",if m{"mut "}else{""}),lifetime))}else{Ok((self.local_type()?,None))}
    }
    fn function(&mut self)->Result<Function,String>{
        if !self.word("fn"){return Err(self.err("expected fn"));}let name=self.name()?;let mut declared=Vec::new();let mut lifetime_bounds=Vec::new();if self.eat(Kind::Compare("<".into())){loop{let n=self.lifetime().ok_or_else(||self.err("expected lifetime parameter"))?;if n=="static"||n=="_"||declared.contains(&n){return Err(self.err("invalid lifetime parameter"));}declared.push(n.clone());if self.sym(':'){loop{let bound=self.lifetime().ok_or_else(||self.err("expected lifetime bound"))?;lifetime_bounds.push((n.clone(),bound));if !self.sym('+'){break;}}}if self.eat(Kind::Compare(">".into())){break;}self.expect(',')?;if self.eat(Kind::Compare(">".into())){break;}}}self.expect('(')?;let mut params=Vec::new();let mut param_lifetimes=Vec::new();while !self.sym(')'){let n=self.name()?;self.expect(':')?;let (t,l)=self.signature_type(&declared)?;params.push((n,t));param_lifetimes.push(l);if !self.sym(','){self.expect(')')?;break;}}
        let (result,result_lifetime)=if self.eat(Kind::Arrow){let (t,l)=self.signature_type(&declared)?;(Some(t),l)}else{(None,None)};if self.word("where"){loop{let n=self.lifetime().ok_or_else(||self.err("expected lifetime in where clause"))?;self.expect(':')?;loop{let bound=self.lifetime().ok_or_else(||self.err("expected lifetime bound"))?;lifetime_bounds.push((n.clone(),bound));if !self.sym('+'){break;}}if !self.sym(',')||*self.peek()==Kind::Symbol('{'){break;}}}if lifetime_bounds.iter().any(|(a,b)|!declared.contains(a)||!declared.contains(b)){return Err(self.err("undeclared lifetime bound"));}self.expect('{')?;let mut statements=Vec::new();let mut tail=None;
        while !self.sym('}') {if let Some(stmt)=self.statement(0)? {statements.push(stmt);statements.append(&mut self.pending);}else{let e=self.expr(0,0)?;if self.sym(';'){statements.push(Stmt::Expr(e));}else{self.expect('}')?;tail=Some(e);break;}}}
        Ok(Function{name,params,result,statements,tail,param_lifetimes,result_lifetime,lifetime_bounds})
    }
}
pub fn parse_program(s:&str)->Result<Program,String>{let mut p=Parser{tokens:lex(s)?,i:0,tuples:vec![],pending:vec![],unsafe_depth:0};let mut functions=Vec::new();let mut records=Vec::new();let mut constants=Vec::new();let mut statics=Vec::new();while *p.peek()!=Kind::Eof{if matches!(p.peek(), Kind::Word(w) if w=="use"){return Err(p.err("use imports are not supported by the independent native frontend"));}if p.word("const") || p.peek()==&Kind::Word("static".into()){let is_static=p.word("static");let n=p.name()?;if is_static{statics.push(n.clone());}p.expect(':')?;let t=p.local_type()?;p.expect('=')?;let e=p.expr(0,0)?;p.expect(';')?;constants.push((n,t,e));}else {let repr=if p.sym('#'){p.expect('[')?;if !p.word("repr"){return Err(p.err("only repr attributes on records are supported"));}p.expect('(')?;if !p.word("C"){return Err(p.err("only repr(C) is supported"));}p.expect(')')?;p.expect(']')?;RecordRepr::C}else{RecordRepr::Rust};if p.word("struct"){let name=p.name()?;p.expect('{')?;let mut fields=Vec::new();while !p.sym('}'){let field=p.name()?;p.expect(':')?;fields.push((field,p.name()?));if !p.sym(','){p.expect('}')?;break;}}records.push(Record{name,fields,repr});}else{if repr!=RecordRepr::Rust{return Err(p.err("repr(C) requires a struct declaration"));}functions.push(p.function()?);}}}records.extend(p.tuples);Ok(Program{records,functions,constants,statics})}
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
#[test] fn invalid(){for s in ["fn f( {", "fn f(){let x=;}","/*", "fn f(){x", "fn f(){\"hi\"}"]{assert!(parse(s).is_err(),"{s}");}}
}
