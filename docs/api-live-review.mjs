import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/api-study")+"/";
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
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"api-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const list=(await request("tools/list",{})).tools;
assert.equal(list.length,28);
assert(list.find(t=>t.name==="inspect").inputSchema.properties.action.enum.includes("api"));
const search=(query,extra={},fail=false)=>call("inspect",{action:"api",query,extra},fail);
const pid=Number(process.argv[2]);assert(Number.isInteger(pid)&&pid>0);
await call("session",{action:"use",pid});
const output={};
for(const [query,arg] of [["bpy.ops.mesh.bevel","segments"],["bpy.ops.object.mode_set","mode"],["Object.ray_cast","direction"],["Scene.ray_cast","depsgraph"],["bpy.types.Camera.lens","lens"],["bpy.ops.mesh.primitive_cube_add","size"]]){
 const snap=await search(query,{index:0,live:true});assert(snap.live.resolved,query);
 const live=await call("inspect",{action:"docs",query,response:"full"});
 const text=typeof live==="string"?live:JSON.stringify(live);
 output[query]={check:snap.live,snapshot:snap.hit.text.split("\n")[0],live:text.split("\n")[0],field:arg,matched:snap.hit.text.includes(arg)&&text.includes(arg)};
}
writeFileSync(root+"live.json",JSON.stringify(output,null,2));
assert(Object.values(output).every(r=>r.matched));console.log("Live checks",Object.values(output).filter(r=>r.matched).length);
}finally{child.stdin.end()}
