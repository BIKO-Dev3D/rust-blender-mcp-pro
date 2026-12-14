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
let id=0,pid,task,rep,log="target/animation-study/"+side+"-"+mode,started=Date.now();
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
 const fixture=k=>resolve("target/animation-study",k+".blend");
 const context=q=>({...q,code:q.code.replace("; result=", "; import bpy\nwith bpy.context.temp_override(window=bpy.context.window_manager.windows[0]): result=")});
 if(pro&&mode!=="catalog"){task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid;save()}
 const opts={source:"Armature",target:"Receiver",name:"Walk"};
 const write=async k=>{task="save";const path=fixture(k);return official?call("execute_blender_code",{code:"import bpy; bpy.ops.wm.save_as_mainfile(filepath="+JSON.stringify(path)+",check_existing=False); result={}"}):call("file",{action:"save_as",path})};
const root="target/animation-study/";
const feet=["leg_joint_L_5","leg_joint_R_5"],object="Receiver";
const pose=f=>call("animate",{action:"range",frame_start:1,frame_end:48,frame:f});
const qa=async(action,obj=object,extra={})=>{
 const r=official?await call("execute_blender_code",ref("blender-animation",action==="loop"?"loop_check":"audit",action==="loop"?'loop_check.run(object="'+obj+'")':'{}; audit.audit("Receiver",feet=["leg_joint_L_5","leg_joint_R_5"],in_place=True)')):await call("animation_qa",{action,object:obj,...(action==="audit"?{feet,in_place:true}:{}),...extra});
 assert(!rows.at(-1).error);return official&&action==="audit"?r.structuredContent.stdout:data(r)
};
if(mode==="setup"){
 assert(pro);await open(resolve("target/retarget-study/pro.blend"));
 await call("set",{target:'objects["Cesium_Man"].modifiers[0]',values:{object}});
 await pose(7);await write("walk");
 const key=async(target,points)=>call("animate",{action:"key",target:"object:"+target,interpolation:"LINEAR",keys:points.map(([frame,x,z])=>({frame,path:"location",value:[x,0,z]}))});
 await key("Z_UP",[[1,0,0],[18,0,0],[24,0,-.20],[30,0,0],[48,0,0]]);
 await key("Cube",[[1,0,0],[13,1,0],[25,0,0]]);
 await write("defect");
 await key("Cube",[[25,.2,0]]);
 await write("pop");
 await key("Cube",[[1,0,0],[13,0,0],[25,0,0]]);
 await write("still");
}
if(mode==="repeat"){
 assert(official);await open(fixture("walk"));
 const r=await call("execute_blender_code",{code:'import bpy; a=bpy.data.objects["Receiver"].animation_data.action; c=a.layers[0].strips[0].channelbags[0].fcurves; result={"count":len(c)}'});
 const {count}=data(r);assert.equal(count,79);
 await call("execute_blender_code",{code:'import bpy; a=bpy.data.objects["Receiver"].animation_data.action; c=a.layers[0].strips[0].channelbags[0].fcurves; '+Array.from({length:count},(_,i)=>'c['+i+'].modifiers.new("CYCLES")').join('; ')+'; a.use_frame_range=True; a.frame_start=1; result={}'});
 for(const n of [100,500,1000]){
 await call("execute_blender_code",{code:'import bpy; a=bpy.data.objects["Receiver"].animation_data.action; a.frame_end='+n+'; result={}'});
 await write("repeat"+n)
 }
}
if(mode==="cases"){
 meta.results={};
 for(const [k,action,obj] of [["walk","loop",object],["walk","audit",object],["defect","audit",object],["defect","loop","Cube"],["pop","loop","Cube"],["still","loop","Cube"]]){
 await open(fixture(k));task=k+"-"+action;const r=await qa(action,obj);meta.results[task]=r;console.log(task,JSON.stringify(r).slice(0,690));save()
 }
 if(pro){
 await open(fixture("walk"));
 await call("animation_qa",{action:"audit",object,feet:["Missing"]},true);
 await call("animation_qa",{action:"loop",object,frames:[25,1]},true);
 await call("animation_qa",{action:"loop",object,root:"Missing"},true);
 const partial=await qa("loop",object,{frames:[1,3]});assert.equal(partial.speed_checked,false);
 }
}
if(mode==="bench"||mode==="pilot"){
 for(const n of [100,500,1000])for(let i=0;i<+times;i++){
 if(pro&&rows.some(x=>x.task==="open")){task="close";await call("session",{action:"close",pid});pid=null;task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid}
 await open(fixture("repeat"+n));writeFileSync(root+side+".pid",String(official?bg.pid:pid));await new Promise(r=>setTimeout(r,350));
 task="audit-"+n;rep=i;const r=await qa("audit");await new Promise(r=>setTimeout(r,110));
 console.log(task,i,rows.at(-1).ms,JSON.stringify(r).slice(0,520));save();
 if(pro)assert.deepEqual(r.frames,[1,n]);else assert(JSON.stringify(r).includes("frames 1-"+n+" "));
 }}
