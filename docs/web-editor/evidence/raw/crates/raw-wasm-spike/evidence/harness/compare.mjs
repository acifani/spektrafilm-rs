import fs from 'node:fs';
const [,,a,b,kind]=process.argv;
const sa=fs.statSync(a).size,sb=fs.statSync(b).size; if(sa!==sb){console.log(JSON.stringify({kind,sizeMismatch:[sa,sb]}));process.exit(0)}
const N=1<<22,fa=fs.openSync(a),fb=fs.openSync(b),A=Buffer.alloc(N),B=Buffer.alloc(N);
let n=0,same=0,max=0,sum=0,nan=0,pos=0;
while(pos<sa){const l=fs.readSync(fa,A,0,N,pos);const m=fs.readSync(fb,B,0,l,pos);if(m!==l)throw new Error('short read');pos+=l;
 if(kind==='raw'){for(let i=0;i<l;i++){n++;if(A[i]===B[i])same++}}
 else{const x=new Float32Array(A.buffer,A.byteOffset,l/4),y=new Float32Array(B.buffer,B.byteOffset,l/4),xi=new Uint32Array(A.buffer,A.byteOffset,l/4),yi=new Uint32Array(B.buffer,B.byteOffset,l/4);
  for(let i=0;i<x.length;i++){n++;if(xi[i]===yi[i]){same++;if(x[i]!==x[i])nan++;continue}const d=Math.abs(x[i]-y[i]);if(d!==d)nan++;else{sum+=d;if(d>max)max=d}}}}
console.log(JSON.stringify({kind,units:kind==='raw'?'bytes':'f32',n,identicalPct:100*same/n,differing:n-same,max,mean:sum/n,nan}));