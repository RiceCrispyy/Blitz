//! Explicit crate graph, with immutable content-addressed artifacts.
use std::{collections::{BTreeMap,BTreeSet}, env, ffi::OsString, fs, io, path::PathBuf};
use crate::cache::{digest,field,tree};
fn err(s: impl Into<String>)->io::Error { io::Error::other(s.into()) }
#[derive(Clone)]
struct Node { lib: bool, source: PathBuf, deps: Vec<String> }
fn visit(name:&str,nodes:&BTreeMap<String,Node>,active:&mut BTreeSet<String>,done:&mut BTreeSet<String>,order:&mut Vec<String>)->io::Result<()> {
    if done.contains(name) {return Ok(())} if !active.insert(name.into()) {return Err(err("dependency cycle"))}
    let node=nodes.get(name).ok_or_else(||err(format!("unknown crate {name}")))?;
    for dep in &node.deps { if !nodes.get(dep).is_some_and(|n|n.lib) {return Err(err(format!("dependency {dep} must be a library")))} visit(dep,nodes,active,done,order)?; }
    active.remove(name); done.insert(name.into()); order.push(name.into()); Ok(())
}
struct Scratch(PathBuf);
impl Drop for Scratch {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
pub fn run(args:&[OsString])->io::Result<()> {
    let jobs = match args.len() {
        1 => std::thread::available_parallelism().map(|n|n.get()).unwrap_or(1),
        3 if args[1]=="--jobs" => args[2].to_str().and_then(|s|s.parse::<usize>().ok()).filter(|n|*n>0 && *n<=256).ok_or_else(||err("jobs must be 1..=256"))?,
        _ => return Err(err("usage: blitz graph MANIFEST [--jobs N]")),
    };
    let manifest=fs::canonicalize(&args[0])?; let base=manifest.parent().unwrap();
    let mut nodes=BTreeMap::new();
    for line in fs::read_to_string(&manifest)?.lines() {
        let line=line.trim(); if line.is_empty()||line.starts_with('#'){continue}
        let p:Vec<_>=line.split_whitespace().collect();
        if p.len()<3 || !matches!(p[0],"lib"|"bin") || !p[1].bytes().enumerate().all(|(i,b)|b==b'_'||b.is_ascii_alphabetic()||(i>0&&b.is_ascii_digit())) {return Err(err(format!("invalid manifest line: {line}")))}
        let source=base.join(p[2]); if nodes.insert(p[1].to_owned(),Node{lib:p[0]=="lib",source,deps:p[3..].iter().map(|s|s.to_string()).collect()}).is_some(){return Err(err("duplicate crate"))}
    }
    let mut order=Vec::new(); let mut done=BTreeSet::new(); for name in nodes.keys(){visit(name,&nodes,&mut BTreeSet::new(),&mut done,&mut order)?;}
    let root=base.join(".blitz-graph"); fs::create_dir_all(&root)?;
    let compiler=env::var_os("BLITZ_RUSTC").unwrap_or_else(||"rustc".into());
    let version=crate::backend::command(&compiler)?.arg("-vV").output()?; if !version.status.success(){return Err(err("compiler version failed"))}
    let mut built:BTreeMap<String,(String,PathBuf)>=BTreeMap::new();
    // Scoped workers report completion immediately; only dependency-ready nodes launch.
    std::thread::scope(|scope| -> io::Result<()> {
        let (tx,rx)=std::sync::mpsc::channel();
        let mut pending=order; let mut running=0; let mut failure=None;
        while !pending.is_empty() || running>0 {
            while failure.is_none() && running<jobs {
                let Some(i)=pending.iter().position(|n|nodes[n].deps.iter().all(|d|built.contains_key(d))) else {break};
                let name=pending.remove(i); let node=&nodes[&name];
                // Include only transitive dependencies, not unrelated completed jobs.
                let mut closure=BTreeSet::new(); let mut stack=node.deps.clone();
                while let Some(d)=stack.pop(){if closure.insert(d.clone()){stack.extend(nodes[&d].deps.clone());}}
                let inputs=closure.into_iter().map(|d|{let v=built[&d].clone();(d,v)}).collect();
                let tx=tx.clone(); let root=&root; let compiler=&compiler; let version=&version.stdout;
                scope.spawn(move || {
                    let result=std::panic::catch_unwind(||compile_node(&name,node,&inputs,root,compiler,version)).unwrap_or_else(|_|Err(err("worker panicked")));
                    let _=tx.send((name,result));
                }); running+=1;
            }
            if running==0 {break}
            let (name,result)=rx.recv().map_err(|_|err("worker disconnected"))?; running-=1;
            match result {Ok(value)=>{built.insert(name,value);},Err(e)=>{if failure.is_none(){failure=Some(e);}}}
        }
        if let Some(e)=failure{return Err(e)}
        if !pending.is_empty(){return Err(err("scheduler stalled"))}
        for (name,(_,path)) in &built {if !nodes[name].lib {println!("{}",path.display());}}
        Ok(())
    })
}
fn compile_node(name:&str,node:&Node,built:&BTreeMap<String,(String,PathBuf)>,root:&std::path::Path,compiler:&OsString,version:&[u8])->io::Result<(String,PathBuf)> {
         let scratch=Scratch(root.join(format!(".tmp-{}-{}-{}",name,std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()))); fs::create_dir(&scratch.0)?;
        let mut common:Vec<OsString>=vec![node.source.clone().into_os_string(),"--edition=2024".into(),"--crate-name".into(),name.into(),"--crate-type".into(),if node.lib{"rlib"}else{"bin"}.into()];
        for dep in &node.deps {common.push("--extern".into()); let mut v=OsString::from(format!("{dep}="));v.push(&built[dep].1);common.push(v);}
        for (_,path) in built.values(){common.push("-L".into());let mut v=OsString::from("dependency=");v.push(path.parent().unwrap());common.push(v);}
        let discover=||->io::Result<Vec<PathBuf>>{let dep=scratch.0.join("inputs.d");let mut emit=OsString::from("--emit=dep-info=");emit.push(&dep);let status=crate::backend::command(compiler)?.args(&common).arg(emit).status()?;if !status.success(){return Err(err("dependency discovery failed"))} crate::discovery::parse(&fs::read_to_string(dep)?)};
        let fingerprint=|paths:&[PathBuf]|->io::Result<String>{let mut buf=Vec::new();field(&mut buf,b"blitz-graph-v2");field(&mut buf,version);field(&mut buf,compiler.as_encoded_bytes());field(&mut buf,env::current_dir()?.as_os_str().as_encoded_bytes());field(&mut buf,name.as_bytes());field(&mut buf,if node.lib{b"lib"}else{b"bin"});let mut vars:Vec<_>=env::vars_os().collect();vars.sort();for(k,v)in vars{field(&mut buf,k.as_encoded_bytes());field(&mut buf,v.as_encoded_bytes());}for dep in &node.deps{field(&mut buf,dep.as_bytes());field(&mut buf,built[dep].0.as_bytes());}for p in paths{tree(p,&mut buf)?;}digest(&buf)};
        let key=fingerprint(&discover()?)?;let entry=root.join(&key);let filename=if node.lib{format!("lib{name}-{key}.rlib")}else{format!("{name}{}",env::consts::EXE_SUFFIX)};let artifact=entry.join(&filename);
        let valid=match(fs::read(&artifact),fs::read_to_string(entry.join("sha256"))){(Ok(b),Ok(h))=>digest(&b)?==h,_=>false};
        if valid {eprintln!("blitz: {name}: cached");}else{
            if entry.exists(){return Err(err("corrupt cache entry; remove it before retrying"))}
            eprintln!("blitz: {name}: compile");let out=scratch.0.join(&filename);let status=crate::backend::command(compiler)?.args(&common).arg("-C").arg(format!("metadata={key}")).arg("-o").arg(&out).status()?;if !status.success(){return Err(err("compilation failed"))}
            if fingerprint(&discover()?)?!=key{return Err(err("inputs changed during build; retry"))}
            fs::remove_file(scratch.0.join("inputs.d"))?;fs::write(scratch.0.join("sha256"),digest(&fs::read(&out)?)?)?;fs::rename(&scratch.0,&entry)?;
        }
    Ok((key,artifact))
}
