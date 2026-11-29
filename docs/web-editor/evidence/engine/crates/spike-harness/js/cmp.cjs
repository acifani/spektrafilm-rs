const fs=require('fs');
const rd=f=>{const b=fs.readFileSync(f);return new Float64Array(b.buffer.slice(b.byteOffset,b.byteOffset+b.length));};
const [A,B]=process.argv.slice(2,4);const a=rd(A),b=rd(B);
if(a.length!==b.length||!a.length)throw new Error('length '+a.length+' vs '+b.length);
let mx=0,at=-1,s=0,bit=0,same=0,px=0,m8=0,nan=0,off1=0,lo=Infinity,hi=-Infinity;const q=v=>Math.round(Math.min(1,Math.max(0,v))*255);
for(let i=0;i<a.length;i+=3){let ok=true;for(let c=0;c<3;c++){const x=a[i+c],y=b[i+c];if(!Number.isFinite(x)||!Number.isFinite(y)){nan++;ok=false;continue;}
lo=Math.min(lo,x);hi=Math.max(hi,x);const d=Math.abs(x-y);if(d>mx){mx=d;at=i/3;}s+=d;if(Object.is(x,y))bit++;const e=Math.abs(q(x)-q(y));m8=Math.max(m8,e);if(e===0)same++;else ok=false;if(e===1)off1++;}if(ok)px++;}
const n=a.length;console.log(JSON.stringify({a:A.split('/').pop(),b:B.split('/').pop(),values:n,nonfinite:nan,rangeA:[lo,hi],maxDiff:mx,maxAtPixel:at,meanDiff:s/n,pctBitIdentical:100*bit/n,pct8bitValues:100*same/n,pct8bitPixels:300*px/n,max8bitStep:m8,nOffByOne:off1}));
