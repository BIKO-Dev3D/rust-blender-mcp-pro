import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/render-study")+"/";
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
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"render-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const list=(await request("tools/list",{})).tools;
assert.equal(list.length,28);
assert(list.find(t=>t.name==="inspect").inputSchema.properties.action.enum.includes("api"));
const search=(query,extra={},fail=false)=>call("inspect",{action:"api",query,extra},fail);
const pid=Number(process.argv[2]);assert(Number.isInteger(pid)&&pid>0);
await call("session",{action:"use",pid});

const settings=()=>call("render",{action:"settings",extra:{fields:["engine","resolution","frame","sampling","output"]}});
const before=await settings();
assert(list.find(t=>t.name==="render").inputSchema.properties.action.enum.includes("plan"));
const jobs=await call("render",{action:"status"});
const {existsSync,readdirSync}=await import("node:fs");
const files=()=>readdirSync(root).sort();
const initial=files();
const output=root+"check-"+Date.now()+".png";
for(const a of [{frames:[1,20,0]},{frame:2,frames:[1,5,1]},{resolution:[1,1]},{samples:0},{camera:"__missing_camera_probe__"}]){
 await call("render",{action:"plan",extra:a},true);
}
if(before.settings.engine.camera){
 const still=await call("render",{action:"plan",output,extra:{resolution:[320,180],samples:4}});
 assert.equal(still.total_frame_views,1);assert.equal(still.started,false);
 assert.equal(still.cells[0].camera,before.settings.engine.camera);
 const result=await call("render",{action:"plan",frames:[1,1000,3]});
 assert.equal(result.frames_per_cell,334);assert.equal(result.started,false);
 assert(result.automatic_output);
}else{
 await call("render",{action:"plan"},true);
}
const after=await settings();
assert.deepEqual(after.settings,before.settings);
assert.deepEqual(await call("render",{action:"status"}),jobs);
assert(!existsSync(output));assert.deepEqual(files(),initial);
console.log("PLAN PASS",pid,"revision",before.revision,after.revision);
}finally{child.stdin.end()}
