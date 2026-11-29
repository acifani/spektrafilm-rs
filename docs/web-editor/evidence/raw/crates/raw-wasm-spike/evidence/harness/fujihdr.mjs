import fs from 'node:fs';
for(const p of process.argv.slice(2)){const b=fs.readFileSync(p);const hits=[];
 for(let i=b.indexOf(Buffer.from([0x49,0x53]));i>=0&&hits.length<4;i=b.indexOf(Buffer.from([0x49,0x53]),i+1)){const ver=b[i+2],type=b[i+3],bits=b[i+4],h=b.readUInt16BE(i+5),w=b.readUInt16BE(i+9);if(ver<=1&&(type===0||type===16)&&(bits===12||bits===14||bits===16)&&h>1000&&w>1000)hits.push({off:i,losslessByte:ver,rawType:type,bits,h,roundedOrRawW:w,hex:b.subarray(i,i+16).toString('hex')})}
 console.log(p.split('/').slice(-2).join('/'),JSON.stringify(hits));}