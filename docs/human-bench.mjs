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
let id=0,pid,task,rep,log="target/human-study/"+side+"-"+mode,started=Date.now();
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
 const fixture=k=>resolve("target/human-study",k+".blend");
 const context=q=>({...q,code:q.code.replace("; result=", "; import bpy\nwith bpy.context.temp_override(window=bpy.context.window_manager.windows[0]): result=")});
 if(pro&&mode!=="catalog"){task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid;save()}
 const opts={armature:"Armature",meshes:["Cesium_Man"]};
 const write=async k=>{task="save";const path=fixture(k);return official?call("execute_blender_code",{code:"import bpy; bpy.ops.wm.save_as_mainfile(filepath="+JSON.stringify(path)+",check_existing=False); result={}"}):call("file",{action:"save_as",path})};
const body=opts.meshes[0],root="target/human-study/";
const frame=f=>call("animate",{action:"range",frame_start:1,frame_end:48,frame:f});
const geom=async (more=false)=>{const r=await request("tools/call",{name:"inspect",arguments:{action:"mesh",object:body,include:more?["verts","edges","faces"]:["verts"],evaluated:true,world:true,response:"full",count:20000}});return r.content[0].text};
if(mode==="import"){
 console.log((await call("file",{action:"import",path:resolve(root,"CesiumMan.glb"),options:{merge_vertices:true,bone_heuristic:"FORTUNE"}})).content[0].text.slice(0,800));
 await write("authored");
 const check=await call("rig",{action:"check",armature:opts.armature,full:true});console.log(check.content[0].text.slice(0,350));
 await frame(7);const g=await geom(true);console.log(g.slice(0,320),g.length,g.slice(-100));writeFileSync(root+"topology.txt",g);
}

if(mode==="strip"){
 assert(official);await open(fixture("authored"));
 await call("execute_blender_code",{code:'import bpy; o=bpy.data.objects["Cesium_Man"]; m=o.matrix_world.copy(); o.modifiers.clear(); o.vertex_groups.clear(); o.parent=None; o.matrix_world=m; bpy.data.objects["Armature"].data.pose_position="REST"; bpy.context.view_layer.update(); result={"groups":len(o.vertex_groups),"modifiers":len(o.modifiers)}'});
 await write("clean");
}
if(["pilot","bench"].includes(mode)){
 for(let i=0;i<+times;i++){
 if(pro&&i){task="close";await call("session",{action:"close",pid});pid=null;task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid}
 await open(fixture("clean"));await new Promise(r=>setTimeout(r,250));task="bind-human";rep=i;
 const r=official?await call("execute_blender_code",context(ref("blender-character-rigging","bind_mesh",'bind_mesh.run(armature="Armature",meshes=["Cesium_Man"])'))):await call("skin",{action:"bind",...opts});
 await new Promise(r=>setTimeout(r,150));console.log(i,rows.at(-1),JSON.stringify(r).slice(0,480));save();
 assert(!rows.at(-1).error && (!official||data(r).ok));if(!i)await write(side);
 }}
if(mode==="qa"){
 for(const method of ["authored","official","pro"]){
 await open(fixture(method));await call("set",{target:'objects["Armature"].data',values:{pose_position:"POSE"}});
 for(let f=1;f<=48;f++){
 task=method+"-"+f;await frame(f);
 const g=await geom();const vs=JSON.parse(g.split("of 2338: ")[1].split("\n")[0]);assert.equal(vs.length,2338);
 writeFileSync(root+task+".txt",vs.map(v=>v.join(" ")).join("\n"));
 if([1,7,13,19,25,31,37,43].includes(f)){
 const check=data(await call("skin",{action:"check",...opts}));(meta.qa??={})[task]=check;save();
 if(f===7){console.log(task,check);await write(method+"-walk")}
 }
 }
 }
}

} catch(e){meta.failure=String(e);console.error(e);process.exitCode=1}
finally{if(bg)bg.kill();if(pid){task="close";await call("session",{action:"close",pid}).catch(console.error)}child.stdin.end();meta.ended=Date.now();save()}
