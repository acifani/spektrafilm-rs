const fs=require('fs');const rd=f=>{const b=fs.readFileSync(f);return new Float64Array(b.buffer.slice(b.byteOffset,b.byteOffset+b.length));};
const [inp,A,B]=process.argv.slice(2);const W=768,H=512;const ib=fs.readFileSync(inp),I=new Float32Array(ib.buffer.slice(ib.byteOffset,ib.byteOffset+ib.length)),a=rd(A),b=rd(B);const q=v=>Math.round(Math.min(1,Math.max(0,v))*255);
const edge=new Uint8Array(W*H);const mark=(x,y)=>{for(let j=-4;j<=4;j++)for(let i=-4;i<=4;i++){const X=x+i,Y=y+j;if(X>=0&&Y>=0&&X<W&&Y<H)edge[Y*W+X]=1;}};
for(let y=0;y<H;y++)for(let x=0;x<W;x++){if(x<4||y<4||x>=W-4||y>=H-4)edge[y*W+x]=1;for(const [X,Y] of [[x+1,y],[x,y+1]])if(X<W&&Y<H){let d=0;for(let c=0;c<3;c++)d=Math.max(d,Math.abs(I[(y*W+x)*3+c]-I[(Y*W+X)*3+c]));if(d>.1)mark(x,y);}}
const r={a:A.split('/').pop(),b:B.split('/').pop(),edgeMaskPct:100*edge.reduce((s,v)=>s+v,0)/(W*H)};
for(const t of [1,2,10]){let n=0,e=0;for(let p=0;p<W*H;p++){let m=0;for(let c=0;c<3;c++)m=Math.max(m,Math.abs(q(a[p*3+c])-q(b[p*3+c])));if(m>t){n++;e+=edge[p];}}r['pixelsOver'+t]=n;r['ofWhichEdge'+t]=e;}
console.log(JSON.stringify(r));
