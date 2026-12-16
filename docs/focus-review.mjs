import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/focus-study")+"/";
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
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"focus-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const mode=process.argv[2]||"interactive";
const list=(await request("tools/list",{})).tools;
assert.equal(list.length,27);
assert(list.find(t=>t.name==="scene").inputSchema.properties.workspace_action);
const isNew=["interactive","background"].includes(mode);
if(!isNew)throw Error("Use interactive or background");
const s=await call("session",isNew?{action:"launch",headless:mode==="background"}:{action:"use",pid:Number(mode)});
assert(s.capabilities.includes("focus"));
const focus=(targets=[],fail=false)=>call("look",{view:"focus",targets},fail);
if(s.headless){
try{await focus([],true)}finally{await call("session",{action:"close",pid:s.pid})}
}else{
writeFileSync(root+"window.pid",String(s.pid));
const snap=async label=>{
 await new Promise(r=>setTimeout(r,350));
 await call("look",{view:"viewport",extra:{size:720}});
 writeFileSync(root+label+".jpg",readFileSync(root+"viewport.jpg"));
};
const check=(r,n)=>{
 assert.equal(r.focused,n);
 assert(r.rect[0]>=0.069&&r.rect[1]>=0.069&&r.rect[2]<=0.931&&r.rect[3]<=0.931);
};
const before=await call("scene",{});
const single=await focus();
check(single,1);
assert.deepEqual(single.targets,["Cube"]);
assert.equal((await call("scene",{})).active,before.active);
await call("object",{action:"delete",objects:["Cube","Camera","Light"]});
await focus([],true);
async function create(kind,name,location,options,base_color){
 await call("object",{action:"create",kind,name,location,extra:{options}});
 await call("material",{action:"set",name:name+" finish",objects:[name],extra:{base_color,roughness:0.38}});
}
await create("sphere","Coral",[7,1,1],{radius:0.7},[0.95,0.12,0.04]);
await create("torus","Lagoon",[9,1,1],{major_radius:0.7,minor_radius:0.21},[0.015,0.62,0.52]);
await call("mesh_edit",{objects:["Coral","Lagoon"],op:"shade_smooth"});
await call("object",{action:"select",objects:["Lagoon"]});
const initial=await call("scene",{});
const named=await focus(["Coral"]);
check(named,1);
assert.equal((await call("scene",{})).active,initial.active);
await snap("named");
await focus(["Missing"],true);
await call("object",{action:"visibility",objects:["Coral"],extra:{visible:false}});
await focus(["Coral"],true);
await call("object",{action:"visibility",objects:["Coral"],extra:{visible:true}});
await call("object",{action:"select",objects:["Lagoon","Coral"]});
const sel=await call("scene",{});
const pair=await focus();
check(pair,2);
assert.equal((await call("scene",{})).active,sel.active);
const again=await focus();
assert.deepEqual(pair.rect,again.rect);
await snap("pair");
await call("object",{action:"create",kind:"sphere",name:"Distant",location:[20000,0,0]});
await focus(["Distant","Coral"],true);
await call("object",{action:"delete",objects:["Distant"]});
await call("object",{action:"select",objects:["Lagoon","Coral"]});
await snap("restored");
writeFileSync(root+"results.json",JSON.stringify({single,named,pair,again},null,2));
console.log("Framing checks passed");
}
}finally{child.stdin.end()}
