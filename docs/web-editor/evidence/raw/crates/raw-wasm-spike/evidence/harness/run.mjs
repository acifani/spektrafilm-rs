import fs from 'node:fs';
const [,, wasmPath, input, prefix, reps='1'] = process.argv;
const t0=performance.now();
const mod=new WebAssembly.Module(fs.readFileSync(wasmPath));
let mem; const logs=[]; const called=[];
const imports={};
for(const i of WebAssembly.Module.imports(mod)){ if(i.kind!=='function') throw new Error('non-function import '+JSON.stringify(i));
 (imports[i.module]??={})[i.name]= i.name==='host_log' ? (p,l)=>logs.push(Buffer.from(mem.buffer,p,l).toString()) : ()=>{called.push(i.module+'.'+i.name); throw new Error('STUB '+i.module+'.'+i.name)}; }
const x=new WebAssembly.Instance(mod,imports).exports; mem=x.memory; x.init();
const R={imports:WebAssembly.Module.imports(mod).map(i=>i.module+'.'+i.name),compileMs:+(performance.now()-t0).toFixed(0)};
const mb=()=>+(mem.buffer.byteLength/1048576).toFixed(1);
const msg=()=>Buffer.from(mem.buffer,x.get(4),x.get(5)).toString();
const bytes=fs.readFileSync(input);
R.baseMB=mb(); R.fileMB=+(bytes.length/1048576).toFixed(1); R.runs=[];
try{
 for(let n=0;n<+reps;n++){
  x.reset();
  const p=x.alloc(bytes.length)>>>0; new Uint8Array(mem.buffer,p,bytes.length).set(bytes);
  R.stage='decode'; let t=performance.now(); const d=x.decode(p,bytes.length); const dm=performance.now()-t;
  x.dealloc(p,bytes.length);
  R.msg=msg(); if(d){R.status='decode_err';break}
  const afterDecode=mb();
  R.stage='develop'; t=performance.now(); const v=x.develop_raw(); const vm=performance.now()-t;
  if(v){R.status='develop_err';R.msg=msg();break}
  R.runs.push({decodeMs:Math.round(dm),developMs:Math.round(vm),afterDecodeMB:afterDecode,peakMB:mb()});
  R.status='ok';
 }
 if(R.status==='ok'){ R.w=x.get(0);R.h=x.get(1);
  const o=x.get(2)>>>0,l=x.get(3); fs.writeFileSync(prefix+'.wasm.f32',new Uint8Array(mem.buffer,o,l*4)); }
}catch(e){R.status='TRAP';R.error=String(e)}
// The sensor dump is independent of develop, so it is kept even when develop traps.
if(R.stage==='develop'){ try{ x.export_raw(); fs.writeFileSync(prefix+'.wasm.raw',new Uint8Array(mem.buffer,x.get(6)>>>0,x.get(7))); R.rawDump=true }catch(e){R.rawDump=String(e)} }
R.logs=logs;R.stubCalls=called; console.log(JSON.stringify(R));
