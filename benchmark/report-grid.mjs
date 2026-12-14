import {readFileSync,readdirSync,writeFileSync} from 'node:fs';
import assert from 'node:assert/strict';
const root='results/01-grid100-run01/';
const read=p=>readFileSync(root+p,'utf8').trim();
const rows=p=>read(p).split(/\r?\n/).map(x=>JSON.parse(x));
const usage=rows('usage.jsonl');
assert.equal(usage.map(r=>r.method).join(''),'ABC');
const out=[],data=[];
const fmt=x=>x.toFixed(2);
const median=a=>[...a].sort((a,b)=>a-b)[Math.floor(a.length/2)];
for(const dir of readdirSync(root).filter(d=>/^(A|B|C|replay)-/.test(d))){
 const file=p=>dir+'/'+p;
 const calls=rows(file('calls.jsonl'));
 const memory=read(file('memory.csv')).split(/\r?\n/).slice(1).map(l=>{
   const [utc,ms,role,pid,bytes]=l.split(',');
   return {time:Date.parse(utc),role,bytes:+bytes};
 });
 for(const a of rows(file('attempts.jsonl')).filter(a=>a.event==='end')){
   const work=calls.filter(c=>c.attempt===a.attempt&&/^(Rust batch|Python via)/.test(c.backend));
   assert.equal(work.length,1);
   const c=work[0],start=Date.parse(a.start);
   const mem={};
   for(const role of ['blender','server']){
     const series=memory.filter(x=>x.role===role);
     const baseline=series.filter(x=>x.time<=start).at(-1);
     const samples=series.filter(x=>x.time>=start&&x.time<=start+a.throughCheckMs);
     const peak=baseline&&samples.length?Math.max(baseline.bytes,...samples.map(x=>x.bytes)):null;
     mem[role]={samples:samples.length,baseline:baseline?.bytes??null,peak,delta:peak===null?null:peak-baseline.bytes};
   }
   data.push({dir,attempt:a.attempt,method:a.method,phase:a.phase,success:a.success,reset:a.reset,verified:a.verifiedAt,tool:c.tool,ms:c.ms,throughCheckMs:a.throughCheckMs,requestTokens:c.requestTokens,replyTokens:c.replyTokens,mem});
 }
}
writeFileSync(root+'metrics.json',JSON.stringify(data,null,2)+'\n');
out.push('# Grid 100 observations','', '## Fresh trials','', '|Method|Request to check (s)|Full turn (s)|Input|Cached|Output|Reasoning|Total|MCP ms|Wire request / reply tokens|','|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|');
for(const u of usage){
 const a=data.filter(x=>x.method===u.method&&['fresh','retry'].includes(x.phase));
 const r=a.at(-1), c=u.counts;
 assert(r.success);
 const sum=k=>a.reduce((n,x)=>n+x[k],0);
 out.push('|'+[u.method,fmt((Date.parse(r.verified)-Date.parse(u.start))/1000),fmt(u.durationMs/1000),c.input_tokens,c.cached_input_tokens,c.output_tokens,c.reasoning_output_tokens,c.total_tokens,fmt(sum('ms')),sum('requestTokens')+' / '+sum('replyTokens')].join('|')+'|');
}
out.push('','Request to check uses wall timestamps through the independent geometry check. Reset follows that check. Turn duration includes reset, logging and response. MCP intervals use monotonic clocks. Wire counts are o200k_base estimates for workload envelopes only. Actual usage includes discovery and repeated context. Cached input and reasoning are subsets.','', '## Replays','', '|Method|Warm-up ms|Round 1|Round 2|Round 3|Round 4|Round 5|Median ms|Range ms|Median through check ms|First pass|','|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|');
const series={};
for(const m of 'ABC'){
 const all=data.filter(x=>x.method===m);
 const rounds=all.filter(x=>/^round\d$/.test(x.phase));
 assert.equal(rounds.length,5);
 const ms=series[m]=rounds.map(x=>x.ms);
 out.push('|'+[m,fmt(all.find(x=>x.phase==='warmup').ms),...ms.map(fmt),fmt(median(ms)),fmt(Math.min(...ms))+' to '+fmt(Math.max(...ms)),fmt(median(rounds.map(x=>x.throughCheckMs))),rounds.filter(x=>x.success).length+'/5'].join('|')+'|');
}
out.push('','Paired differences in MCP milliseconds by round','');
for(const [a,b] of ['AB','AC','BC']){
 const d=series[a].map((x,i)=>x-series[b][i]);
 out.push('- '+a+' minus '+b+' was '+d.map(fmt).join(', ')+'. Median '+fmt(median(d))+'.');
}
out.push('','## Sampled working sets','', 'Baseline is the last sample before work. Peak includes baseline and readings through the check. Deltas include verification and can miss short spikes. Sampling requested every 25 ms. Per-attempt bytes and sample counts are in [metrics.json](metrics.json).','', '|Method|Process|Warm rounds sampled|Median baseline MiB|Median peak MiB|Median change MiB|','|---|---|---:|---:|---:|---:|');
for(const m of 'ABC')for(const role of ['blender','server']){
 const s=data.filter(x=>x.method===m&&/^round\d$/.test(x.phase)).map(x=>x.mem[role]).filter(x=>x.peak!==null);
 out.push('|'+[m,role,s.length,...['baseline','peak','delta'].map(k=>s.length?fmt(median(s.map(x=>x[k]))/1048576):'unknown')].join('|')+'|');
}
out.push('',data.filter(x=>x.success).length+' of '+data.length+' submissions passed. '+data.filter(x=>x.reset).length+' resets matched. Raw calls, attempts and memory files are under the directories named in metrics.json. These are pilot observations only.');
writeFileSync(root+'observations.md',out.join('\n')+'\n');
console.log(out.join('\n'));
