import {readFileSync,writeFileSync} from "node:fs";
import assert from "node:assert/strict";
const read=f=>readFileSync("target/retarget-study/"+f,"utf8");
const out={};const median=v=>v.sort((a,b)=>a-b)[1];
for(const side of ["official","pro"]){
const data=JSON.parse(read(side+"-bench.json"));assert(!data.failure);
const mem=read(side+"-bench-memory.csv").trim().split(/\r?\n/).slice(1).map(l=>l.split(",").slice(0,3).map(Number));
const result=out[side]={initial:data.catalog+data.instructions};
for(const n of [48,100,500,1000]){
 const trials=data.rows.filter(r=>r.task==="bake-"+n).map(r=>{
 assert(!r.error);
 const m=mem.filter(([t])=>t>=r.start&&t<=r.end+30);assert(m.length);
 return {ms:r.ms,request:r.request,response:r.response,tokens:r.request+r.response,MiB:Math.max(...m.map(([,b,s])=>(b+s)/1048576))};
 });
 assert.equal(trials.length,3);
 const summary=Object.fromEntries(["ms","tokens","MiB"].map(k=>[k,median(trials.map(t=>t[k]))]));console.log(side,n,summary);result[n]={summary,trials};
}
let sum=0,max=0,n=0,motion=0;
const verts=(method,f)=>read(method+"-"+f+".txt").trim().split(/\s+/).map(Number);
const start=verts("input",1);
for(let f=1;f<=48;f++){
 const x=verts(side,f),y=verts("input",f);assert(x.length===7014&&y.length===7014);
 for(let i=0;i<x.length;i+=3){
 const d=1000*Math.hypot(x[i]-y[i],x[i+1]-y[i+1],x[i+2]-y[i+2]);
 sum+=d;max=Math.max(max,d);n++;motion=Math.max(motion,Math.abs(y[i]-start[i]));
 }}
assert(motion>0.01);result.qa={n,meanMm:sum/n,maxMm:max,maxSourceXChange:motion};console.log(result.qa)
}
const verify=JSON.parse(read("pro-verify.json")),demo=JSON.parse(read("pro-platform-view.json"));
assert(!verify.failure&&!demo.failure);
out.playback=verify.measured;
out.platform=demo.validation;
out.guards=verify.rows.filter(r=>r.error).map(r=>r.reason);
assert.equal(out.guards.length,3);
assert(Math.abs(out.platform.pro.hip_scale-1.15)<1e-5);
assert(out.platform.pro.hip_error<1e-5);
writeFileSync("docs/retarget-results.json",JSON.stringify(out,null,2)+"\n")
