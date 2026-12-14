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
let id=0,pid,task,rep,log="target/retarget-study/"+side+"-"+mode,started=Date.now();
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
 if(!rep||r.isError||task?.startsWith("bake-"))appendFileSync(log+".ndjson",JSON.stringify({row,q,r})+"\n");
 if(official && r.structuredContent?.status==="error")row.error=true; if(r.isError){row.reason=r.content[0].text.slice(0,320);if(!fail) throw Error(row.reason)}
 if(fail)assert(r.isError,"Expected failure");
 return r;
}
const file=join(assets,"camera-qa-Oc4ofu/framing.blend"),col=join(assets,"collision-Yc8y49/contact.blend");
const ref=(pkg,mod,expr,blend_file)=>({code:'import sys; sys.dont_write_bytecode=True; sys.path.insert(0,'+JSON.stringify(join(process.env.USERPROFILE,'.claude','skills',pkg,'scripts'))+'); import '+mod+'; result='+expr});
const meta={side,started,serverPid:child.pid,rows};
async function run(label,fn,check,n=+times){
 task=label;for(rep=0;rep<n;rep++){
 const r=await fn();const row=rows.at(-1);
 row.valid=check(r);
 if(!row.valid)console.log("MISMATCH",label,JSON.stringify(r).slice(0,170));
 }
 console.log(label,rows.at(-1));save();
}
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
 const fixture=k=>resolve("target/retarget-study",k+".blend");
 const context=q=>({...q,code:q.code.replace("; result=", "; import bpy\nwith bpy.context.temp_override(window=bpy.context.window_manager.windows[0]): result=")});
 if(pro&&mode!=="catalog"){task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid;save()}
 const opts={source:"Armature",target:"Receiver",name:"Walk"};
 const write=async k=>{task="save";const path=fixture(k);return official?call("execute_blender_code",{code:"import bpy; bpy.ops.wm.save_as_mainfile(filepath="+JSON.stringify(path)+",check_existing=False); result={}"}):call("file",{action:"save_as",path})};
const root="target/retarget-study/";
if(mode==="reset"){
 await open(fixture("input"));
 const rest=data(await call("rig",{armature:"Receiver",action:"check",full:true})).details.rest;
 for(const {name} of rest)await call("set",{target:'objects["Receiver"].pose.bones["'+name+'"]',values:{location:[0,0,0],rotation_quaternion:[1,0,0,0],scale:[1,1,1]}});
 await write("neutral");
}
if(mode==="setup"){
 assert(official);await open(resolve("target/human-study/authored.blend"));
 const result=await call("execute_blender_code",{code:'import bpy; s=bpy.data.objects["Armature"]; b=bpy.data.objects["Cesium_Man"]; s.data.bones["Skeleton_torso_joint_1"].name="Hips"; t=s.copy(); t.data=s.data.copy(); t.name="Receiver"; t.animation_data_clear(); bpy.context.scene.collection.objects.link(t); bpy.context.view_layer.update(); result={"root":s.data.bones[0].name,"parent":b.parent.name,"modifier":b.modifiers[0].name,"source":s.animation_data.action.name}'});
 console.log(data(result));await write("input");
}
if(mode==="pilot"||mode==="bench"){
 for(const n of [48,100,500,1000])for(let i=0;i<+times;i++){
 if(pro&&rows.some(x=>x.task==="open")){task="close";await call("session",{action:"close",pid});pid=null;task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid}
 await open(fixture("neutral"));writeFileSync(root+side+".pid",String(official?bg.pid:pid));await new Promise(r=>setTimeout(r,350));
 if(mode==="pilot"&&pro&&!i&&n===48){task="preview";console.log(data(await call("retarget",{...opts,action:"preview"})))}
 task="bake-"+n;rep=i;
 const r=official?await call("execute_blender_code",context(ref("blender-animation","retarget",'retarget.run(source="Armature",target="Receiver",name="Walk",frames=[1,'+n+'])'))):await call("retarget",{action:"bake",...opts,frames:[1,n]});
 const result=data(r);console.log(task,rows.at(-1).ms,result);save();assert.equal(result.mapped,19);await new Promise(r=>setTimeout(r,100));
 if(!i&&n===48){await write(side);if(pro){task="prevent-overwrite";await call("retarget",{...opts,action:"bake"},true)}}
 }}
