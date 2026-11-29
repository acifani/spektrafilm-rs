const http=require('http'),fs=require('fs'),path=require('path'),{spawn}=require('child_process');
const [chrome,page,wgsl,root,profile,out,timeout,...flags]=process.argv.slice(2);
const types={'.html':'text/html','.js':'text/javascript','.wasm':'application/wasm'};let cp,log='';
const done=(c,m)=>{if(m)console.log(m);try{process.kill(-cp.pid,'SIGKILL')}catch{};srv.close();console.log('chrome log tail:',log.slice(-1200));setTimeout(()=>process.exit(c),500);};
const srv=http.createServer((q,r)=>{
 if(q.method==='POST'){const b=[];q.on('data',c=>b.push(c));q.on('end',()=>{const t=Buffer.concat(b);r.end('ok');
  if(q.url==='/out'){fs.writeFileSync(out+'.f64',t);return;}
  fs.writeFileSync(out,t);done(0,'RESULT written '+t.length);});return;}
 if(q.url==='/shaders'){const o={};for(const f of fs.readdirSync(wgsl).sort())if(f.endsWith('.wgsl'))o[f]=fs.readFileSync(path.join(wgsl,f),'utf8');r.end(JSON.stringify(o));return;}
 const u=decodeURIComponent(q.url.split('?')[0]);const f=u==='/'?page:path.join(root,path.normalize(u));
 if(!fs.existsSync(f)){r.statusCode=404;r.end();return;}
 r.setHeader('content-type',types[path.extname(f)]||'application/octet-stream');fs.createReadStream(f).pipe(r);
});
srv.listen(0,'127.0.0.1',()=>{const url='http://127.0.0.1:'+srv.address().port+'/';
 cp=spawn(chrome,['--headless=new','--no-first-run','--disable-background-networking','--disable-component-update','--disable-sync','--enable-logging=stderr','--user-data-dir='+profile,...flags,url],{detached:true});
 cp.stderr.on('data',d=>log+=d);cp.on('error',e=>done(3,String(e)));cp.on('exit',c=>{log+=' [chrome exit '+c+']'});
 setTimeout(()=>done(2,'TIMEOUT'),+timeout);});
