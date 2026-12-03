//! Small AArch64 instruction interpreter. Raw code and restricted static Linux ELF execution.
#[derive(Debug)]
struct Segment { base:u64, bytes:Vec<u8>, flags:u32 }
#[derive(Debug)]
pub struct Cpu { pub x: [u64;31], fp:[u64;32], pub pc: usize, pub sp: u64, memory: Vec<u8>, nzcv: [bool;4], code_base: u64, stack_base: u64, segments:Vec<Segment>, heap:Vec<Segment>, next_heap:u64, pub stdout:Vec<u8>, pub stderr:Vec<u8> }
impl Default for Cpu { fn default()->Self { Self{x:[0;31],fp:[0;32],pc:0,sp:65536,memory:vec![0;65536],nzcv:[false;4],code_base:0,stack_base:0,segments:Vec::new(),heap:Vec::new(),next_heap:0x10000000000,stdout:Vec::new(),stderr:Vec::new()} } }
impl Cpu {
    fn read(&self,r:usize)->u64 { if r==31 {0} else {self.x[r]} }
    fn write(&mut self,r:usize,v:u64,wide:bool) { if r!=31 {self.x[r]=if wide {v} else {v as u32 as u64};} }
    /// Run a routine until RET X30 reaches the sentinel. The initial link register is a sentinel.
    pub fn run(&mut self,code:&[u8],limit:usize)->Result<u64,String> {
        self.code_base=0x400000;self.segments=vec![Segment{base:self.code_base,bytes:code.to_vec(),flags:5}];
        self.execute(code,limit,false)
    }
    /// Load one static RX segment and optional R/RW data segments.
    pub fn run_elf(&mut self,file:&[u8],limit:usize)->Result<u64,String>{
        let u16at=|i:usize|->Option<u16>{Some(u16::from_le_bytes(file.get(i..i+2)?.try_into().ok()?))};
        let u32at=|i:usize|->Option<u32>{Some(u32::from_le_bytes(file.get(i..i+4)?.try_into().ok()?))};
        let u64at=|i:usize|->Option<u64>{Some(u64::from_le_bytes(file.get(i..i+8)?.try_into().ok()?))};
        if file.get(..7)!=Some(b"\x7fELF\x02\x01\x01") || u16at(16)!=Some(2) || u16at(18)!=Some(183) || u32at(20)!=Some(1) || u16at(52)!=Some(64) || u16at(54)!=Some(56) {return Err("unsupported ARM64 ELF header".into());}
        let ph=usize::try_from(u64at(32).ok_or("missing program headers")?).map_err(|_|"invalid program headers")?;
        let count=u16at(56).ok_or("missing program header count")? as usize;
        if count==0 || count>64 || ph.checked_add(count*56).filter(|&end|end<=file.len()).is_none(){return Err("invalid program header table".into());}
        let mut segments:Vec<Segment>=Vec::new(); let mut total=0u64;
        for i in 0..count {
            let p=ph+i*56;
            match u32at(p).unwrap(){
                1 => {
                    let off=u64at(p+8).unwrap();let base=u64at(p+16).unwrap();let size=u64at(p+32).unwrap();let align=u64at(p+48).unwrap();
                    let mem=u64at(p+40).unwrap(); let flags=u32at(p+4).unwrap();
                    if size>mem || mem==0 || !matches!(flags,4|5|6) || (flags==5 && (size!=mem || size%4!=0 || base%4!=0)) || (align>1 && (!align.is_power_of_two() || off%align!=base%align)) {return Err("invalid RX segment".into());}
                    let end=off.checked_add(size).filter(|&v|v<=file.len() as u64).ok_or("truncated RX segment")?;
                    let top=base.checked_add(mem).filter(|&v|v<=0x7fff0000).ok_or("segment outside virtual address space")?;
                    if segments.iter().any(|s|base<s.base+s.bytes.len() as u64 && s.base<top){return Err("overlapping ELF segments".into());}
                    total=total.checked_add(mem).filter(|&v|v<=16*1024*1024).ok_or("ELF memory limit exceeded")?;
                    let mut bytes=vec![0;mem as usize];bytes[..size as usize].copy_from_slice(&file[off as usize..end as usize]);segments.push(Segment{base,bytes,flags});
                },
                0 | 6 | 0x6474e551 => {},
                _=>return Err("unsupported ELF segment".into()),
            }
        }
        let mut executable=segments.iter().filter(|s|s.flags==5);
        let rx=executable.next().ok_or("missing RX segment")?;if executable.next().is_some(){return Err("multiple executable segments unsupported".into());}
        let base=rx.base;let code=rx.bytes.clone();
        let entry=u64at(24).ok_or("missing entry")?;
        let offset=entry.checked_sub(base).filter(|&v|v%4==0 && v<code.len() as u64).ok_or("entry outside RX segment")?;
        *self=Self::default();self.code_base=base;self.stack_base=0x7fff0000;self.sp=0x80000000-32;self.pc=offset as usize;
        // Empty argc, argv, envp and AT_NULL auxiliary vector (zero-filled stack).
        self.segments=segments;self.execute(&code,limit,true)
    }
    // Capture guest output without forwarding host syscalls. Linux negative errno values.
    fn linux_write(&mut self) {
        let fd=self.x[0]; let addr=self.x[1]; let count=self.x[2];
        let result=if fd!=1 && fd!=2 {-9i64} else if count==0 {0} else if count>1024*1024 || self.stdout.len()+self.stderr.len()+count as usize>1024*1024 {-28} else {
            let range=|base:u64,bytes:&[u8]|->Option<Vec<u8>> {
                let start=usize::try_from(addr.checked_sub(base)?).ok()?;
                Some(bytes.get(start..start.checked_add(count as usize)?)?.to_vec())
            };
            let data=range(self.stack_base,&self.memory).or_else(||self.segments.iter().chain(self.heap.iter()).find_map(|s|range(s.base,&s.bytes)));
            if let Some(data)=data {if fd==1 {self.stdout.extend(data);} else {self.stderr.extend(data);} count as i64} else {-14}
        };
        self.x[0]=result as u64;
    }
    fn heap_map(&mut self){
        let valid=self.x[0]==0 && self.x[1]>0 && self.x[1]<=64*1024*1024 && self.x[2]==3 && self.x[3]==0x22 && self.x[4]==u64::MAX && self.x[5]==0;
        if !valid {self.x[0]=(-22i64) as u64;return;}
        if self.heap.len()>=4096 {self.x[0]=(-12i64) as u64;return;}
        let length=(self.x[1]+4095)&!4095;
        if self.heap.iter().map(|s|s.bytes.len() as u64).sum::<u64>()+length>64*1024*1024 {self.x[0]=(-12i64) as u64;return;}
        let base=self.next_heap;
        let Some(next)=base.checked_add(length) else{self.x[0]=(-12i64) as u64;return;};
        if self.segments.iter().any(|s|base<s.base+s.bytes.len() as u64 && s.base<next){self.x[0]=(-12i64) as u64;return;}
        self.next_heap=next;self.heap.push(Segment{base,bytes:vec![0;length as usize],flags:6});self.x[0]=base;
    }
    fn heap_unmap(&mut self){
        if self.x[1]==0 || self.x[1]>64*1024*1024 {self.x[0]=(-22i64) as u64;return;}
        if let Some(i)=self.heap.iter().position(|s|s.base==self.x[0] && s.bytes.len() as u64==((self.x[1]+4095)&!4095)){self.heap.swap_remove(i);self.x[0]=0;}else{self.x[0]=(-22i64) as u64;}
    }
    fn execute(&mut self,code:&[u8],limit:usize,linux:bool)->Result<u64,String>{
        if code.len()%4!=0 {return Err("unaligned code length".into());}
        self.heap.clear();self.next_heap=0x10000000000;
        self.x[30]=u64::MAX;
        for _ in 0..limit {
            let end=self.pc.checked_add(4).ok_or("PC overflow")?;
            let w=u32::from_le_bytes(code.get(self.pc..end).ok_or("PC outside code")?.try_into().unwrap());
            if self.pc%4!=0 {return Err("unaligned PC".into());}
            let old=self.pc; self.pc=end;
            let wide=w>>31!=0; let d=(w&31) as usize; let n=((w>>5)&31) as usize; let m=((w>>16)&31) as usize;
            match w {
                _ if matches!(w&0xfffffc00,0x1e270000|0x9e670000)=>{self.fp[d]=if wide{self.read(n)}else{self.read(n) as u32 as u64};},
                _ if matches!(w&0xfffffc00,0x1e260000|0x9e660000)=>{self.write(d,self.fp[n],wide);},
                _ if matches!(w&0xfffffc00,0x1e22c000|0x1e624000)=>{self.fp[d]=if w&0x400000==0{(f32::from_bits(self.fp[n] as u32) as f64).to_bits()}else{(f64::from_bits(self.fp[n]) as f32).to_bits() as u64};},
                _ if matches!(w&0x7fbefc00,0x1e220000)=>{let v=self.read(n);let unsigned=w&0x10000!=0;macro_rules! convert{($t:ty)=>{match (wide,unsigned){(true,true)=>v as $t,(true,false)=>(v as i64) as $t,(false,true)=>(v as u32) as $t,(false,false)=>(v as i32) as $t}}}self.fp[d]=if w&0x400000!=0{convert!(f64).to_bits()}else{convert!(f32).to_bits() as u64};},
                _ if matches!(w&0x7fbefc00,0x1e380000)=>{let v=if w&0x400000!=0{f64::from_bits(self.fp[n])}else{f32::from_bits(self.fp[n] as u32) as f64};let r=match (wide,w&0x10000!=0){(true,true)=>v as u64,(true,false)=>(v as i64) as u64,(false,true)=>(v as u32) as u64,(false,false)=>(v as i32) as u64};self.write(d,r,wide);},
                _ if w&0xffbffc00==0x1e214000=>{self.fp[d]=self.fp[n] ^ if w&0x400000!=0{1u64<<63}else{1u64<<31};},
                _ if matches!(w&0xffa0fc00,0x1e202800|0x1e203800|0x1e200800|0x1e201800)=>{let op=w&0xfc00;macro_rules! calc{($a:expr,$b:expr)=>{{let(a,b)=($a,$b);match op{0x2800=>a+b,0x3800=>a-b,0x0800=>a*b,_=>a/b}}}}self.fp[d]=if w&0x400000!=0{calc!(f64::from_bits(self.fp[n]),f64::from_bits(self.fp[m])).to_bits()}else{calc!(f32::from_bits(self.fp[n] as u32),f32::from_bits(self.fp[m] as u32)).to_bits() as u64};},
                _ if w&0xffa0fc1f==0x1e202000=>{let (a,b)=if w&0x400000!=0{(f64::from_bits(self.fp[n]),f64::from_bits(self.fp[m]))}else{(f32::from_bits(self.fp[n] as u32) as f64,f32::from_bits(self.fp[m] as u32) as f64)};self.nzcv=if a.is_nan()||b.is_nan(){[false,false,true,true]}else if a==b{[false,true,true,false]}else if a<b{[true,false,false,false]}else{[false,false,true,false]};},
                0xd65f03c0 if self.x[30]==u64::MAX && !linux => return Ok(self.x[0]),
                0xd4000001 if self.x[8]==222 => self.heap_map(),
                0xd4000001 if self.x[8]==215 => self.heap_unmap(),
                0xd4000001 if linux && self.x[8]==64 => self.linux_write(),
                0xd4000001 if linux && self.x[8]==93 => return Ok(self.x[0]&255),
                0xd65f03c0 => { self.pc=usize::try_from(self.x[30].checked_sub(self.code_base).ok_or("invalid return address")?).map_err(|_|"invalid return address")?; },
                0xd503201f => {},
                0xd4200000 => return Err("ARM64 arithmetic trap".into()),
                _ if w&0x9f000000==0x10000000 => {
                    let imm=(((w>>5)&0x7ffff)<<2)|((w>>29)&3);
                    let offset=((imm<<11) as i32>>11) as i64;
                    self.write(d,(self.code_base+old as u64).wrapping_add(offset as u64),true);
                },
                _ if w&0x7fe0fc1f==0x6b00001f => {
                    let a=self.read(n);let b=self.read(m);let (a,b,shift)=if wide {(a,b,63)}else{(a as u32 as u64,b as u32 as u64,31)};let r=if wide {a.wrapping_sub(b)}else{(a as u32).wrapping_sub(b as u32) as u64};self.nzcv=[r>>shift!=0,r==0,a>=b,((a^b)&(a^r))>>shift!=0];
                },
                _ if w&0xff000010==0x54000000 => {
                    let [n,z,c,v]=self.nzcv; let take=match w&15 {0=>z,1=>!z,2=>c,3=>!c,4=>n,5=>!n,6=>v,7=>!v,8=>c&&!z,9=>!c||z,10=>n==v,11=>n!=v,12=>!z&&n==v,13=>z||n!=v,_=>true};
                    if take {let offset=((((w>>5)&0x7ffff)<<13) as i32>>13) as i64*4;self.pc=usize::try_from(old as i64+offset).map_err(|_|"negative branch target")?;}
                },
                _ if matches!(w&0xfffffc00,0x13001c00|0x13003c00|0x53001c00|0x53003c00)=>{let a=self.read(n);let v=match w&0xfffffc00{0x13001c00=>a as i8 as i32 as u32,0x13003c00=>a as i16 as i32 as u32,0x53001c00=>a as u8 as u32,_=>a as u16 as u32};self.write(d,v as u64,false);},
                _ if w&0xfffffc00==0x93407c00 => {self.write(d,self.read(n) as i32 as i64 as u64,true);},
                _ if w&0x7fe0fc00==0x1ac00800 => {let (a,b)=if wide {(self.read(n),self.read(m))}else{(self.read(n) as u32 as u64,self.read(m) as u32 as u64)};self.write(d,a.checked_div(b).unwrap_or(0),wide);},
                _ if w&0x7fe0fc00==0x1ac00c00 => {let a=self.read(n);let b=self.read(m);let v=if wide {if b==0 {0}else{(a as i64).wrapping_div(b as i64) as u64}}else{if b as u32==0 {0}else{(a as i32).wrapping_div(b as i32) as u32 as u64}};self.write(d,v,wide);},
                _ if w&0x7fe08000==0x1b008000 => {let a=((w>>10)&31) as usize;self.write(d,self.read(a).wrapping_sub(self.read(n).wrapping_mul(self.read(m))),wide);},
                _ if w&0xffc00000==0x91000000 || w&0xffc00000==0xd1000000 => {
                    let a=if n==31 {self.sp} else {self.read(n)}; let b=((w>>10)&4095) as u64;
                    let v=if w&0x40000000!=0 {a.wrapping_sub(b)} else {a.wrapping_add(b)};
                    if d==31 {self.sp=v;} else {self.write(d,v,true);}
                },
                _ if matches!(w&0xffc00000,0x39000000|0x39400000|0x79000000|0x79400000|0xb9000000|0xb9400000|0xf9000000|0xf9400000) => {
                    let size=1usize<<(w>>30); let base=if n==31 {self.sp} else {self.read(n)};
                    let addr=base.checked_add(((w>>10)&4095) as u64*size as u64).ok_or("memory address overflow")?;
                    let load=w&0x00400000!=0;
                    let bytes=self.read(d).to_le_bytes();
                    let region=if let Some(start)=addr.checked_sub(self.stack_base).and_then(|v|usize::try_from(v).ok()).filter(|&v|v<=self.memory.len().saturating_sub(size)) {
                        &mut self.memory[start..start+size]
                    } else {
                        let segment=self.segments.iter_mut().chain(self.heap.iter_mut()).find(|s|addr.checked_sub(s.base).is_some_and(|v|v.checked_add(size as u64).is_some_and(|end|end<=s.bytes.len() as u64))).ok_or("memory address out of bounds")?;
                        if !load && segment.flags&2==0 {return Err("memory write permission denied".into());}
                        let start=(addr-segment.base) as usize;&mut segment.bytes[start..start+size]
                    };
                    if load {let mut value=[0;8];value[..size].copy_from_slice(region);self.write(d,u64::from_le_bytes(value),size==8);} else {region.copy_from_slice(&bytes[..size]);}
                },
                _ if w&0x7f800000==0x52800000 || w&0x7f800000==0x72800000 => {
                    let shift=((w>>21)&3)*16; if !wide && shift>=32 {return Err("invalid move width".into());}
                    let v=(((w>>5)&65535) as u64)<<shift;
                    let v=if w&0x7f800000==0x72800000 {(self.read(d)&!(65535u64<<shift))|v} else {v}; self.write(d,v,wide);
                },
                _ if matches!(w&0x7fe0fc00,0x1ac02000|0x1ac02400|0x1ac02800) => {
                    let a=self.read(n);let b=(self.read(m)&if wide{63}else{31}) as u32;
                    let v=match w&0x7fe0fc00 {0x1ac02000=>a<<b,0x1ac02400=>if wide{a>>b}else{((a as u32)>>b) as u64},_=>if wide{((a as i64)>>b) as u64}else{((a as i32)>>b) as u32 as u64}};self.write(d,v,wide);
                },
                _ if matches!(w&0x7fe0fc00,0x0a000000|0x2a000000|0x4a000000) => {
                    let a=self.read(n);let b=self.read(m);self.write(d,match w&0x7fe0fc00 {0x0a000000=>a&b,0x2a000000=>a|b,_=>a^b},wide);
                },
                _ if w&0x7fe0fc00==0x0b000000 || w&0x7fe0fc00==0x4b000000 => {
                    let a=self.read(n);let b=self.read(m);self.write(d,if w&0x40000000!=0 {a.wrapping_sub(b)} else {a.wrapping_add(b)},wide);
                },
                _ if w&0x7fe0fc00==0x1b007c00 => self.write(d,self.read(n).wrapping_mul(self.read(m)),wide),
                _ if w&0x7c000000==0x14000000 => {
                    if w>>31!=0 {self.x[30]=self.code_base+end as u64;}
                    let offset=(((w&0x03ffffff)<<6) as i32 >>6) as i64*4;
                    self.pc=usize::try_from(old as i64+offset).map_err(|_|"negative branch target")?;
                },
                _ if w&0x7e000000==0x34000000 => {
                    let v=if wide {self.read(d)} else {self.read(d) as u32 as u64};
                    if (v!=0)==(w&0x01000000!=0) {let offset=((((w>>5)&0x7ffff)<<13) as i32>>13) as i64*4;self.pc=usize::try_from(old as i64+offset).map_err(|_|"negative branch target")?;}
                },
                _=>return Err(format!("unsupported AArch64 instruction {w:08x} at {old:#x}")),
            }
        }
        Err("instruction budget exhausted".into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(words:&[u32])->Result<u64,String>{Cpu::default().run(&words.iter().flat_map(|w|w.to_le_bytes()).collect::<Vec<_>>(),100)}
    #[test] fn arithmetic(){assert_eq!(run(&[0x52800500,0x52800041,0x0b010000,0xd65f03c0]),Ok(42));assert_eq!(run(&[0xd2800020,0xf2e00020,0xd65f03c0]),Ok(0x1000000000001));}
    #[test] fn branches(){assert_eq!(run(&[0x52800060,0x52800021,0x4b010000,0x35ffffe0,0xd65f03c0]),Ok(0));assert!(run(&[0x14000000]).unwrap_err().contains("budget"));}
    #[test] fn memory_bounds() {
        assert!(run(&[0xb94003e0,0xd65f03c0]).unwrap_err().contains("out of bounds"));
        assert!(run(&[0xf90003fe,0xd65f03c0]).unwrap_err().contains("out of bounds"));
        assert_eq!(run(&[0xd10043ff,0xd2800540,0xf90003e0,0xf94003e0,0x910043ff,0xd65f03c0]),Ok(42));
    }
    #[test] fn relocated_elf() {
        // BL +12; exit; return address copied into X0 by ADD X0,X30,#0.
        let words=[0x94000003u32,0xd2800ba8,0xd4000001,0x910003c0,0xd65f03c0];
        let mut file=crate::native::static_elf(words.iter().flat_map(|w|w.to_le_bytes()).collect(),183);
        file[24..32].copy_from_slice(&0x601000u64.to_le_bytes());
        file[80..88].copy_from_slice(&0x600000u64.to_le_bytes());
        let mut cpu=Cpu::default();assert_eq!(cpu.run_elf(&file,100),Ok(4));assert_eq!(cpu.x[0],0x601004);assert_eq!(cpu.sp,0x7fffffe0);
        file[24..32].copy_from_slice(&0x700000u64.to_le_bytes());assert!(cpu.run_elf(&file,100).is_err());
    }
    #[test] fn data_segments() {
        // MOVZ X1,#0x60,LSL #16; LDR W0,[X1]; exit.
        let words=[0xd2a00c01u32,0xb9400020,0xd2800ba8,0xd4000001];
        let mut file=crate::native::static_elf(words.iter().flat_map(|w|w.to_le_bytes()).collect(),183);
        let off=file.len() as u64;file.extend_from_slice(&42u32.to_le_bytes());
        file[56..58].copy_from_slice(&3u16.to_le_bytes());
        let p=176;file[p..p+4].copy_from_slice(&1u32.to_le_bytes());
        file[p+4..p+8].copy_from_slice(&6u32.to_le_bytes());
        for (o,v) in [(8,off),(16,0x600000),(32,4),(40,8),(48,1)] {file[p+o..p+o+8].copy_from_slice(&v.to_le_bytes());}
        let mut cpu=Cpu::default();assert_eq!(cpu.run_elf(&file,100),Ok(42));
        file[4100..4104].copy_from_slice(&0xb9400420u32.to_le_bytes());assert_eq!(cpu.run_elf(&file,100),Ok(0));
        file[4100..4104].copy_from_slice(&0xb9000020u32.to_le_bytes());assert_eq!(cpu.run_elf(&file,100),Ok(0));assert_eq!(cpu.segments.last().unwrap().bytes,[0;8]);
        file[p+4..p+8].copy_from_slice(&4u32.to_le_bytes());assert!(cpu.run_elf(&file,100).unwrap_err().contains("permission"));
        file[p+16..p+24].copy_from_slice(&0x400000u64.to_le_bytes());assert!(cpu.run_elf(&file,100).unwrap_err().contains("overlapping"));
    }
    #[test] fn guest_write() {
        let mut cpu=Cpu::default();cpu.memory[..3].copy_from_slice(b"abc");
        cpu.x[0]=1;cpu.x[1]=0;cpu.x[2]=3;cpu.linux_write();assert_eq!(cpu.stdout,b"abc");assert_eq!(cpu.x[0],3);
        cpu.x[0]=2;cpu.linux_write();assert_eq!(cpu.stderr,b"abc");
        cpu.x[0]=3;cpu.linux_write();assert_eq!(cpu.x[0] as i64,-9);
        cpu.x[0]=1;cpu.x[1]=65535;cpu.linux_write();assert_eq!(cpu.x[0] as i64,-14);
        cpu.x[0]=1;cpu.x[2]=0;cpu.linux_write();assert_eq!(cpu.x[0],0);
        cpu.x[0]=1;cpu.x[2]=1048577;cpu.linux_write();assert_eq!(cpu.x[0] as i64,-28);
    }
    #[test] fn rejects(){assert!(run(&[0xffffffff]).is_err());assert!(run(&[0x14000002]).is_err());assert!(Cpu::default().run(&[1],1).is_err());}
}