if(mode==="view"){
 await open(fixture("walk"));
 const targets=[];
 const set=(name,values,suffix="")=>call("set",{target:'objects["'+name+'"]'+suffix,values});
 for(const [i,title] of ["Original walk","Injected dip   /   F24"].entries()){
 const s=i?".001":"",x=i?0:-1.35;
 if(i)console.log((await call("file",{action:"import",path:fixture("defect"),objects:["Armature","Receiver","Z_UP","Cesium_Man"]})).content[0].text.slice(0,400));
 if(!i)await set("Z_UP",{location:[x,0,0]});
 await set("Receiver"+s,{hide_viewport:true});await set("Armature"+s,{hide_viewport:true});
 await call("object",{action:"create",kind:"text",name:title,location:[x,0,-.34],rotation:[90,0,0]});
 await set(title,{body:title,align_x:"CENTER",size:.095,extrude:.002},".data");
 targets.push("Cesium_Man"+s,title);
 }
 await set("Cube",{hide_viewport:true});
 await call("object",{action:"create",kind:"cube",name:"Floor line",location:[-.675,.9,0],scale:[1.32,.004,.006]});targets.push("Floor line");
 await call("set",{target:'screens["Layout"].areas[3].spaces.active',values:{"overlay.show_overlays":false,"region_3d.view_distance":2.95,"region_3d.view_location":[-.675,0,.60],"region_3d.view_perspective":"ORTHO","region_3d.view_rotation":[.70710678,.70710678,0,0],"shading.show_cavity":true}});
 for(const f of [15,32,24]){
 await pose(f);
 const look=await request("tools/call",{name:"look",arguments:{view:"angles",angles:["front"],targets,isolate:true,size:640}});
 const img=look.content.find(c=>c.type==="image");assert(img,look.content[0].text);
 writeFileSync(root+"qa"+f+".jpg",Buffer.from(img.data,"base64"));
 }
 await write("Animation-QA");
}
if(mode==="motion"){
 await open(fixture("repeat1000"));
 const snapshots=[];
 for(const f of [1,2,48,49,500,501,999,1000]){
 await call("animate",{action:"range",frame_start:1,frame_end:1000,frame:f});
 const g=await request("tools/call",{name:"inspect",arguments:{action:"mesh",object:"Cesium_Man",include:["verts"],evaluated:true,world:true,response:"full",count:3000}});
 const verts=JSON.parse(g.content[0].text.split("of 2338: ")[1].split("\n")[0]);assert.equal(verts.length,2338);snapshots.push(verts);
 }
 for(const i of [0,2,4,6])assert.notDeepEqual(snapshots[i],snapshots[i+1]);
 console.log("motion at all four sampled pairs");
}
} catch(e){meta.failure=String(e);console.error(e);process.exitCode=1}
finally{if(bg)bg.kill();if(pid){task="close";await call("session",{action:"close",pid}).catch(console.error)}child.stdin.end();meta.ended=Date.now();save()}
