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
const exact={
 "bpy.ops.mesh.bevel":"bpy.ops.mesh.bevel",
 "mesh.bevel()":"bpy.ops.mesh.bevel",
 "Object.ray_cast":"bpy.types.Object.ray_cast",
 "Scene.ray_cast":"bpy.types.Scene.ray_cast",
 "bpy.types.Object.location":"bpy.types.Object.location",
 "bpy.context.selected_objects":"bpy.types.Context.selected_objects",
 "bpy.data.objects.new":"bpy.types.BlendDataObjects.new",
 "bpy.ops.object.mode_set":"bpy.ops.object.mode_set",
 "mathutils.Vector.normalized":"mathutils.Vector.normalized",
 "bmesh.ops.bevel":"bmesh.ops.bevel",
 "bpy.types.Camera.lens":"bpy.types.Camera.lens",
 "bpy.types.Object":"bpy.types.Object",
 "bpy.context.temp_override":"bpy.types.Context.temp_override"
};
const out={},bad=[];
for(const [q,expected] of Object.entries(exact)){
 const r=await search(q);
 out[q]=r;
 if(r.hits[0]?.symbol!==expected||r.mode!=="symbol")bad.push(q);
}
for(const q of ["ray_cast","bpy.types.Object.ray_cats","bpy.ops.mesh.beveL","bpy.ops.mesh.bevle","bpy.ops.fake.bevel","how to add a cube","mesh bevel segments","set object mode","camera focal length","parent inverse matrix","get selected objects","insert keyframe","apply modifier","select all objects","transform orientation","vertex group weights","bpy.context.active_object","bpy.ops.mesh.primitive_cube_add()","bpy.data.meshes.new","mathutils.Matrix.Translation"]){
 out[q]=await search(q);
}
writeFileSync(root+"results.json",JSON.stringify(out,null,2));
console.log("MISMATCH",bad);
assert.deepEqual(bad,[]);
assert(out.ray_cast.ambiguous);
for(const [q,expected] of Object.entries({
 "camera focal length":"bpy.types.Camera.lens",
 "parent inverse matrix":"bpy.types.Object.matrix_parent_inverse",
 "get selected objects":"bpy.types.Context.selected_objects",
 "vertex group weights":"bpy.types.VertexGroup.weight",
 "select all objects":"bpy.ops.object.select_all",
 "set object mode":"bpy.ops.object.mode_set",
 "how to add a cube":"bpy.ops.mesh.primitive_cube_add",
 "mesh bevel segments":"bpy.ops.mesh.bevel",
 "apply modifier":"bpy.ops.object.modifier_apply"
}))assert.equal(out[q].hits[0].symbol,expected,q);
for(const name of ["Translation","translation"]){
 const sym="mathutils.Matrix."+name;
 assert.equal((await search(sym)).hits[0].symbol,sym);
}
await search("ray_cast",{live:true},true);
await search("mathutils.Vector.normalized",{live:true},true);
for(const q of ["bpy.types.Object.ray_cats","bpy.ops.mesh.bevle"])assert.equal(out[q].mode,"suggestion");
assert.equal(out["bpy.ops.fake.bevel"].matches,0);
const detail=await search("Object.ray_cast",{index:0});
assert(detail.hit.text.includes(":param origin:")&&detail.hit.text.includes(":return:"));
assert(!detail.hit.text.includes(".. method::"));
assert.equal((await search("ray_cast",{start:1,limit:1})).hits[0].index,1);
await search("",{},true);
await search("Object.location",{index:999999},true);
await search("Object.location",{context:4},true);
const long=await search("bpy.ops.export_scene.gltf",{index:0});
assert(long.next_start);assert((await search("bpy.ops.export_scene.gltf",{index:0,start:long.next_start})).hit.text.length);
console.log("API TESTS PASSED");
}finally{child.stdin.end()}
