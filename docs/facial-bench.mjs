// Run from Pro root. Set BASELINE to the extended checkout, OFFICIAL to blender-mcp.exe.
import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {writeFileSync,appendFileSync,readFileSync} from "node:fs";
import {resolve,join} from "node:path";
import {createRequire} from "node:module";
import assert from "node:assert/strict";
const old=resolve(process.env.BASELINE||'../rust-blender-mcp-extended'), assets=join(old,"target");
const enc=createRequire(join(assets,"token-study/package.json"))("js-tiktoken").getEncoding("o200k_base");
const tokens=x=>enc.encode(typeof x==="string"?x:JSON.stringify(x),[],[]).length;
const [side,mode="run",times="10"]=process.argv.slice(2), official=side==="official",pro=side==="pro";
let bg;
const port=String(32000+process.pid%20000);
if(official && mode!=="live"){process.env.BLENDER_MCP_PORT=port;process.env.BLENDER_MCP_HOST="127.0.0.1"}
async function background(path){
 if(bg){bg.kill();await new Promise(r=>bg.once("exit",r))}
 const t=performance.now();
 bg=spawn(process.env.BLENDER_PATH,["--background","--factory-startup","--online-mode","--addons","bl_ext.user_default.mcp","--disable-autoexec",...(path?[path]:[]),"--command","blender_mcp","--host","127.0.0.1","--port",port],{stdio:["ignore","pipe","inherit"],windowsHide:true,env:{...process.env,PYTHONUNBUFFERED:"1"}});
 bg.stdout.on("data",b=>process.stderr.write(b));
 task="ready";rep=0;
 for(let retry=0;;retry++){
 await new Promise(r=>setTimeout(r,retry?600:1800));
 if(bg.exitCode!==null)throw Error("Bridge exited "+bg.exitCode);
 try{const x=await call("get_blendfile_summary_path_info");if(!JSON.stringify(x).includes("is_saved"))throw Error(JSON.stringify(x));break}catch(e){console.error(String(e).slice(0,200));if(retry>=5)throw e}
 }
 meta.blenderPid=bg.pid;rows.push({task:"background",start:Date.now()-(performance.now()-t),ms:performance.now()-t,request:0,response:0,pid:bg.pid});save();
}
const child=spawn(official?process.env.OFFICIAL:resolve(pro?".":old,"target/release/rust-blender-mcp.exe"),official?[]:["--factory-startup","--exec","off",...(pro?["--pro"]:[])],{stdio:["pipe","pipe","inherit"],windowsHide:true});
const it=createInterface({input:child.stdout})[Symbol.asyncIterator]();
const send=m=>child.stdin.write(JSON.stringify({jsonrpc:'2.0',...m})+'\n');
let id=0,pid,task,rep,log=(process.env.FACE_ADAPTIVE?"target/facial-adaptive/":"target/facial-study/")+side+"-"+mode,started=Date.now();
async function request(method,params){
 send({method,params,id:++id});for(;;){const l=await it.next();assert(!l.done,"server closed");const o=JSON.parse(l.value);if(o.id!==id)continue;return o.error?{isError:true,content:[{type:"text",text:JSON.stringify(o.error)}]}:o.result}
}
const data=r=>{const x=r.structuredContent??JSON.parse(r.content[0].text);return official?x.result:x};
writeFileSync(log+".ndjson","");const rows=[];
async function call(name,args={},fail=false){
 const q={name,arguments:args}, start=Date.now(), t=performance.now();
 const r=await request("tools/call",q), ms=performance.now()-t;
 const row={task,rep,start,ms,end:Date.now(),name,error:!!r.isError,request:tokens(q),response:tokens(r),text:tokens(r.content.map(x=>x.text||'').join('\n'))};
 rows.push(row);
 if(!rep||r.isError||task?.startsWith("audit-"))appendFileSync(log+".ndjson",JSON.stringify({row,q,r})+"\n");
 if(official && r.structuredContent?.status==="error")row.error=true; if(r.isError){row.reason=r.content[0].text.slice(0,320);if(!fail) throw Error(row.reason)}
 if(fail)assert(r.isError,"Expected failure");
 return r;
}
const meta={side,started,serverPid:child.pid,rows};
function save(){writeFileSync(log+".json",JSON.stringify(meta,null,2))}
async function open(path){
 if(official)await background(path);else{task="open";rep=0;await call("file",{action:"open",path,discard_changes:true})}
}
try{
 const init=await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"pro-bench",version:"1"}});
 send({method:"notifications/initialized"});
 const list=(await request("tools/list",{})).tools;
 Object.assign(meta,{catalog:tokens(list),instructions:tokens(init.instructions||""),tools:list.length});
 console.log(meta);save();writeFileSync(log+"-tools.json",JSON.stringify(list));
