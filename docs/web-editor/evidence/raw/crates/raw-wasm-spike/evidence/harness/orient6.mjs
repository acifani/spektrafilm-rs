import fs from 'node:fs';
const b=fs.readFileSync(process.argv[2]);const le=b.toString('latin1',0,2)==='II';const u16=o=>le?b.readUInt16LE(o):b.readUInt16BE(o),u32=o=>le?b.readUInt32LE(o):b.readUInt32BE(o);
const ifd=u32(4),n=u16(ifd);let done=0;for(let i=0;i<n;i++){const e=ifd+2+12*i;if(u16(e)===0x112){const was=u16(e+8);le?b.writeUInt16LE(6,e+8):b.writeUInt16BE(6,e+8);console.log('IFD0 orientation',was,'-> 6');done=1}}
if(!done)throw new Error('no tag');fs.writeFileSync(process.argv[3],b);