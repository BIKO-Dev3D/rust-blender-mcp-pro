import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import assert from 'node:assert/strict';
const [base,test,frames]=process.argv.slice(2);
const run=promisify(execFile);
const segments=await Promise.all([0,1,2].map(async i=>{
 const args=['-hide_banner','-nostdin'];
 for (const input of [base,test]) args.push('-hwaccel','cuda','-i',input);
 const a=Math.floor(i*frames/3),b=Math.floor((i+1)*frames/3);
 const streams=[0,1].map(j=>'['+j+':v]trim=start_frame='+a+':end_frame='+b+',setpts=PTS-STARTPTS[v'+j+']').join(';');
 const {stderr}=await run('ffmpeg',[...args,'-filter_complex',streams+';[v0][v1]ssim','-an','-f','null','-'],{windowsHide:true});
 const score=stderr.match(/All:([\d.]+)/)?.[1];
 assert(score);return {start:a,end:b-1,SSIM:Number(score)};
}));
console.log(segments);
