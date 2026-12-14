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
let id=0,pid,task,rep,log="target/rig-study/"+side+"-"+mode,started=Date.now();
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
 if(!rep||r.isError)appendFileSync(log+".ndjson",JSON.stringify({row,q,r})+"\n");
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
 const fixture=k=>resolve("target/rig-study",k+".blend");
 const types=["basic_human","human","basic_quadruped"];
 const reference=(mod,expr)=>ref("blender-character-rigging",mod,expr);
 if(mode==="fixtures"){
 assert(official);
 for(const k of types){
 await background();
 task="generate-"+k;
 const args=reference("rigify_build",'rigify_build.run(add="'+k+'",generate=True)');
 args.code+='; import bpy; bpy.ops.wm.save_as_mainfile(filepath='+JSON.stringify(fixture(k))+',check_existing=False)';
 const r=data(await call("execute_blender_code",args));console.log(k,r);assert(r?.rig);
 }
 }
 const rig=async args=>data(await call("rig",args));
 const check=async armature=>official?data(await call("execute_blender_code",reference("rig_check",'rig_check.run(armature="'+armature+'")'))):rig({armature});
 const context=q=>({...q,code:q.code.replace("; result=", "; import bpy\nwith bpy.context.temp_override(window=bpy.context.window_manager.windows[0]): result=")});
 const game=()=>official?call("execute_blender_code",context(reference("rigify_build",mode==="helper"?'{"bones":rigify_build.game_skeleton(rigify_build.bpy.data.objects["rig"])[1]+1}':'rigify_build.run(rig="rig",game_skel=True)'))):call("rig",{action:"game_skeleton",armature:"rig"});
 if(pro&&mode!=="catalog"){task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid;save()}
 if(["trial","bench","repeat","helper","context"].includes(mode)){
 for(const k of types){
 for(let i=0;i<+times;i++){
 if(pro&&mode==="bench"&&rows.some(x=>x.task.endsWith("-verify"))){
 task="close";await call("session",{action:"close",pid});pid=null;task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid;
 }
 await open(fixture(k));rep=i;
 if(!i){
 task=k+"-wrong";
 const missing=await check("MissingRig").catch(()=>null);assert(!missing?.bones && rows.at(-1).error,"Missing name must be rejected");
 }
 task=k+"-check";
 const d=await check("rig");
 console.log(task,i,d);assert(d?.bones>0);
 rows.at(-1).facts={bones:d.bones,deform:d.deform_bones,pass:d.pass,warnings:d.warnings};
 task=k+"-build";
 const g=data(await game());console.log(task,i,g);assert.equal((g?.game_skeleton??g)?.bones,d.deform_bones+1);
 task=k+"-verify";
 const v=await check("GAME_rig");console.log(task,i,v);assert.equal(v.bones,d.deform_bones+1);assert.equal(v.deform_bones,d.deform_bones);
 rows.at(-1).facts={bones:v.bones,deform:v.deform_bones,pass:v.pass,warnings:v.warnings};
 if(!i && ["context","trial"].includes(mode)){
 task=k+"-save";const path=fixture(side+"-"+k);
 if(official)await call("execute_blender_code",{code:"import bpy; bpy.ops.wm.save_as_mainfile(filepath="+JSON.stringify(path)+",check_existing=False); result={}"});
 else await call("file",{action:"save_as",path});
 }
 save();
 }
 }
 }
 if(mode==="controls"){
 task="create";rep=0;
 const armature="TestRig";
 const root={name:"Base",head:[0,0,0],tail:[0,0,1],deform:false};
 const left={name:"Arm.L",head:[0,0,1],tail:[1,.15,1],connected:true,parent:"Base"};
 const right={...left,name:"Arm.R",tail:[-1,.15,1],up:[0,1,0]};
 const tip={name:"Hand.L",head:left.tail,tail:[2,0,1],parent:left.name,connected:true,limits:[[-1,1],[-1,1],[-1,1]],ik:2};
 const create={action:"create",armature,bones:[tip,right,left,root]};
 for(const bones of [[root,root],[{...left,parent:"Arm.L"}],[{...root,tail:root.head}],[{...root,ik:4}]]){
 await call("rig",{...create,bones},true);
 }
 const created=await rig(create);console.log(created);assert.equal(created.bones,5);
 await call("rig",create,true);
 const initial=await rig({armature,full:true});console.log(initial);assert(initial.warnings.includes("mirror_roll"));
 const repair=await rig({armature,action:"mirror_roll",bone:"Arm.L"});assert(repair.verified);
 const fixed=await rig({armature,full:true});assert(!fixed.warnings.includes("mirror_roll"));
 for(const influence of [0,0.5,1])assert.equal((await rig({armature,action:"switch",bone:tip.name,influence})).influence,influence);
 await call("rig",{armature,action:"switch",bone:tip.name,influence:2},true);
 await call("rig",{armature:"Cube"},true);
 await call("batch",{steps:[{op:"rig",args:{action:"create",armature:"Rollback",bones:[root]}},{op:"rig",args:{armature:"MissingRig"}}]},true);
 await call("rig",{armature:"Rollback"},true);
 const drift={action:"create",armature:"Drift",bones:[root,left,{...right,tail:[-1.1,.15,1],up:[0,0,1]}]};
 await rig(drift);assert((await rig({armature:"Drift"})).warnings.includes("mirror_position"));
 await call("rig",{armature:"Drift",action:"mirror_roll",bone:"Arm.L"},true);
 const path=fixture("controls");await call("file",{action:"save_as",path});
 console.log("controls passed");
 }
 if(mode==="quality"){
 const report={};
 for(const k of types){
 const rest=[];
 for(const implementation of ["official","pro"]){
 task="quality";rep=0;
 await open(fixture(implementation+"-"+k));
 const d=await rig({armature:"GAME_rig",full:true});
 assert(d.pass);assert.equal(d.roots,1);
 rest.push(d.details.rest);
 }
 const [a,b]=rest;assert.equal(a.length,b.length);
 const diffs={bones:a.length,hierarchy:0,endpoint:0,axis:0};
 for(const x of a){
 const y=b.find(v=>v.name===x.name);assert(y,x.name);
 if(x.parent!==y.parent||x.deform!==y.deform)diffs.hierarchy++;
 for(const key of ["head","tail","z"]){
 const delta=Math.hypot(...x[key].map((v,i)=>v-y[key][i]));
 const field=key==="z"?"axis":"endpoint";diffs[field]=Math.max(diffs[field],delta);
 }
 }
 console.log(k,diffs); report[k]=diffs;
 writeFileSync("target/rig-study/"+k+"-rest.json",JSON.stringify(rest));
 writeFileSync("target/rig-study/quality.json",JSON.stringify(report,null,2));
 }
 }
 if(mode==="pose"){
 await open(fixture("controls"));
 task="readback";rep=0;
 const tip='objects["TestRig"].pose.bones["Hand.L"]',control='objects["TestRig"].pose.bones["IK_Hand.L"]';
 const inspect=async target=>(await call("inspect",{target,all:true,depth:0,response:"full"})).content[0].text;
 for(const t of [tip,tip+'.constraints["BMCP_IK"]',tip+'.constraints[0]']){
 const text=await inspect(t);console.log(t,text.split("\n").filter(x=>/limit|chain_count|target|influence|min_x|max_x|matrix:/.test(x)).join("\n"));
 }
 const pose=async()=> (await inspect(tip)).split("\n").find(x=>x.trim().startsWith("matrix:"));
 const rest=await pose();console.log(rest);
 await call("set",{target:control,values:{location:[0.25,0.2,0.2]}});
 const ik=await pose();console.log(ik);
 await rig({action:"switch",armature:"TestRig",bone:"Hand.L",influence:0});
 const fk=await pose();console.log(fk);
 assert(rest&&ik&&fk&&ik!==rest&&ik!==fk);
 }
 // tests
} catch(e){meta.failure=String(e);console.error(e);process.exitCode=1}
finally{if(bg)bg.kill();if(pid){task="close";await call("session",{action:"close",pid}).catch(console.error)}child.stdin.end();meta.ended=Date.now();save()}
