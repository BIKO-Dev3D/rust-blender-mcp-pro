import {readFileSync,writeFileSync} from "node:fs";
import assert from "node:assert/strict";
const read=f=>readFileSync("target/skin-study/"+f,"utf8");
const median=v=>{v.sort((a,b)=>a-b);return (v[Math.floor(v.length/2)]+v[Math.ceil(v.length/2)-1])/2};
const result={};
for(const side of ["official","pro"]){
 const key=side+"-bench",meta=JSON.parse(read(key+".json"));
 assert(!meta.failure);
 const mem=read(key+"-memory.csv").trim().split(/\r?\n/).slice(1).map(l=>l.split(",").slice(0,3).map(Number));
 const out=result[side]={catalog:meta.catalog,instructions:meta.instructions,initial:meta.catalog+meta.instructions};
 for(const size of ["adult","mini"]){
 const trials=meta.rows.filter(x=>x.task==="bind-"+size).map(x=>{
 const samples=mem.filter(([t])=>t>=x.start&&t<=x.end+30);
 assert(samples.length>0);
 return {ms:x.ms,error:x.error,request:x.request,response:x.response,tokens:x.request+x.response,samples:samples.length,peakMiB:Math.max(...samples.map(([,b,s])=>(b+s)/1048576)),serverMiB:Math.max(...samples.map(([,b,s])=>s/1048576))};
 });
 assert.equal(trials.length,10);
 const values=k=>trials.map(t=>t[k]);
 const summary={success:trials.filter(t=>!t.error).length,medianMs:median(values("ms")),maxMs:Math.max(...values("ms")),minMs:Math.min(...values("ms")),medianPeakMiB:median(values("peakMiB")),medianServerMiB:median(values("serverMiB")),medianTokens:median(values("tokens")),totalTokens:values("tokens").reduce((a,b)=>a+b)};
 console.log(side,size,summary);out[size]={summary,trials};
 }
}
result.quality=JSON.parse(read("pro-qa.json")).qa;
assert.equal(Object.keys(result.quality).length,18);
result.baseline={};
for(const size of ["adult","mini"]){
 const old=JSON.parse(read("baseline-v1/pro-bench.json")).rows.filter(x=>x.task==="bind-"+size);
 result.baseline[size]={medianMs:median(old.map(x=>x.ms)),n:old.length};
}
result.safety=JSON.parse(read("pro-bench.json")).rows.filter(x=>x.task==="prevent-rebind");
assert(result.safety.length===2 && result.safety.every(x=>x.error&&x.reason.includes("already has")));
for(const [k,v] of Object.entries(result.quality)){
 const m=v.meshes.Cube;
 console.log(k,v.weights_ok,m.extreme,m.mean_abs_strain.toFixed(5),m.max_ratio.toFixed(3),m.signed_volume_ratio_abs.toFixed(5));
}
writeFileSync("docs/skin-results.json",JSON.stringify(result,null,2)+"\n");
