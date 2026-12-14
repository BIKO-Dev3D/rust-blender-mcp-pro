import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {mkdirSync,writeFileSync,readFileSync} from "node:fs";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const root=resolve("target/sim-study")+"/";
mkdirSync(root,{recursive:true});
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
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"sim-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const mode=process.argv[2]||"test",file=root+"Simulation-Review.blend";
const list=(await request("tools/list",{})).tools;
assert.equal(list.length,31);assert(list.some(t=>t.name==="simulation"));
const live=mode==="live",review=mode==="view";
const s=await call("session",review?{action:"use",pid:Number(readFileSync(root+"live.pid","utf8"))}:{action:"launch",headless:!live,...live?{file}:{}});
assert(s.capabilities.includes("simulation"));
const frame=frame=>call("animate",{action:"range",extra:{frame}});
const test=(action,objects,extra={},fail=false)=>call("simulation",{action,objects,extra},fail);
const balls=["Amber","Jade","Azure"],fabric=["Saffron"];
const results={};
try{
if(!live&&!review){
assert(s.headless);
await call("object",{action:"delete",objects:["Cube","Camera","Light"]});
await call("animate",{action:"range",extra:{frame_start:1,frame_end:72,frame:1,fps:30}});
async function add(kind,name,location,options,base_color){
await call("object",{action:"create",kind,name,location,extra:{options}});
await call("material",{action:"set",name:name+" finish",objects:[name],extra:{base_color,roughness:0.36}});
}
await add("plane","Stage",[0,0,0],{size:5},[0.065,0.10,0.17]);
await add("sphere","Amber",[-1.55,0,1.22],{radius:0.22},[1,0.28,0.055]);
await add("sphere","Jade",[-0.94,0,1.88],{radius:0.29},[0.04,0.78,0.55]);
await add("sphere","Azure",[-0.31,0,2.4],{radius:0.25},[0.05,0.33,0.95]);
await add("sphere","Form",[1.08,0,0.64],{radius:0.61,segments:48,ring_count:24},[0.05,0.55,0.67]);
await add("grid","Saffron",[1.08,0,1.67],{size:1.9,x_subdivisions:24,y_subdivisions:24},[1,0.48,0.045]);
await call("mesh_edit",{objects:[...balls,"Form","Saffron"],op:"shade_smooth"});
await test("rigid",balls,{colliders:["Amber"]},true);
await test("rigid",["Stage"],{},true);
await test("cloth",fabric,{pin:"Absent"},true);
results.setup=await test("rigid",balls,{colliders:["Stage"],shape:"sphere",density:120,bounce:0.65,frames:[1,72]});
results.fabric=await test("cloth",fabric,{colliders:["Form","Stage"],preset:"silk",frames:[1,72]});
await test("rigid",balls,{},true);
await call("modifier",{action:"add",objects:fabric,type:"SUBSURF",extra:{name:"Finish",props:{levels:1,render_levels:1}}});
results.preview=await test("preview",balls);
results.rigid=await test("bake",balls);
results.cloth=await test("bake",fabric);
assert(results.rigid.baked&&results.cloth.baked);
await frame(15);
await call("file",{action:"save_as",path:file});
await call("file",{action:"open",path:file,extra:{discard_changes:true}});
}
if(live)writeFileSync(root+"live.pid",String(s.pid));
if(!review){
results.reopened=await test("preview",balls);
results.drape=await test("preview",fabric);
writeFileSync(root+mode+".json",JSON.stringify(results,null,2));
assert(results.reopened.baked&&results.drape.baked);
if(s.headless){assert.deepEqual(results.reopened.motion,results.rigid.motion);assert.deepEqual(results.drape.motion,results.cloth.motion);}
assert(results.drape.motion[0].end[2]<1.35);
for(const [i,o] of results.reopened.motion.entries())assert(Math.abs(o.end[2]-[0.22,0.29,0.25][i])<0.005);
await frame(20);
await call("look",{view:"angles",angles:["front","iso"],targets:[...balls,"Form","Saffron","Stage"],isolate:true,size:520});
}
if(live||review)await call("look",{view:"viewport"});
}finally{if(s.headless)await call("session",{action:"close",pid:s.pid})}
}finally{child.stdin.end()}
