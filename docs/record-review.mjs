import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {existsSync,writeFileSync} from "node:fs";
import {cpus} from "node:os";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const [bin,project,dest,mode="new",start="31",end="120"]=process.argv.slice(2);
const child=spawn(resolve(bin),["--pro","--factory-startup","--exec","off"],{stdio:["pipe","pipe","inherit"],windowsHide:true});
const it=createInterface({input:child.stdout})[Symbol.asyncIterator]();
let id=0;
async function request(method,params){
 child.stdin.write(JSON.stringify({jsonrpc:'2.0',method,params,id:++id})+'\n');
 for(;;){const l=await it.next();assert(!l.done,"closed");const o=JSON.parse(l.value);if(o.id!==id)continue;return o}
}
let pid;
function monitor(){
 const times=()=>cpus().reduce(([idle,total],core)=>[idle+core.times.idle,total+Object.values(core.times).reduce((a,b)=>a+b,0)],[0,0]);
 let prev=times(),cpu=[],gpu=[],pending="";
 const smi=spawn("nvidia-smi",["--query-gpu=utilization.gpu,utilization.encoder,memory.used","--format=csv,noheader,nounits","--loop-ms=500"],{windowsHide:true});
 smi.on("error",err=>console.warn(err.message));
 smi.stdout.on("data",data=>{const lines=(pending+data).split("\n");pending=lines.pop();
   for(const line of lines){const row=line.trim().split(",").map(Number);if(row.length===3&&row.every(Number.isFinite))gpu.push(row)}
 });
 const interval=setInterval(()=>{const cur=times();if(cur[1]>prev[1])cpu.push(100*(1-(cur[0]-prev[0])/(cur[1]-prev[1])));prev=cur},500);
 return (file,ms)=>{clearInterval(interval);smi.kill();
   const stats=values=>values.length?{samples:values.length,mean:values.reduce((a,b)=>a+b,0)/values.length,peak:Math.max(...values)}:null;
   const summary={ms,hostCPU:stats(cpu),gpu:stats(gpu.map(r=>r[0])),nvenc:stats(gpu.map(r=>r[1])),vramMiB:stats(gpu.map(r=>r[2]))};
   console.log("System samples",summary);
   writeFileSync(file+".metrics.json",JSON.stringify({summary,cpu,gpu},null,2),{flag:"wx"});
 };
}
async function call(name,args,fail=false){
 const r=await request("tools/call",{name,arguments:pid&&name!=="session"?{...args,instance:pid}:args});
 const result=r.result,txt=result?.content?.find(c=>c.type==="text")?.text||r.error?.message||"";
 if(fail){assert(r.error||result?.isError,name+" expected rejection");console.log("rejected",name,txt.slice(0,170));return}
 if(r.error||result?.isError)throw Error(txt);
 const img=result.content.find(c=>c.type=="image");
 if(img){assert.equal(img.mimeType,"image/png");console.log("screenshot bytes",Buffer.from(img.data,'base64').length);return txt}
 if(result.structuredContent)return result.structuredContent;
 try{return JSON.parse(txt)}catch{return txt}
}
try{
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"record-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const list=(await request("tools/list",{})).result.tools;
console.log("tools",list.length,list.find(t=>t.name==="record_viewport"));
assert.equal(list.length,27);
for(const name of ["object","modifier","nodes"]){
 assert(!list.some(t=>t.name===name));
 await call("pro_info",{tool:name},true);
 await call(name,{},true);
}
for(const {name} of list)assert.equal((await call("pro_info",{tool:name})).name,name);
assert(list.find(t=>t.name==="look").inputSchema.properties.view.enum.includes("screenshot"));
if(mode==="catalog")process.exitCode=0;
else {
 const s=await call("session",mode==="new"?{action:"launch",file:resolve(project),headless:false}:{action:"use",pid:Number(mode)});
 console.log("session",s.pid);pid=s.pid;assert(pid&&s.capabilities.includes("record_viewport"));
 const before=await call("scene",{});console.log("before",before.settings);
 assert.equal(typeof before.settings,'string');
 console.log("shot",await call("look",{view:"screenshot"}));
 await call("look",{view:"screenshot",frames:[1]},true);
 await call("record_viewport",{start:11,end:10},true);
 await call("batch",{dry_run:true,steps:[{op:"object",args:{action:"create",name:"CheckOnly",kind:"cube"}}]});
 await call("batch",{dry_run:true,steps:[{op:"object",args:{action:"create",bad_field:1}}]},true);
 await call("record_viewport",{start:1,end:999999},true);
 await call("record_viewport",{start:31,end:60,output:"relative.mp4"},true);
 for(let round=0;round<Number(process.argv[8]||2);round++){
 const args={start:Number(start),end:Number(end),output:round?resolve(dest).replace(/\.mp4$/, "-"+round+".mp4"):resolve(dest)};
 assert(!existsSync(args.output));
 if(process.argv[9]==="live")args.live=true;
 if(process.argv[9]==="preview"){
   args.preview=true;
   assert(s.capabilities.includes("native_preview"));
   await call("record_viewport",{...args,live:true},true);
 }
 if((args.live||args.preview) && process.env.LIVE_COUNTDOWN){
   console.log("Playback countdown",process.env.LIVE_COUNTDOWN,"seconds");
   await new Promise(resolve=>setTimeout(resolve,Number(process.env.LIVE_COUNTDOWN)*1000));
 }
 const stop=args.preview?monitor():()=>{};
 let r,ms;
 const t=performance.now();
 try{r=await call("record_viewport",args)}finally{ms=performance.now()-t;stop(args.output,ms)}
 console.log("capture ms",ms,"recording",r);
 assert.equal(r.path,args.output);assert(Math.abs(r.lufs+14)<=0.5);assert(r.av_delta_ms<=22);assert(existsSync(r.path));
 await call("record_viewport",args,true);
 const after=await call("scene",{});assert.equal(before.settings,after.settings);assert.equal(before.active,after.active);assert.equal(before.file,after.file);console.log("frame, settings and selection restored");
 if(args.live){
   assert.equal(r.unique+r.dropped,r.frames);
   assert.equal(r.frames,args.end-args.start+1);
   assert.equal(r.coverage_ok,r.max_gap_ms<=100 && r.unique*3>=r.frames);
   if(!r.coverage_ok) console.warn("WARNING: Missed 10 fps minimum");
   assert(r.source_px?.every(n=>n>0));
   if(r.frames===900)assert(ms<=40000,"Over 40 seconds");
 }else assert.equal(r.dropped,0);
 if(args.preview){
    assert.deepEqual(r.source_px,[720,1280]);assert.equal(r.sample_fps,10);
    assert.equal(r.frames,args.end-args.start+1);assert.equal(r.samples,Math.ceil(r.frames/3));
    assert.equal(r.hold_frames,r.frames-r.samples);
    if(r.frames===900)assert(ms<=45000,"Over 45 seconds");
 }
}
}
} finally {child.stdin.end();child.stdout.destroy();child.kill()}
