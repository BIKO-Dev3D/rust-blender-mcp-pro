import {readFileSync,writeFileSync,readdirSync} from "node:fs";
import assert from "node:assert/strict";
const root="results/upstream65-"+process.argv[2]+"/";
const files=readdirSync(root).filter(x=>/^\d+-(up|old|pro)\.json$/.test(x)).map(f=>JSON.parse(readFileSync(root+f)));
const median=a=>a.sort((x,y)=>x-y)[Math.floor(a.length/2)];
const sides=["up","old","pro"];
const keys=[...new Set(files[0].rows.map(x=>x.key))];
const sum=a=>a.reduce((x,y)=>x+y,0);
const all=sides.map(s=>files.filter(f=>f.side===s));
assert.equal(files.length,9);
for(const runs of all){
 assert.equal(runs.length,3);
 for(const f of runs){
 assert(!f.failure);assert.equal(f.edge.length,3);
 assert.deepEqual(f.edge,files[0].edge);
 assert(f.rows.every(x=>x.match));
 assert.deepEqual(f.rows.map(x=>[x.key,x.i]),files[0].rows.map(x=>[x.key,x.i]));
 }
}
const result={};
for(const key of [...keys,"all","nearest","bounds"]){
 const data=all.map(runs=>runs.map(f=>f.rows.filter(r=>r.i>=0&&(key==="all"||key==="nearest"&&/nearest|range/.test(r.key)||key==="bounds"&&r.key.endsWith("-bounds")||key===r.key))));
 const agg=data.map((runs,i)=>{
 const rows=runs.flat(),times=runs.map(run=>sum(run.map(r=>r.ms)));
 return {side:sides[i],calls:rows.length,ms:sum(times),median:median(rows.map(r=>r.ms)),times,tokens:sum(rows.map(r=>r.tokens)),initial:all[i][0].initial}
 });
 result[key]=agg;
 console.log(key,agg.map(x=>(["all","nearest","bounds"].includes(key)?x.ms:x.median).toFixed(2)).join(" / "), "ratio",(agg[0].ms/agg[2].ms).toFixed(2),agg.map(x=>x.tokens).join("/"));
}
console.log(result.all);
writeFileSync(root+"summary.json",JSON.stringify(result,null,2));