const adaptive=!!process.env.FACE_ADAPTIVE;
const root=(process.env.FACE_ADAPTIVE?"target/facial-adaptive/":"target/facial-study/"), file=k=>resolve(root+k+".blend");
const execute=async code=>((r)=>{if(r.structuredContent.status!=="ok")throw Error(r.structuredContent.message);return data(r)})(await call("execute_blender_code",{code:"import bpy\n"+code}));
const saveFile=k=>execute("bpy.ops.wm.save_as_mainfile(filepath="+JSON.stringify(file(k))+",check_existing=False); result={}");
if(mode==="setup"){
 await background();
 console.log(await execute(`bpy.data.objects.remove(bpy.data.objects["Cube"],do_unlink=True)
bpy.ops.import_scene.gltf(filepath=${JSON.stringify(resolve(root+"face.glb"))})
for o in bpy.context.scene.objects: o.animation_data_clear()
for k in bpy.data.shape_keys: k.animation_data_clear()
bpy.context.view_layer.update()
result={"objects":[(o.name,list(o.dimensions),list(o.matrix_world.translation)) for o in bpy.context.scene.objects],"keys":list(bpy.data.shape_keys.keys())}`));
 await saveFile("base");
}
const expr=["Smile","Blink","Frown"];
const base='o=bpy.data.objects["Mesh_2"]; k=o.data.shape_keys.key_blocks\n';
if(mode==="prepare"){
 await open(file("base"));
 console.log(await execute(base+`for b in list(k)[1:]: b.value=0.0
for name,prefix in [("Smile","mouthSmile"),("Blink","eyeBlink"),("Frown","mouthFrown")]:
 k[prefix+"_L"].value=1.0
 k[prefix+"_R"].value=1.0
 o.shape_key_add(name=name,from_mix=True).value=0.0
 k[prefix+"_L"].value=0.0
 k[prefix+"_R"].value=0.0
result={"n":len(o.data.vertices),"bounds":[list(p) for p in o.bound_box],"matrix":[list(r) for r in o.matrix_world],"keys":list(k.keys())[-4:]}`));
 await saveFile("fixture");
 console.log(await execute(base+`bpy.ops.object.select_all(action="DESELECT")
o.select_set(True)
bpy.context.view_layer.objects.active=o
from mathutils import Matrix\no.data.transform(Matrix.Translation((-5593,0,0)),shape_keys=True)\no.matrix_world=o.matrix_world @ Matrix.Translation((5593,0,0))\no.data.update()
bpy.context.view_layer.update()
result={"bounds":[list(p) for p in o.bound_box]}`));
 await saveFile("centered");
}
const object=mode==="mirror"?"Cube":"Mesh_2";
const launch=async()=>{task="launch";rep=0;pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid;save()};
const runRust=async(action,opts={})=>data(await call('facial',{action,object,...opts}));
const pyRef='import sys; sys.dont_write_bytecode=True; sys.path.insert(0,'+JSON.stringify(join(process.env.USERPROFILE,'.claude','skills','blender-facial-shapekeys','scripts'))+'); import shapekeys; result=shapekeys.run(mesh="Mesh_2",';
if(mode==="bench"||mode==="pilot"){
 meta.outputs={};
 for(const scene of ["centered","fixture"])for(let i=0;i<+times;i++){
 if(pro)await launch();
 await open(file(adaptive?scene+"-blind":scene));writeFileSync(root+side+".pid",String(official?bg.pid:pid));await new Promise(r=>setTimeout(r,450));
 rep=i;
 const run=async(name,fn)=>{task=scene+"-"+name;const result=await fn();assert(result);if(!i)meta.outputs[task]=result;return result};
 const audit=await run("report",()=>official?execute(pyRef+"report=True)"):runRust("report",{extra:{detail:true}}));assert.equal(audit.keys,(adaptive?49:55));assert.equal(Object.keys(audit.max_offset).length+audit.unsculpted.length,(adaptive?49:55));
 for(const source of expr){
 const r=await run(source,()=>official?execute(pyRef+'split="'+source+'",falloff=320)'):runRust("split",adaptive?{source}:{source,extra:{falloff:320}}));
 assert.equal(official?r.split.length:r.created,2);if(pro)assert.equal(r.center,scene==="centered"?0:5593);
 }
 await new Promise(r=>setTimeout(r,80));save();console.log(scene,i,rows.slice(-4).map(r=>[r.ms,r.request+r.response]));
 if(!i){task="save";if(official)await saveFile(side+scene);else await call("file",{action:"save_as",path:file(side+scene)})}
 if(pro){task="close";await call("session",{action:"close",pid});pid=null}
 }
}
if(mode==="verify"){
 for(const name of ["fixture","centered"]){await open(file(name));console.log(name,await execute(base+'result={"points":[list(v.co) for v in k[0].data[:3]],"bounds":[list(p) for p in o.bound_box],"weights":[b.name for b in k if b.value]}'))}
}
if(mode==="geometry"){
 for(const name of ["officialcentered","procentered","officialfixture","profixture"]){
 await open(file(name));
 const geo={};
 for(const key of ["Basis",...expr.flatMap(n=>[n,n+"Left",n+"Right"])]){
 const r=await request("tools/call",{name:"execute_blender_code",arguments:{code:"import bpy\n"+base+'result={"points":[list(v.co) for v in k["'+key+'"].data]}'}});assert.equal(r.structuredContent?.status,"ok",JSON.stringify(r).slice(0,200));
 geo[key]=data(r).points.flat();assert.equal(geo[key].length,8082)}
 writeFileSync(root+name+".json",JSON.stringify(geo));console.log(name,"verified");
 }
}
if(mode==="guards"){
 await launch();await open(file("profixture"));
 for(const opts of [{action:"split",source:"Smile"},{action:"pose",weights:{Smile:0.5,Missing:1}},{action:"mirror",source:"eyeBlink_L"},{action:"pose",weights:{Smile:-1}}])await call("facial",{object,...opts},true);
 console.log(await runRust("pose",{weights:{eyeBlinkLeft:1,SmileRight:0.6}}));
 console.log(await runRust("arkit"),await runRust("visemes"),await runRust("visemes"),await runRust("report"));
}
if(mode==="view"){
 await open(file(adaptive?"officialcentered":"officialfixture"));
 const path=JSON.stringify(file(adaptive?"procentered":"profixture"));
 console.log(await execute(`with bpy.data.libraries.load(${path},link=False) as (src,dst):
 dst.objects=[n for n in src.objects if n not in ["Camera","Light"]]
for ob in dst.objects:
 bpy.context.scene.collection.objects.link(ob)
bpy.context.view_layer.update()
result={"meshes":[(o.name,list(o.dimensions),list(o.matrix_world.translation)) for o in bpy.context.scene.objects if o.type=="MESH"]}`));
 const controls=[["SmileLeft",1],["SmileRight",31],["BlinkLeft",61],["BlinkRight",91],["FrownLeft",121],["FrownRight",151]];
 for(const [suffix,dx,title] of [["",-1.27,"Python"],[".001",1.27,"Rust Pro"]]){
 await execute(base.replace('"Mesh_2"','"Mesh_2'+suffix+'"')+`bpy.data.objects["Empty${suffix}"].location.x += ${dx}
for name,f in ${JSON.stringify(controls)}:
 b=k[name]
 for frame,value in [(f,0.0),(f+7,1.0),(f+22,1.0),(f+29,0.0)]:
  b.value=value
  b.keyframe_insert(data_path="value",frame=frame)
result={}`);
 }
 const label=async(title,x,z,size)=>execute(`d=bpy.data.curves.new("Label","FONT")
d.body=${JSON.stringify(title)}
d.align_x="CENTER"
d.size=${size}
d.extrude=0.005
o=bpy.data.objects.new("Label",d)
bpy.context.scene.collection.objects.link(o)
o.location=(${x},0,${z})
o.rotation_euler=(1.57079633,0,0)
result={}`);
 await label("Official Python",-1.27,-1.35,.17);await label("Rust Pro",1.27,-1.35,.17);
 await label(adaptive?"Centered    /    Smile    /    Blink    /    Frown":"Smile    /    Blink    /    Frown",0,1.42,.155);
 console.log(await execute(`s=bpy.context.scene
s.frame_start=1
s.frame_end=180
s.render.fps=24
for name,f in ${JSON.stringify(controls)}: s.timeline_markers.new(name,frame=f)
s.frame_set(15)
a=next(a for a in bpy.data.screens["Layout"].areas if a.type=="VIEW_3D")
v=a.spaces.active
v.overlay.show_overlays=False
v.region_3d.view_distance=4.6
v.region_3d.view_location=(0,0,0.05)
v.region_3d.view_perspective="ORTHO"
v.region_3d.view_rotation=(0.70710678,0.70710678,0,0)
v.shading.show_cavity=True
v.shading.color_type="MATERIAL"
result={"origins":[list(bpy.data.objects[n].matrix_world.translation) for n in ["Mesh_2","Mesh_2.001"]]}`));
 await saveFile(adaptive?"Facial-Adaptive":"Facial-Review");
}
if(mode==="mirrorFixture"){
 await background();
 console.log(await execute(`o=bpy.data.objects["Cube"]
o.shape_key_add(name="Basis",from_mix=False)
b=o.shape_key_add(name="Brow_L",from_mix=False)
b.data[0].co.z=1.5
result={"source":list(b.data[0].co),"base":list(o.data.vertices[0].co)}`));
 await saveFile("mirror");
}
if(mode==="mirror"){
 await launch();await open(file("mirror"));
 assert.equal((await runRust("mirror",{source:"Brow_L"})).created,1);
 const r=await runRust("report",{extra:{detail:true}});
 assert.equal(r.max_offset.Brow_L,r.max_offset.Brow_R);assert(r.max_offset.Brow_L>0);
 console.log(r.max_offset);
 assert.equal((await runRust("arkit")).created,52);
 assert.equal((await runRust("arkit")).created,0);
 console.log("52 channels created once");
}
if(mode==="snap"){
 await launch();await open(file(adaptive?"Facial-Adaptive":"Facial-Review"));
 const targets=["Mesh_0","Mesh_1","Mesh_2","Mesh_3","Mesh_0.001","Mesh_1.001","Mesh_2.001","Mesh_3.001","Label","Label.001","Label.002"];
 for(const frame of [15,75,165]){
 await call("animate",{action:"range",frame_start:1,frame_end:180,frame});
 const r=await request("tools/call",{name:"look",arguments:{view:"angles",angles:["front"],targets,isolate:true,size:720}});
 const img=r.content.find(c=>c.type==="image");assert(img,r.content[0].text);writeFileSync(root+"frame"+frame+".jpg",Buffer.from(img.data,"base64"));
 }
}
if(mode==="authored"){
 await open(file("fixture"));
 const geo={};
 for(const key of ["mouthSmile_L","mouthSmile_R","eyeBlink_L","eyeBlink_R","mouthFrown_L","mouthFrown_R"]){
 const r=await request("tools/call",{name:"execute_blender_code",arguments:{code:"import bpy\n"+base+'result={"points":[list(v.co) for v in k["'+key+'"].data]}'}});assert.equal(r.structuredContent?.status,"ok");
 geo[key]=data(r).points.flat();assert.equal(geo[key].length,8082)}
 writeFileSync(root+"authored.json",JSON.stringify(geo));
}
if(mode==="blind"){
 for(const name of ["fixture","centered"]){
 await open(file(name));
 const res=await execute(base+`for target in ["mouthSmile_L","mouthSmile_R","mouthFrown_L","mouthFrown_R","eyeBlink_L","eyeBlink_R"]:
 o.shape_key_remove(k[target])
result={"names":list(k.keys())}`);
 assert.equal(res.names.length,50);console.log(name,res.names.slice(-4));
 await saveFile(name+"-blind");
 }
}
} catch(e){meta.failure=String(e);console.error(e);process.exitCode=1}
finally{if(bg)bg.kill();if(pid){task="close";await call("session",{action:"close",pid}).catch(console.error)}child.stdin.end();meta.ended=Date.now();save()}
