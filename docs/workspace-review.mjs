import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/workspace-study")+"/";
(await import("node:fs")).mkdirSync(root,{recursive:true});
const child=spawn(resolve("target/release/rust-blender-mcp.exe"),["--pro","--factory-startup","--exec","off"],{stdio:["pipe","pipe","inherit"],windowsHide:true});
const it=createInterface({input:child.stdout})[Symbol.asyncIterator]();
let id=0;
async function request(method,params){
child.stdin.write(JSON.stringify({jsonrpc:'2.0',method,params,id:++id})+'\n');
for(;;){const l=await it.next();assert(!l.done,"closed");const o=JSON.parse(l.value);if(o.id!==id)continue;if(o.error)throw Error(JSON.stringify(o.error));return o.result}
}
async function call(name,args,fail=false){
const r=await request("tools/call",{name,arguments:args});
if(r.isError&&!fail)throw Error(r.content[0].text);
if(fail)assert(r.isError);
const im=r.content.find(v=>v.type=="image");
if(im){writeFileSync(root+args.view+".jpg",Buffer.from(im.data,"base64"));return}
if(r.structuredContent){console.log(name,JSON.stringify(r.structuredContent).slice(0,480));return r.structuredContent;}
const s=r.content[0]?.text; console.log(name,s?.slice(0,480));
try{return JSON.parse(s)}catch{return s}
}
try{
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"workspace-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const mode=process.argv[2]||"interactive";
const list=(await request("tools/list",{})).tools;
assert.equal(list.length,27);
assert(list.find(t=>t.name==="scene").inputSchema.properties.workspace_action);
const isNew=["interactive","background"].includes(mode);
if(!isNew)throw Error("Use interactive or background");
const s=await call("session",isNew?{action:"launch",headless:mode==="background"}:{action:"use",pid:Number(mode)});
const ws=(opts={},fail=false)=>call("scene",opts,fail);
const read=()=>ws({workspace_action:"list"});
const change=(name,fail=false)=>ws({workspace_action:"switch",name},fail);
if(s.headless){
try{await ws({workspace_action:"list"},true)}finally{await call("session",{action:"close",pid:s.pid})}
}else if(!s.capabilities.includes("workspaces")){
throw Error("Expected workspace support");
}else{
const before=await read();
assert(before.available.includes("Modeling"));
const original=before.active;
assert(original&&before.available.includes(original));
if(isNew)writeFileSync(root+"window.pid",String(s.pid));
try{
assert.equal((await change(original)).changed,false);
await change("DoesNotExist-7ac81",true);
await ws({workspace_action:"list",extra:{window:2000}},true);
await ws({workspace_action:"switch",name:"Layout",extra:{view_layer_action:"delete"}},true);
assert.equal((await read()).active,original);
for(const name of ["Modeling","Animation","UV Editing"].filter(n=>n!==original&&before.available.includes(n))){
const switched=await change(name);
assert.equal(switched.active,name);
assert.equal((await read()).active,name);
await new Promise(r=>setTimeout(r,450));
}
}finally{
await change(original);
assert.equal((await read()).active,original);
console.log("Restored",original);
}
await call("scene",{});
}
}finally{child.stdin.end()}
