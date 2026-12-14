import {readFileSync,writeFileSync} from "node:fs";
import assert from "node:assert/strict";
const read=f=>readFileSync("target/animation-study/"+f,"utf8");
const out={};const median=v=>v.sort((a,b)=>a-b)[1];
for(const side of ["official","pro"]){
const data=JSON.parse(read(side+"-bench.json"));assert(!data.failure);
const mem=read(side+"-bench-memory.csv").trim().split(/\r?\n/).slice(1).map(l=>l.split(",").slice(0,3).map(Number));
const result=out[side]={initial:data.catalog+data.instructions};
for(const n of [100,500,1000]){
 const trials=data.rows.filter(r=>r.task==="audit-"+n).map(r=>{
 assert(!r.error);
 const m=mem.filter(([t])=>t>=r.start&&t<=r.end+30);assert(m.length && m.some(([,b,s])=>b>0 && s>0));
 return {samples:m.length,ms:r.ms,request:r.request,response:r.response,tokens:r.request+r.response,MiB:Math.max(...m.map(([,b,s])=>(b+s)/1048576))};
 });
 assert.equal(trials.length,3);
 const summary=Object.fromEntries(["ms","tokens","MiB"].map(k=>[k,median(trials.map(t=>t[k]))]));console.log(side,n,summary);result[n]={summary,trials};
}
const cases=JSON.parse(read(side+"-cases.json"));
result.quality=cases.results;
result.catalog=data.catalog;
result.instructions=data.instructions;
result.allCalls=data.rows.map(({task,ms,request,response,error})=>({task,ms,request,response,error}));
}
writeFileSync("docs/animation-results.json",JSON.stringify(out,null,2)+"\n");
