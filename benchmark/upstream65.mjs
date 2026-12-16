import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {createHash} from "node:crypto";
import {createRequire} from "node:module";
import {resolve} from "node:path";
import {writeFileSync,mkdirSync,readFileSync} from "node:fs";
import assert from "node:assert/strict";
const root=resolve(process.env.BENCH_ASSETS || "../rust-blender-mcp-extended/target");
const enc=createRequire(root+"/token-study/package.json")("js-tiktoken").getEncoding("o200k_base");
const tokens=v=>enc.encode(typeof v==="string"?v:JSON.stringify(v),[],[]).length;
const hash=x=>createHash("sha256").update(x).digest("hex");
const versions={up:"../upstream-96989a4/target/release",old:"target/liveB/stage64",pro:"target/opt65/release"};
for(const side of Object.keys(versions)) versions[side]=process.env["BENCH_"+side.toUpperCase()]||versions[side];
const folder="results/upstream65-"+process.argv[2];mkdirSync(folder);
const rounds=Number(process.argv[3]||3),n=Number(process.argv[4]||3);
const known=new Map();
async function run(side,round){
 const exe=resolve(versions[side],"rust-blender-mcp.exe");
 const child=spawn(exe,["--factory-startup","--exec","off",...(side==="up"?[]:["--pro"])],{stdio:["pipe","pipe","inherit"],windowsHide:true});
 const it=createInterface({input:child.stdout})[Symbol.asyncIterator]();
 let id=0,pid;
 const send=q=>child.stdin.write(JSON.stringify({jsonrpc:"2.0",...q})+"\n");
 async function req(method,params){
 send({method,params,id:++id}); for(;;){const l=await it.next();assert(!l.done,"server closed");const o=JSON.parse(l.value);if(o.id!==id)continue;if(o.error||o.result.isError)throw Error(JSON.stringify(o).slice(0,400));return o.result}}
 const call=(name,args)=>req("tools/call",{name,arguments:args});
 const rows=[];const meta={side,round,rows,exe:hash(readFileSync(exe)),bridge:hash(readFileSync(resolve(versions[side],"bmcp_bridge.dll")))};
 const save=()=>writeFileSync(folder+"/"+round+"-"+side+".json",JSON.stringify(meta,null,2));
 try{
 const init=await req("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"geometry-study",version:"1"}});
 send({method:"notifications/initialized"});const list=(await req("tools/list",{})).tools;
 meta.initial=tokens(list)+tokens(init.instructions||"");meta.tools=list.length;
 const r=await call("session",{action:"launch",headless:true});pid=(r.structuredContent??JSON.parse(r.content[0].text)).pid;assert(pid);meta.pid=pid;save();
 console.log(round,side,meta.initial,pid);
 const points=Array.from({length:32},(_,i)=>[(i%8-4)*0.43,(Math.floor(i/8)-2)*0.7,1.1+i%3*0.4]);
 for(const [scene,path] of [["factory",null],["bmw","bmw27/bmw27_cpu.blend"],["classroom","classroom/classroom.blend"]]){
 if(path)await call("file",{action:"open",path:resolve(root,"production",path),discard_changes:true});
 const jobs=[["bounds",{action:"bounds"}],["nearest1",{action:"nearest",points:points.slice(0,1)}],["nearest32",{action:"nearest",points}],["range",{action:"nearest",points,max_distance:0.15}]];
 if(!path)jobs.unshift(["scene",{}],["inspect",{target:"object:Cube"}]);
 for(const [label,args] of jobs){
 const name=["scene","inspect"].includes(label)?label:"measure",key=scene+"-"+label;
 for(let i=-1;i<n;i++){
 const start=performance.now(),reply=await call(name,args),ms=performance.now()-start;
 const txt=reply.content.map(c=>c.text).join("\n");assert(txt.length>0);
 const value=name==="measure"?txt:label==="scene"?["Cube","Camera","Light"].map(x=>JSON.stringify(reply).includes(x)):["Cube","mesh"].map(x=>JSON.stringify(reply).toLowerCase().includes(x.toLowerCase()));
 if(Array.isArray(value))assert(value.every(Boolean));
 const digest=hash(JSON.stringify(value));
 if(!known.has(key))known.set(key,digest);
 const match=known.get(key)===digest;
 if(i===-1)writeFileSync(folder+"/"+round+"-"+side+"-"+key+".txt",txt);
 rows.push({key,i,ms,digest,match,tokens:tokens({name,arguments:args})+tokens(reply)});
 save();if(!match)console.log("MISMATCH",key,i);
 }
 }
 console.log(scene,Math.round(rows.filter(x=>x.key.startsWith(scene)&&x.i>=0).reduce((a,b)=>a+b.ms,0)));
 if(!path){
 const steps=Array.from({length:100},(_,i)=>({op:"object",args:{action:"create",kind:"cube",name:"Bench_batch_"+i,location:[(i%10)*4,Math.floor(i/10)*4,5]}}));
 const q={name:"batch",arguments:{steps}},t=performance.now();
 const reply=await req("tools/call",q),ms=performance.now()-t;
 const grid=await call("measure",{action:"bounds",objects:["Bench_batch_*"]});
 const text=grid.content[0].text;
 for(let i=0;i<100;i++)assert(text.includes("Bench_batch_"+i+":"));
 const key="grid100",digest=hash(text);
 if(!known.has(key))known.set(key,digest);
 rows.push({key,i:0,ms,digest,match:known.get(key)===digest,tokens:tokens(q)+tokens(reply)});
 save();
 const checks=[{points:[[2,0,5]],objects:["Bench_batch_1","Bench_batch_0"]},{points:[[2,0,5]],objects:["Bench_batch_0","Bench_batch_1"]},{points:[[0,0,5],[2,0,5],[1,0,5]],objects:["Bench_batch_*"],max_distance:0.01}];
 meta.edge=[];
 for(const [i,args] of checks.entries()){
 const answer=(await call("measure",{action:"nearest",...args})).content[0].text;
 if(!known.has("edge"+i))known.set("edge"+i,answer);
 meta.edge.push(answer);save();assert.equal(answer,known.get("edge"+i));
 }
 }
 }
 }catch(e){meta.failure=String(e);save();throw e}finally{try{if(pid)await call("session",{action:"close",pid})}finally{child.stdin.end()}}
}
for(let j=0;j<rounds;j++)for(const side of [["up","old","pro"],["pro","up","old"],["old","pro","up"]][j%3])await run(side,j);
