import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/api-study")+"/";
(await import("node:fs")).mkdirSync(root,{recursive:true});
for(const pro of [true,false]){
const child=spawn(resolve(process.argv[2]??"target/release/rust-blender-mcp.exe"),[...(pro?["--pro"]:[]),"--factory-startup","--exec","off"],{stdio:["pipe","pipe","inherit"],windowsHide:true});
const it=createInterface({input:child.stdout})[Symbol.asyncIterator]();
let id=0;
async function request(method,params){
child.stdin.write(JSON.stringify({jsonrpc:'2.0',method,params,id:++id})+'\n');
for(;;){const l=await it.next();assert(!l.done,"closed");const o=JSON.parse(l.value);if(o.id!==id)continue;if(o.error)return {isError:true,error:o.error};return o.result}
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

const expected="animate,animation_qa,assets,bake,batch,camera_qa,exec,facial,file,garment,inspect,look,material,measure,mesh_edit,modifier,nodes,pro_info,record_viewport,render,retarget,rig,scene,session,set,stage,undo,uv,validate_scene".split(",").filter(n=>pro?!["modifier","nodes"].includes(n):n!=="pro_info");
assert.deepEqual(list.map(t=>t.name).sort(),expected);
async function rejected(name,args,pattern){
 const reply=await request("tools/call",{name,arguments:args});
 assert(reply.isError,JSON.stringify(reply));
 assert.match(JSON.stringify(reply),pattern);
}
if(pro)for(const op of ["modifier","nodes","object"]){
 await rejected(op,{},/unknown tool|not found|method not found/i);
 await rejected("pro_info",{tool:op},/unknown tool/i);
}
for(const op of ["skin","collision_advanced","simulation","verify_collision"]){
 await rejected(op,{},/unknown tool|not found|method not found/i);
 if(pro)await rejected("pro_info",{tool:op},/unknown tool/i);
 await rejected("batch",{dry_run:true,steps:[{op:"scene",args:{}},{op,args:{}}]},/Unavailable batch operation/);
}
console.log(pro?"Pro":"Standard",list.length,"tools, all removal checks passed");
}finally{child.stdin.end()}
}
