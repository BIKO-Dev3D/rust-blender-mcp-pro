import {execFileSync} from "node:child_process";
import assert from "node:assert/strict";
const [src,dest,start,frames]=process.argv.slice(2);
const rate=8000;
function pcm(path){const b=execFileSync("ffmpeg",["-v","error","-i",path,"-vn","-ac","1","-ar",String(rate),"-f","f32le","pipe:1"],{maxBuffer:64000000});return new Float32Array(b.buffer,b.byteOffset,b.length/4)}
const master=pcm(src),clip=pcm(dest),offset=Math.round((Number(start)-1)*rate/30);
for(const part of [0,1,2]){
 let best=-1,lag;
 const n=Math.floor(Number(frames)*rate/90);
 for(let k=-1200;k<=1200;k++){
 let xy=0,xx=0,yy=0;
 for(let i=part*n;i<(part+1)*n;i++){const x=master[offset+i+k]??0,y=clip[i];xy+=x*y;xx+=x*x;yy+=y*y}
 const c=xy/Math.sqrt(xx*yy);if(c>best){best=c;lag=k}
 }
 console.log({part,correlation:best,offset_ms:lag/8});
 assert(best>.95 && Math.abs(lag)<=40);
}
