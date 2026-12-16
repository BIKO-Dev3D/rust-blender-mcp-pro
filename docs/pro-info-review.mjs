import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/info-study")+"/";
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
const s=r.content[0]?.text; 
try{return JSON.parse(s)}catch{return s}
}
try{
const init=await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"info-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const list=(await request("tools/list",{})).tools;
const enc=(await import("node:module")).createRequire(resolve("../rust-blender-mcp-extended/target/token-study/package.json"))("js-tiktoken").getEncoding("o200k_base");
const cost=x=>enc.encode(JSON.stringify(x)).length;
const info=(args,fail=false)=>call("pro_info",args,fail);
const full={};
for(const t of list)full[t.name]=await info({tool:t.name});
const initial=cost(list)+enc.encode(init.instructions).length;
assert.equal(list.length,27);
const self=list.find(t=>t.name==="pro_info");
assert.deepEqual(full.pro_info,self);
assert.equal(Object.keys(full).length,27);
const selected=await info({tool:"pro_info",fields:"tool,fields,search,report,instance"});
assert.deepEqual(selected.fields,self.inputSchema.properties);
const results={initial,definitions:Object.keys(full).length,checks:{},search:{}};
const baseline=root+"before.json";
if((await import("node:fs")).existsSync(baseline)){
 const prev=JSON.parse(readFileSync(baseline));
 assert.deepEqual(full,{...prev.full,pro_info:self});
 console.log("Verified definitions",Object.keys(full).length);
}
for(const [tool,fields] of [["render","action=plan,frames"],["inspect","action=api,query,live"],["scene","workspace_action,name"],["rig","armature,bones"],["record_viewport","start,end"],["batch","steps"]]){
 const r=await info({tool,fields});
 if(tool==="render")assert(r.fields.action.help.includes("checkpoint"));
 if(tool==="batch")assert(r.$defs.BatchStep);
 assert.deepEqual(r.required,full[tool].inputSchema.required);
 results.checks[tool]=[cost(full[tool]),cost(r)];
}
for(const tool of Object.keys(full)){
 const r=await info({tool,fields:"*"});
 assert.deepEqual(r.fields,Object.keys(full[tool].inputSchema.properties));
}
for(const q of ["render plan","camera framing","workspace","editor","mesh bevel","animation","rig","skin","simulation","collision_advanced","manual","vertex groups"]){
 const r=await info({search:q});
 results.search[q]=r.hits.map(h=>h.tool);
 assert(r.hits.every(h=>full[h.tool]));
}
console.log(results);
assert.equal(results.search["render plan"][0],"render");
assert.equal(results.search.workspace[0],"scene");
assert.equal(results.search["camera framing"][0],"camera_qa");
assert.equal(results.search["mesh bevel"][0],"mesh_edit");
assert.equal(results.search["vertex groups"][0],"garment");
for(const removed of ["skin","collision_advanced","simulation"])assert.deepEqual(results.search[removed],[]);
assert.equal(results.search.manual[0],"inspect");
for(const invalid of [{},{report:99999},{tool:"rendre"},{tool:"render",fields:"framse"},{tool:"render",fields:"action=missing"},{tool:"render",report:1},{tool:"render",search:"rig"},{search:""},{fields:"frames"},{tool:"render",field:"frame"}])await info(invalid,true);
writeFileSync(root+"results.json",JSON.stringify(results,null,2));
if(process.argv[2]){
 await call("session",{action:"use",pid:Number(process.argv[2])});
 const scene=await call("scene",{});
 assert(scene.report);
 const report=await info({report:scene.report});
 assert(report.content[0].text.length);
 console.log("REPORT PASS",scene.report);
}
console.log("INFO PASS");
}finally{child.stdin.end()}
