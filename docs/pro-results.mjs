import {readFileSync,writeFileSync} from "node:fs";
import assert from "node:assert/strict";
const median=a=>{const s=a.slice().sort((x,y)=>x-y);return (s[Math.floor(s.length/2)]+s[Math.ceil(s.length/2)-1])/2};
const sum=(a,f)=>a.reduce((n,r)=>n+f(r),0), round=x=>Math.round(x*100)/100;
const total=r=>r.request+r.response;
const report={},raw={};
for(const side of ["official","rust","pro"]){
 const path="target/final-"+side+"-run";
 const meta=JSON.parse(readFileSync(path+".json"));
 assert(!meta.failure&&meta.ended);
 const rows=meta.rows;
 const samples=readFileSync(path+"-memory.csv","utf8").trim().split(/\r?\n/).slice(1).map(l=>l.split(",").map((v,i)=>i<3?Number(v):v));
 raw[side]=readFileSync(path+".ndjson","utf8").trim().split("\n").map(l=>JSON.parse(l));
 const tasks={};
 const processCounts=samples.map(s=>s[3]?.trim().split(" ").filter(Boolean).length||0);
 const peakProcesses=Math.max(...processCounts);
 const intervals=samples.slice(1).map((s,i)=>s[0]-samples[i][0]);
 const scored=rows.filter(r=>r.valid!==undefined);
 for(const task of new Set(scored.map(r=>r.task))){
 const calls=scored.filter(r=>r.task===task);
 const groups=[...new Set(calls.map(r=>r.rep))].map(i=>calls.filter(r=>r.rep===i));
 const times=groups.map(g=>sum(g,r=>r.ms)),tokens=groups.map(g=>sum(g,total));
 const failed=groups.map(g=>sum(g,r=>r.failed||0));
 const mem=samples.filter(([t])=>t>=calls[0].start&&t<=calls.at(-1).end);
 tasks[task]={n:groups.length,calls:calls.length,verified:groups.filter(g=>g.every(r=>r.valid)).length,medianMs:round(median(times)),firstMs:round(times[0]),medianTokens:median(tokens),tokens:sum(calls,total),request:sum(calls,r=>r.request),textOnly:sum(calls,r=>r.text),failedFrames:median(failed),peakMiB:mem.length?round(Math.max(...mem.map(([,a,b])=>a+b))/1048576):null};
 assert.equal(groups.length,["missing","recover"].includes(task)?1:10);
 }
 const errorRecovery=rows.filter(r=>["missing","recover"].includes(r.task));
 const first=rows.filter(r=>r.rep===0&&r.valid!==undefined);
 report[side]={medianSampleMs:round(median(intervals)),peakProcesses,firstOfEachTokens:sum(first,total),firstOfEachWithCatalog:sum(first,total)+meta.catalog+meta.instructions,errorRecoveryTokens:sum(errorRecovery,total),allWithCatalog:sum(rows,total)+meta.catalog+meta.instructions,catalog:meta.catalog,instructions:meta.instructions,valid:scored.filter(r=>r.valid).length,calls:scored.length,taskTokens:sum(scored,total),allCallTokens:sum(rows,total),sumTaskMs:round(sum(scored,r=>r.ms)),setupMs:round(sum(rows.filter(r=>r.valid===undefined&&r.task!=="ready"),r=>r.ms)),requestsAndText:sum(scored,r=>r.request+r.text),peakMiB:round(Math.max(...samples.map(([,a,b])=>a+b))/1048576),peakServerMiB:round(Math.max(...samples.map(([,a,b])=>b))/1048576),tasks};
 console.log(side,report[side].taskTokens,report[side].sumTaskMs,report[side].peakMiB,report[side].valid);
}
let checked=0,maxDelta=0;
for(const scene of ["animated","bmw","classroom"]){
 const get=side=>raw[side].filter(x=>x.row.task===scene+"1000");
 for(const [i,x] of get("official").entries()){
 const a=x.r.structuredContent.result,b=get("rust")[i].r.structuredContent,c=JSON.parse(get("pro")[i].r.content[0].text);
 assert.equal(a.failed_count,b.failed_frames.length);assert.equal(c.failed,a.failed_count);
 for(const f of a.failures){
 const o=b.frames.find(y=>y.frame===f.frame).objects[0];
 assert.deepEqual(f.issues,o.issues);
 f.bounds?.forEach((v,j)=>{maxDelta=Math.max(maxDelta,Math.abs(v-o.bounds[j]))});checked++;
 }
 }
}
const floating=side=>raw[side].find(x=>x.row.task==="floating").r.structuredContent;
const names=floating("official").result.floating.map(o=>o.object).sort();
assert.deepEqual(names,floating("rust").objects.filter(o=>o.floating).map(o=>o.name).sort());
for (const scene of ["animated","bmw","classroom"]) {
 const ref=report.official.tasks;
 for(const n of [100,500,1000]){
 const key=scene+n;
 for(const side of ["official","rust","pro"]){
 const t=report[side].tasks[key];assert.equal(t.calls,n/10);assert.equal(t.verified,10);
 }
 }
}
for(const [task,v] of Object.entries(report.official.tasks)){
 const values=Object.values(report).map(x=>x.tasks[task]);
 assert(values.every(x=>x.failedFrames===v.failedFrames));
 console.log(task,...values.map(x=>x.medianTokens+"/"+x.medianMs));
}
const guard=readFileSync("target/final-pro-guard.ndjson","utf8").trim().split("\n").map(x=>JSON.parse(x));
const defs=guard.filter(x=>x.q.arguments.tool);
report.crosscheck={checked,maxDelta,floating:names.length,lookupTokens:Object.fromEntries(defs.map(x=>[x.q.arguments.tool,total(x.row)])),allLookupTokens:sum(defs,x=>total(x.row)),guardFailures:guard.filter(x=>x.row.error).map(x=>({message:x.r.content[0].text.split("\n")[0],tokens:total(x.row)}))};
console.log(checked,maxDelta,names.length);
writeFileSync("docs/pro-results.json",JSON.stringify(report,null,2)+"\n");
