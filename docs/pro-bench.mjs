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
let id=0,pid,task,rep,log="target/final-"+side+"-"+mode,started=Date.now();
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
 if(mode!=="catalog"){
 if(official && mode==="run") await background();
 if(!official){task="launch";pid=meta.blenderPid=data(await call("session",{action:"launch",headless:true})).pid;save()}
 if(mode==="run"||mode==="live"){
 await run("file",()=>call(official?"get_blendfile_summary_path_info":"file"),r=>/is_saved|never saved|unsaved_changes/.test(JSON.stringify(r)));
 await run("scene",()=>call(official?"get_objects_summary":"scene"),r=>["Cube","Camera","Light"].every(x=>JSON.stringify(r).includes(x)));
 await run("cube",()=>official?call("get_object_detail_summary",{name:"Cube"}):call("inspect",{target:"object:Cube"}),r=>/Cube/.test(JSON.stringify(r))&&/mesh/i.test(JSON.stringify(r)));
 await run("missing",()=>official?call("get_object_detail_summary",{name:"Missing_999"}).catch(()=>null):call("inspect",{target:"object:Missing_999"}).catch(()=>null),r=>!r||/not found|does not exist|error/i.test(JSON.stringify(r)),1);
 }
 if(mode==="run"){
 await run("recover",()=>official?call("get_object_detail_summary",{name:"Cube"}):call("inspect",{target:"object:Cube"}),r=>/Cube/.test(JSON.stringify(r))&&/mesh/i.test(JSON.stringify(r)),1);
 }
 if(mode==="run"||mode==="probe"){
 for(const [scene,path,obj,camera] of [["animated",file,"Cube","Camera"],["bmw",join(assets,"production/bmw27/bmw27_cpu.blend"),"carShell","Camera"],["classroom",join(assets,"production/classroom/classroom.blend"),"corkboard.001","renderCam"]]){
 await open(path);
 for(const n of (mode==="probe"?[100]:[100,500,1000])){
 task=scene+n;
 for(rep=0;rep<+times;rep++){
 for(let start=1;start<=n;start+=100){
 const end=start+99;
 const r=official?await call("execute_blender_code",ref("blender-camera-framing","camera_frame",'camera_frame.run(objects=["'+obj+'"],camera="'+camera+'",frames="'+start+'-'+end+'")',path)):await call("camera_qa",{objects:[obj],camera,start,end});
 const d=data(r),v=d.failed??d.failed_count??d.failed_frames?.length;
 Object.assign(rows.at(-1),{frame:start,failed:v,valid:(d.samples??d.frames?.length)===100 && Number.isInteger(v)&&(scene!=="animated"||v===(start===1?97:100))});
 }
 save();
 }
 console.log(task,rows.at(-1));
 }
 if(mode==="probe")break;
 }
 await open(col);
 const objects=Array.from({length:100},(_,i)=>'Test_'+i);
 await run("floating",()=>official?call("execute_blender_code",ref("blender-asset-qa","qa_check",'{"floating":qa_check.run(objects='+JSON.stringify(['Base',...objects])+',tol=0.001,uv=False)["floating"]}',col)):call("collision_advanced",{objects,supports:["Base"],action:"floating"}),r=>{
 const d=data(r);rows.at(-1).floating=d.floating_count??d.floating?.length;return rows.at(-1).floating===50});
 }
 if(mode==="occlusion"){
 await open(file);
 task="occlusion";
 const blocked=data(await call("camera_qa",{objects:["Cube"],start:1,occluders:["Screen"],response:"full"}));
 console.log(blocked.frames[0].objects[0]);
 assert.equal(blocked.frames[0].objects[0].blocked,9);
 const r=await request("tools/call",{name:"look",arguments:{view:"frames",frames:[1,4,20],targets:["Cube"],isolate:true,size:480}});
 const c=r.content.find(x=>x.type==="image");assert(c,JSON.stringify(r.content).slice(0,200));
 writeFileSync("target/isolated.jpg",Buffer.from(c.data,"base64"));
 }
 if(mode==="visual"){
 task="visual";rep=1;
 for(const [scene,path,obj,camera] of [["animated",file,"Cube","Camera"],["bmw",join(assets,"production/bmw27/bmw27_cpu.blend"),"carShell","Camera"],["classroom",join(assets,"production/classroom/classroom.blend"),"corkboard.001","renderCam"]]){
 await open(path);task="visual";rep=1;
 const r=await request("tools/call",{name:"look",arguments:{view:scene==="animated"?"frames":"camera",...(scene==="animated"?{frames:[1,4,20]}:{}),size:480}});
 let i=0;
 for(const c of r.content){if(c.type==="image")writeFileSync("target/"+scene+"-qa"+(i++)+"."+(c.mimeType==="image/png"?"png":"jpg"),Buffer.from(c.data,"base64"));else console.log(c.text?.slice(0,200))}
 assert(i>0);
 const refRows=readFileSync("target/final-rust-run.ndjson","utf8").trim().split("\n").map(x=>JSON.parse(x)).filter(x=>x.row.task===scene+"1000");
 for(const [j,x] of refRows.entries()){
 const summary=data(await call("camera_qa",x.q.arguments));
 const report=data(await call("pro_info",{report:summary.report}));
 assert.deepEqual(report.structuredContent.frames,x.r.structuredContent.frames);
 assert.equal(summary.failed,report.structuredContent.failed_frames.length);
 }
 console.log(scene,refRows.length,"full reports matched");
 }
 await open(col);
 const x=JSON.parse(readFileSync("target/final-rust-run.ndjson","utf8").trim().split("\n").find(x=>JSON.parse(x).row.task==="floating"));
 const summary=data(await call("collision_advanced",x.q.arguments));
 const report=data(await call("pro_info",{report:summary.report}));
 assert.deepEqual(report.structuredContent.objects,x.r.structuredContent.objects);
 console.log("placement reports matched");
 }
 if(mode==="guard"){
 task="guard";
 const a={objects:["Cube"],action:"floating",ground_z:-1};
 const test=async()=>data(await call("collision_advanced",a)).floating_count;
 assert.equal(await test(),0);
 const move={op:"set",args:{target:"object:Cube",values:{location:[0,0,3]}}};
 const gate={op:"verify_collision",args:a};
 const batch={steps:[move,gate],atomic:true};
 await call("batch",{steps:[move,{op:"object",args:{action:"transform",objects:["Cube"],loction:[0,0,9]}}]},true);
 assert.equal(await test(),0);
 await call("batch",{steps:[move,{op:"object",action:"delete"}]},true);
 assert.equal(await test(),0);
 await call("inspect",{target:"object:Cube",extra:{target:"object:Light"}},true);
 await call("batch",{...batch,dry_run:true});
 await call("batch",batch,true);assert.equal(await test(),0);
 gate.args={...a,repair:{object:"Cube",location:[0,0,2]}};
 await call("batch",batch,true);assert.equal(await test(),0);
 gate.args.repair.location=[0,0,0];
 const q={...batch,operation_id:"once"};
 const v=data(await call("batch",q));assert(v.results[1].repaired);assert.equal(await test(),0);
 await call("batch",q,true);
 await call("batch",{...batch,expected_revision:999999},true);
 await call("batch",{...batch,atomic:false},true);
 const raw=JSON.parse((await call("pro_info",{report:v.report})).content[0].text);
 assert(raw.structuredContent.results[1].data.verified);
 for(const t of list.filter(x=>x.name!=="pro_info"))assert.equal(data(await call("pro_info",{tool:t.name})).name,t.name);
 console.log("guards passed");
 }
 }
} catch(e){meta.failure=String(e);console.error(e);process.exitCode=1}
finally{if(bg)bg.kill();if(pid){task="close";await call("session",{action:"close",pid}).catch(console.error)}child.stdin.end();meta.ended=Date.now();save()}
