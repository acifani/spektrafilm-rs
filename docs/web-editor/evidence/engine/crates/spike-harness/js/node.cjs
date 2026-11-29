const fs=require('fs'),path=require('path');
const [pkg,data,film,print,config,input,W,H,out]=process.argv.slice(2);
const m=require(path.resolve(pkg,'spike_harness.js'));
console.log('unregistered:',m.probe_fs(film,print));
for(const f of ['profiles/'+film+'.json','profiles/'+print+'.json','luts/spectral_upsampling/irradiance_xy_tc.npy','filters/neutral_print_filters.json'])
  m.register('data/'+f,new Uint8Array(fs.readFileSync(path.join(data,f))));
console.log('registered:',m.probe_fs(film,print));
const b=fs.readFileSync(input),f32=new Float32Array(b.buffer.slice(b.byteOffset,b.byteOffset+b.length));
let t=performance.now();const sim=new m.Sim(film,print,config);console.log('build_ms',(performance.now()-t).toFixed(1));
let r;for(let i=0;i<3;i++){t=performance.now();r=sim.render_cpu(f32,+W,+H);console.log('render['+(i?'warm':'cold')+']',(performance.now()-t).toFixed(1),'ms');}
fs.writeFileSync(out,Buffer.from(r.buffer,r.byteOffset,r.byteLength));console.log('wrote',out,r.length);
