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
let id=0,pid,task,rep,log="target/skin-study/"+side+"-"+mode,started=Date.now();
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
 if(!rep||r.isError||task?.startsWith("bind-"))appendFileSync(log+".ndjson",JSON.stringify({row,q,r})+"\n");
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
 const fixture=k=>resolve("target/skin-study",k+".blend");
 const context=q=>({...q,code:q.code.replace("; result=", "; import bpy\nwith bpy.context.temp_override(window=bpy.context.window_manager.windows[0]): result=")});
 if(pro&&mode!=="catalog"){task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid;save()}
 const opts={armature:"Rig",meshes:["Cube"]};
 const write=async k=>{task="save";const path=fixture(k);return official?call("execute_blender_code",{code:"import bpy; bpy.ops.wm.save_as_mainfile(filepath="+JSON.stringify(path)+",check_existing=False); result={}"}):call("file",{action:"save_as",path})};
 const sizes=["adult","mini"];
 if(mode==="fixtures"){
 const geom=JSON.parse(readFileSync("target/skin-study/geometry.json"));
 const bones=[];
 function bone(name,head,tail,parent){bones.push({name,head,tail,parent,up:[0,1,0]})}
 bone("Spine",[0,0,.84],[0,0,1.27]);
 bone("Chest",[0,0,1.27],[0,0,1.54],"Spine");
 bone("Head",[0,0,1.54],[0,0,1.87],"Chest");
 for(const [s,t] of [[1,".L"],[-1,".R"]]){
 const arm=x=>[s*x,0,1.43],leg=z=>[s*.11,0,z];
 bone("Upper"+t,arm(.19),arm(.52),"Chest");bone("Elbow"+t,arm(.52),arm(.80),"Upper"+t);bone("Hand"+t,arm(.80),arm(.95),"Elbow"+t);
 bone("Thigh"+t,leg(.9),leg(.465),"Spine");bone("Knee"+t,leg(.465),leg(.11),"Thigh"+t);bone("Foot"+t,leg(.11),[s*.11,-.165,.049],"Knee"+t);
 }
 task="fixture";
 await call("mesh_edit",{op:"set_geometry",objects:["Cube"],...geom,smooth:true});
 await call("rig",{action:"create",armature:"Rig",bones});
 await write("adult");
 for(const ob of ["Rig","Cube"])await call("set",{target:'objects["'+ob+'"]',values:{scale:[.01,.01,.01]}});
 await write("mini");
 }
 if(mode==="bench"||mode==="pilot"){
 for(let i=0;i<+times;i++)for(const k of sizes){
 if(pro&&rows.some(x=>x.task==="open")){
 task="close";await call("session",{action:"close",pid});pid=null;task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid
 }
 await open(fixture(k));await new Promise(r=>setTimeout(r,200));task="bind-"+k;rep=i;
 const r=official?await call("execute_blender_code",context(ref("blender-character-rigging","bind_mesh",'bind_mesh.run(armature="Rig",meshes=["Cube"])'))):await call("skin",{action:"bind",...opts});
 await new Promise(r=>setTimeout(r,140));console.log(k,i,rows.at(-1),JSON.stringify(r).slice(0,480));save();
 assert(!rows.at(-1).error && (!official||data(r).ok));
 if(!i){await write(side+"-"+k);if(pro){task="prevent-rebind";await call("skin",{action:"bind",...opts},true)}}
 }}
 if(mode==="qa"){
 for(const k of sizes)for(const method of ["official","pro","previous"]){
 await open(fixture((method==="previous"?"baseline-v1/pro":method)+"-"+k));
 for(const [pose,angles] of Object.entries({rest:[0,0,0,0],flex:[-90,55,45,-32],stress:[-135,115,90,-70]})){
 task=method+"-"+k+"-"+pose;
 for(const [i,b] of ["Elbow.L","Elbow.R","Knee.L","Thigh.R"].entries()){
 await call("set",{target:'objects["Rig"].pose.bones["'+b+'"]',values:{rotation_mode:"XYZ",rotation_euler:[0,0,angles[i]*Math.PI/180]}})
 }
 const check=data(await call("skin",{action:"check",...opts}));console.log(task,check);(meta.qa??={})[task]=check;save();
 if(k==="adult"){
 const look=await request("tools/call",{name:"look",arguments:{view:"angles",angles:["front"],targets:["Cube"],isolate:true,size:640}});
 const img=look.content.find(c=>c.type==="image");if(img)writeFileSync("target/skin-study/"+task+".jpg",Buffer.from(img.data,"base64"));else console.log(look.content[0].text.slice(0,300));
 await write(method+"-"+pose);
 }
 }
 }}
 if(mode==="pair"){
 await open(fixture("official-stress"));
 const targets=[];
 const set=(name,values,suffix="")=>call("set",{target:'objects["'+name+'"]'+suffix,values});
 for(const [j,label] of ["Stress","Flex","Rest"].entries()){
 for(const [i,method] of ["official","pro"].entries()){
 const index=2*j+i,s=index?".00"+index:"",x=i?1.07:-1.07,z=(j-1)*2.22-1;
 if(index)await call("file",{action:"import",path:fixture(method+"-"+label.toLowerCase()),objects:["Rig","Cube"]});
 await set("Rig"+s,{location:[x,0,z]});
 await set("Rig"+s,{hide_viewport:true});
 const title="Title"+index;
 await call("object",{action:"create",kind:"text",name:title,location:[x,0,z-.12],rotation:[90,0,0]});
 await set(title,{body:(i?"Rust Pro":"Python")+"   /   "+label,align_x:"CENTER",size:.14,extrude:.002},".data");
 targets.push("Cube"+s,title);
 }}
 await write("Skin-comparison");
 const look=await request("tools/call",{name:"look",arguments:{view:"angles",angles:["front"],targets,isolate:true,size:1536}});
 const img=look.content.find(c=>c.type==="image");assert(img,look.content[0].text);writeFileSync("target/skin-study/comparison.jpg",Buffer.from(img.data,"base64"));
 }
 if(mode==="display"){
 await open(fixture("Skin-comparison"));
 const viewport='screens["Layout"].areas[3].spaces.active';
 await call("set",{target:viewport,values:{"overlay.show_overlays":false,"region_3d.view_distance":9.2,"region_3d.view_location":[0,0,0],"region_3d.view_perspective":"ORTHO","region_3d.view_rotation":[.70710678,.70710678,0,0],"shading.show_cavity":true}});
 await write("Skin-v2-live");
 }
} catch(e){meta.failure=String(e);console.error(e);process.exitCode=1}
finally{if(bg)bg.kill();if(pid){task="close";await call("session",{action:"close",pid}).catch(console.error)}child.stdin.end();meta.ended=Date.now();save()}
