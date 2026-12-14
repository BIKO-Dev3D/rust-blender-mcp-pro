import {readFileSync,writeFileSync} from "node:fs";
import assert from "node:assert/strict";
const read=path=>readFileSync("target/rig-study/"+path,"utf8");
const load=path=>JSON.parse(read(path+".json"));
const median=a=>{const s=a.slice().sort((x,y)=>x-y);return (s[Math.floor(s.length/2)]+s[Math.ceil(s.length/2)-1])/2};
const sum=(a,f)=>a.reduce((n,r)=>n+f(r),0), round=x=>Math.round(x*100)/100;
const total=r=>r.request+r.response;
const report={};
for(const side of ["official","pro"]){
 const path=side+"-bench",meta=load(path);
 assert(meta.ended&&!meta.failure);
 const rows=meta.rows;
 const samples=read(path+"-memory.csv").trim().split(/\r?\n/).slice(1).map(l=>l.split(",").slice(0,3).map(Number));
 const tasks={};
 const scored=rows.filter(r=>/-(wrong|check|verify|build)$/.test(r.task));
 const cost=a=>({calls:a.length,fullTokens:sum(a,total),requestTokens:sum(a,r=>r.request),textOnlyTokens:sum(a,r=>r.text??0),ms:round(sum(a,r=>r.ms))});
 for(const scene of ["basic_human","human","basic_quadruped"]){
 const sceneRows=scored.filter(r=>r.task.startsWith(scene+"-"));
 const t=tasks[scene]={};
 for(const op of ["wrong","check","build","verify"]){
 const a=sceneRows.filter(r=>r.task===scene+"-"+op);
 assert.equal(a.length,op==="wrong"?1:10);
 assert(a.every(r=>!!r.error===(op==="wrong")));
 if(["check","verify"].includes(op))assert(a.every(r=>r.facts.pass && JSON.stringify(r.facts)===JSON.stringify(a[0].facts)));
 t[op]={...cost(a),medianMs:round(median(a.map(r=>r.ms))),medianTokens:median(a.map(total)),facts:a[0].facts};
 }
 const groups=Array.from({length:10},(_,i)=>sceneRows.filter(r=>r.rep===i && !r.task.endsWith("-wrong")));
 t.workflow={medianMs:round(median(groups.map(a=>sum(a,r=>r.ms)))),medianTokens:median(groups.map(a=>sum(a,total))),firstWithError:cost(sceneRows.filter(r=>r.rep===0))};
 const mem=samples.filter(([x])=>x>=sceneRows[0].start&&x<=sceneRows.at(-1).end);
 t.observedMiB=round(Math.max(...mem.map(([,a,b])=>a+b))/1048576);
 }
 report[side]={catalog:meta.catalog,instructions:meta.instructions,initial:meta.catalog+meta.instructions,scored:cost(scored),allCalls:cost(rows.filter(r=>r.task!=='background')),peakMiB:round(Math.max(...samples.map(([,a,b])=>a+b))/1048576),peakServerMiB:round(Math.max(...samples.map(([,a,b])=>b))/1048576),medianSampleMs:round(median(samples.slice(1).map((s,i)=>s[0]-samples[i][0]))),tasks};
 console.log(side,report[side].initial,report[side].scored,report[side].allCalls,report[side].peakMiB,report[side].peakServerMiB);
}
for(const [k,v] of Object.entries(report.official.tasks)){
 const w=report.pro.tasks[k];
 for(const op of ["check","verify"])for(const f of ["bones","deform","pass"])assert.equal(v[op].facts[f],w[op].facts[f]);
 console.log(k,v.workflow,w.workflow);
}
report.quality=load("quality");
writeFileSync("docs/rig-results.json",JSON.stringify(report,null,2)+"\n");
