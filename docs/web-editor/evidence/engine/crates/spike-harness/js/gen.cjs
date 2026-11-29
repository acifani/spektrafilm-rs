const fs=require('fs');
const [out,W,H]=[process.argv[2],+process.argv[3],+process.argv[4]];
const d=new Float32Array(W*H*3);
const hues=[[1,0,0],[0,1,0],[0,0,1],[0,1,1],[1,0,1],[1,1,0],[1,.35,.05],[.1,.4,1]];
for(let y=0;y<H;y++)for(let x=0;x<W;x++){
  const u=x/(W-1),v=y/(H-1),i=(y*W+x)*3; let p;
  if(v<.2){const g=Math.pow(2,-8+11*u);p=[g,g,g];}
  else if(v<.4){const t=(v-.2)/.2;p=[u,t,1-u];}
  else if(v<.7){const c=hues[Math.min(7,Math.floor(u*8))],k=.05+.95*((v-.4)/.3);p=c.map(a=>a*k);}
  else if(v<.85){const c=hues[Math.min(7,Math.floor(u*8))];p=c.map(a=>.18+.12*a);}
  else {const cx=(Math.floor(u*6)+.5)/6,r=Math.hypot((u-cx)*W,(v-.925)*H)/H;p=r<.03?[16,15,13]:r<.034?[2,2,2]:[.02,.02,.025];}
  d[i]=p[0];d[i+1]=p[1];d[i+2]=p[2];
}
fs.writeFileSync(out,Buffer.from(d.buffer));
