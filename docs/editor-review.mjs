import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/editor-study")+"/";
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
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"editor-review",version:"1"}});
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
try{await ws({workspace_action:"editor",name:"Outliner"},true)}finally{await call("session",{action:"close",pid:s.pid})}
}else if(!s.capabilities.includes("editors")){
throw Error("Expected workspace support");
}else{
const before=await read();
assert(before.available.includes("Modeling"));
const original=before.active;
assert(original&&before.available.includes(original));
if(isNew)writeFileSync(root+"window.pid",String(s.pid));
try{
const editors=()=>ws({workspace_action:"editors"});
const go=(name,fail=false)=>ws({workspace_action:"editor",name},fail);
const inventory=await editors();
writeFileSync(root+"inventory.json",JSON.stringify(inventory,null,2));
assert(inventory.visible.OUTLINER);
assert(inventory.visible.TIMELINE);
assert(!inventory.visible.DOPESHEET_EDITOR);
assert.equal((await go("Outliner")).changed,false);
await go("NoSuchEditor",true);
await ws({workspace_action:"editor"},true);
await ws({workspace_action:"editor",name:"Text Editor",extra:{window:2000}},true);
assert.equal((await read()).active,original);
const results=[];
for(const [name,id] of [["Dope Sheet","DOPESHEET_EDITOR"],["Timeline","TIMELINE"],["Shader Editor","SHADER_EDITOR"],["Geometry Nodes","GEOMETRY_NODES"],["Compositor","COMPOSITOR"],["UV Editor","UV_EDITOR"],["Image Editor","IMAGE_EDITOR"],["Text Editor","TEXT_EDITOR"],["Python Console","CONSOLE"]]){
 const result=await go(name);
 const after=await editors();
 assert.equal(result.editor,id);
 assert.equal(result.active,after.active);
 assert(after.visible[id]);
 if(id==="DOPESHEET_EDITOR")assert.equal(result.area.ui,"DOPESHEET");
 if(id==="TIMELINE")assert.equal(result.area.ui,"TIMELINE");
 if(id==="IMAGE_EDITOR")assert.notEqual(result.area.ui,"UV");
 if(id==="UV_EDITOR")assert.equal(result.area.ui,"UV");
 assert.equal((await go(name)).changed,false);
 results.push(result);
 writeFileSync(root+"verified.json",JSON.stringify(results,null,2));
 await new Promise(r=>setTimeout(r,350));
}
}finally{
await change(original);
assert.equal((await read()).active,original);
console.log("Restored",original);
}
await call("scene",{});
}
}finally{child.stdin.end()}