if(mode==="qa"){
 for(const m of ["input","official","pro"]){
 await open(fixture(m));
 if(m!=="input"){
 const setup=await call("set",{target:'objects["Cesium_Man"].modifiers[0]',values:{object:"Receiver"}});console.log(setup.content[0].text);
 }
 for(let f=1;f<=48;f++){
 await call("animate",{action:"range",frame_start:1,frame_end:48,frame:f});
 const g=await request("tools/call",{name:"inspect",arguments:{action:"mesh",object:"Cesium_Man",include:["verts"],evaluated:true,world:true,response:"full",count:3000}});
 const verts=JSON.parse(g.content[0].text.split("of 2338: ")[1].split("\n")[0]);assert.equal(verts.length,2338);writeFileSync(root+m+"-"+f+".txt",verts.map(v=>v.join(" ")).join("\n"));
 }
 }}

if(mode==="scaled"){
 await open(fixture("input"));
 const source=data(await call("rig",{armature:"Armature",action:"check",full:true})).details.rest;
 const xyz=([x,y,z])=>[x*1.15,z*1.15,-y*1.15];
 const bones=source.map(b=>({name:"DEF-"+b.name,head:xyz(b.head),tail:xyz(b.tail),parent:b.parent?"DEF-"+b.parent:null}));
 await call("rig",{armature:"Tall",action:"create",bones});
 const a={...opts,target:"Tall"};
 const pre=data(await call("retarget",{...a,action:"preview"}));assert.equal(Object.keys(pre.map).length,19);
 await call("retarget",{...a,action:"bake",map:{Unknown:"Hips"}},true);
 const baked=data(await call("retarget",{...a,action:"bake",frames:[1,48]}));console.log(baked);
 assert.equal(baked.mapped,19);assert(baked.translation);await write("scaled");
}
if(mode==="raised"){
 const spec={...opts,target:"Tall",frames:[1,48]};
 if(pro){
 await open(fixture("input"));
 const source=data(await call("rig",{armature:"Armature",action:"check",full:true})).details.rest;
 const xyz=([x,y,z])=>[x*1.15,z*1.15,-y*1.15];
 const bones=source.map(b=>({name:"DEF-"+b.name,head:xyz(b.head),tail:xyz(b.tail),parent:b.parent?"DEF-"+b.parent:null}));
 await call("rig",{armature:"Tall",action:"create",bones});
 await call("set",{target:"object:Tall",values:{location:[1.5,0,2]}});
 await call("animate",{action:"range",frame_start:1,frame_end:48,frame:17});
 await write("raised");
 }else await open(fixture("raised"));
 task="raised-bake";
 const r=official?await call("execute_blender_code",context(ref("blender-animation","retarget",'retarget.run(source="Armature",target="Tall",name="Walk",frames=[1,48])'))):await call("retarget",{...spec,action:"bake"});
 console.log(data(r));assert.equal(data(r).mapped,19);
 await write("raised-"+side);
}
if(mode==="verify"){
 meta.measured={};
 for(const k of ["raised-official","raised-pro","official","pro","scaled"]){
 await open(fixture(k));
 const a={action:"check",source:"Armature",target:k.startsWith("raised")||k==="scaled"?"Tall":"Receiver",frames:[1,48]};
 task="verify-"+k;
 const got=data(await call("retarget",a));meta.measured[k]=got;console.log(k,got);save();
 assert.equal(got.samples,912);if(k!=="raised-official"){assert(got.max_degrees<.01);assert(got.hip_error<.0001)}
 }
 await open(fixture("raised"));
 const a={source:"Armature",target:"Tall",frames:[1,48],in_place:true};
 await call("retarget",{...a,action:"bake"});
 const check=data(await call("retarget",{...a,action:"check"}));meta.measured.inPlace=check;console.log(check);save();assert(check.hip_error<.0001);
 await open(fixture("raised"));
 await call("retarget",{...a,action:"bake",frames:[4,1]},true);
 await call("retarget",{...a,action:"bake",map:{Invalid:"Hips"}},true);
 await call("retarget",{...a,action:"bake",frames:[1,1]});
 await call("retarget",{...a,action:"bake"},true);
}
if(mode==="demo"){
 if(pro){
 await open(fixture("neutral"));
 await call("set",{target:"object:Receiver",values:{location:[0,-2,0],scale:[1.15,1.15,1.15]}});
 await call("set",{target:"object:Cesium_Man",values:{parent:"Receiver"}});
 await call("set",{target:'objects["Cesium_Man"].modifiers[0]',values:{object:"Receiver"}});
 await write("platform");
 }else await open(fixture("platform"));
 const r=official?await call("execute_blender_code",context(ref("blender-animation","retarget",'retarget.run(source="Armature",target="Receiver",name="Walk",frames=[1,48])'))):await call("retarget",{...opts,action:"bake",frames:[1,48]});
 console.log(data(r));await write("platform-"+side);
}
if(mode==="platform-view"){
 for(const m of ["official","pro"]){
 await open(fixture("platform-"+m));
 const v=data(await call("retarget",{source:"Armature",target:"Receiver",frames:[1,48],action:"check"}));
 console.log(m,v);(meta.validation??={})[m]=v;save()
 }
}
if(mode==="view"||mode==="platform-view"){
 const raised=mode==="platform-view",prefix=raised?"platform-":"";
 await open(fixture(prefix+"official"));
 const targets=[];
 const set=(name,values,suffix="")=>call("set",{target:'objects["'+name+'"]'+suffix,values});
 for(const [i,title] of ["Python","Rust Pro"].entries()){
 const s=i?".001":"",x=i?.65:-.65;
 if(i)console.log((await call("file",{action:"import",path:fixture(prefix+"pro"),objects:["Armature","Receiver","Z_UP","Cesium_Man"]})).content[0].text.slice(0,400));
 await set("Cesium_Man"+s,{object:"Receiver"+s},".modifiers[0]");
 await set("Z_UP"+s,{location:[x,0,raised?-2:0]});
 await set("Receiver"+s,{hide_viewport:true});await set("Armature"+s,{hide_viewport:true});
 await call("object",{action:"create",kind:"text",name:title,location:[x,0,-.27],rotation:[90,0,0]});
 await set(title,{body:title,align_x:"CENTER",size:.115,extrude:.002},".data");
 targets.push("Cesium_Man"+s,title);
 }
 await set("Cube",{hide_viewport:true});
 await call("object",{action:"create",kind:"cube",name:"Reference",location:[0,.9,0],scale:[1.25,.004,.004]});
 targets.push("Reference");
 await call("set",{target:'screens["Layout"].areas[3].spaces.active',values:{"overlay.show_overlays":false,"region_3d.view_distance":3.24,"region_3d.view_location":[0,0,.78],"region_3d.view_perspective":"ORTHO","region_3d.view_rotation":[.70710678,.70710678,0,0],"shading.show_cavity":true}});
 for(const f of [7,19,31]){
 await call("animate",{action:"range",frame_start:1,frame_end:48,frame:f});
 const look=await request("tools/call",{name:"look",arguments:{view:"angles",angles:["front"],targets,isolate:true,size:640}});
 const img=look.content.find(c=>c.type==="image");assert(img,look.content[0].text);
 writeFileSync(root+prefix+"pair"+f+".jpg",Buffer.from(img.data,"base64"));
 }
 await write(raised?"Retarget-platform":"Walk-review");
}
} catch(e){meta.failure=String(e);console.error(e);process.exitCode=1}
finally{if(bg)bg.kill();if(pid){task="close";await call("session",{action:"close",pid}).catch(console.error)}child.stdin.end();meta.ended=Date.now();save()}
