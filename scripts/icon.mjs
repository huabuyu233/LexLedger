import {deflateSync} from 'node:zlib'
import {writeFileSync,mkdirSync} from 'node:fs'
const int=n=>{const b=Buffer.alloc(4);b.writeUInt32BE(n);return b}
function chunk(name,bytes){
 const body=Buffer.concat([Buffer.from(name),bytes]);let c=-1
 for(let b of body){c^=b;for(let j=0;j<8;j++)c=(c>>>1)^(c&1?0xedb88320:0)}
 return Buffer.concat([int(bytes.length),body,int((~c)>>>0)])
}
const raw=[]
for(let y=0;y<128;y++){
 raw.push(0)
 for(let x=0;x<128;x++){
 const outside=Math.hypot(Math.max(0,Math.abs(x-64)-38),Math.max(0,Math.abs(y-64)-38))>25
 const book=x>26&&x<100&&y>25&&y<104
 const cut=x>36&&x<93&&y>=87&&y<96
 const tab=x>70&&x<87&&y>24&&y<65-Math.abs(x-78)
 const spine=x>35&&x<39&&y>25&&y<80
 raw.push(...(outside?[0,0,0,0]:tab?[255,181,78,255]:book&&!cut&&!spine?[248,251,255,255]:[36,77,163,255]))
 }
}
const png=Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),chunk('IHDR',Buffer.concat([int(128),int(128),Buffer.from([8,6,0,0,0])])),chunk('IDAT',deflateSync(Buffer.from(raw))),chunk('IEND',Buffer.alloc(0))])
const dir='src-tauri/icons/'
mkdirSync(dir,{recursive:true})
writeFileSync(dir+'icon.png',png)
writeFileSync(dir+'icon.ico',Buffer.concat([Buffer.from('0000010001008080000001002000','hex'),int(png.length).reverse(),int(22).reverse(),png]))
