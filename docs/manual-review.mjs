import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/manual-study")+"/";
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
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"manual-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const list=(await request("tools/list",{})).tools;
assert.equal(list.length,27);
assert(list.find(t=>t.name==="inspect").inputSchema.properties.action.enum.includes("manual"));
const search=(query,extra={},fail=false)=>call("inspect",{action:"manual",query,extra},fail);
const cases=["cloth self collision","how to bake cloth","UV unwrap","inverse kinematics","color management","render denoising","depth of field","geometry nodes","weight paint","rigid body"];
const results={};
for(const q of cases){
const r=await search(q);
results[q]=r;
console.log("TOP",q, r.matches, r.hits[0]?.path,r.hits[0]?.section);
}
writeFileSync(root+"results.json",JSON.stringify(results,null,2));
for(const q of cases){assert(results[q].hits.length>=1,q);assert(results[q].files>2000);assert(results[q].hits.length<=4)}
const q="color management",first=results[q].hits[0];
assert.equal((await search(q,{limit:1,start:1})).hits[0].index,1);
assert.deepEqual((await search(q,{limit:1})).hits[0],first);
const detail=(await search(q,{index:0})).hit;
assert.equal(detail.path,first.path);
assert.equal(detail.section,first.section);
assert((await search(q,{context:1,limit:1})).hits[0].text.length>=first.text.length);
assert.equal((await search("zzyyunfindable")).matches,0);
await search("",{},true);
await search(q,{limit:0},true);
await search(q,{index:999999},true);
await search(q,{context:9},true);
for (const [q,path] of [
 ["cloth self collison",/physics\/cloth/],
 ["uv unwap",/uv/],
 ["weight paitning",/weight_paint/],
 ["inverse kinematcis",/kinematics/],
 ["baking cloth",/physics\/cloth/],
 ["how to fix stretched UVs",/uv/]
]){
 const r=await search(q);
 assert(r.hits.some(h=>path.test(h.path)),q);
 if(q!=="baking cloth")assert(r.corrections?.length,q);
}
console.log("MANUAL TESTS PASSED");
}finally{child.stdin.end()}
