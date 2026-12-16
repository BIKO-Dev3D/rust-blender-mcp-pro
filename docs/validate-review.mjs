import {spawn} from "node:child_process";
import {createInterface} from "node:readline";


import {resolve} from "node:path";
import assert from "node:assert/strict";
const [bin,project,dest,mode="new",start="31",end="120"]=process.argv.slice(2);
const child=spawn(resolve(bin),["--pro","--factory-startup","--exec","off"],{stdio:["pipe","pipe","inherit"],windowsHide:true});
const it=createInterface({input:child.stdout})[Symbol.asyncIterator]();
let id=0;
async function request(method,params){
 child.stdin.write(JSON.stringify({jsonrpc:'2.0',method,params,id:++id})+'\n');
 for(;;){const l=await it.next();assert(!l.done,"closed");const o=JSON.parse(l.value);if(o.id!==id)continue;return o}
}
let pid;
async function call(name,args,fail=false){
 const r=await request("tools/call",{name,arguments:pid&&name!=="session"?{...args,instance:pid}:args});
 const result=r.result,txt=result?.content?.find(c=>c.type==="text")?.text||r.error?.message||"";
 if(fail){assert(r.error||result?.isError,name+" expected rejection");console.log("rejected",name,txt.slice(0,170));return}
 if(r.error||result?.isError)throw Error(txt);
 const img=result.content.find(c=>c.type=="image");
 if(img){assert.equal(img.mimeType,"image/png");console.log("screenshot bytes",Buffer.from(img.data,'base64').length);return txt}
 if(result.structuredContent)return result.structuredContent;
 try{return JSON.parse(txt)}catch{return txt}
}
try{
await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"validate-review",version:"1"}});
child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
const list=(await request("tools/list",{})).result.tools;
assert.equal(list.length,27);
const s=await call("session",mode==="new"?{action:"launch",file:resolve(project),headless:false}:{action:"use",pid:Number(mode)});
pid=s.pid;console.log("session",pid,s.capabilities);assert(s.capabilities.includes("validate_scene"));
if(mode!=="new"){
 const before=await call("scene",{});
 console.log(before.settings);
 const check=(checks,options={})=>call("validate_scene",{start:1,end:4,checks,...options});
 if(dest==="anchors"){
 const r=await check([{kind:"movement",object:"Mira_rig",bone:"foot.L",limit:0.1},
 {kind:"movement",object:"QA_hand",vertex:0,limit:1.5},
 {kind:"timing",...{object:"QA_hand",target:"QA_prop"},frames:[1,1],expected:1},
 {kind:"timing",object:"QA_hand",target:"QA_prop",expected:1,slack:1}],{response:"full"});
 console.log(JSON.stringify(r));
 assert.deepEqual(r.failures.filter(f=>f.check===1).map(f=>f.frame),[2]);
 assert.equal(r.failures.find(f=>f.check===2).reason,"missing_event");
 assert(!r.failures.some(f=>f.check===3));
 }else if(dest==="production"){
 const t=performance.now();
 const data=await check([{kind:"visibility",object:"Participant 15.001"},{kind:"movement",object:"Participant 15.001",limit:1}],{end:30,response:"full"});
 console.log("30 frames",performance.now()-t,data.failures.length,data.failures[0]);assert.deepEqual(data.frames,[1,30]);
 }else{
 const pair={object:"QA_hand",target:"QA_prop"};
 const camera={kind:"visibility",object:"QA_prop",camera:"QA_cam"};
 const create=(name,location,kind="cube")=>({op:"object",args:{action:"create",kind,name,location,rotation:[0,0,0]}});
 const steps=[create("QA_prop",[100,0,1]),create("QA_hand",[104,0,1]),create("QA_block",[100,0,10]),create("QA_cam",[100,0,21],"camera"),
 {op:"animate",args:{action:"key",target:"object:QA_hand",interpolation:"LINEAR",keys:[[104,0,1],[102,0,1],[101,0,1],[101,0,2]].map((value,i)=>({frame:i+1,value,path:"location"}))}}];
 if(dest==="fixture"){
 assert.equal(process.env.QA_DISPOSABLE_PID,String(pid));
 await call("batch",{steps,dry_run:true});
 await call("batch",{steps,atomic:true});
 }
 const checks=[{kind:"contact",...pair},{kind:"intersection",...pair},{kind:"timing",...pair,expected:3},{kind:"movement",object:"QA_hand",limit:1.5,severity:"critical"},{kind:"foot",object:"QA_hand",limit:0.1},{...camera,occluders:["QA_block"]}];
 const t=performance.now();
 const r=await check(checks,{response:"full"});
 console.log("fixture ms",performance.now()-t,JSON.stringify(r));
 const rows=n=>r.failures.filter(f=>f.reason===n);
 for(const [key,frames] of Object.entries({no_contact:[1],intersection:[2,3,4],timing:[2],movement:[2],floating:[4],sliding:[2,3,4],visibility:[1,2,3,4]}))assert.deepEqual(rows(key).map(f=>f.frame),frames,key);
 assert.equal(rows("no_contact")[0].measurement.gap,2);
 assert.equal(rows("intersection")[1].measurement.depth,1);
 assert.equal(rows("movement")[0].severity,"critical");
 assert.equal(rows("timing")[0].measurement.delta_frames,-1);
 assert(rows("visibility").every(x=>x.measurement.blocked>0));
 const summary=await check(checks);assert.equal(summary.count,r.failures.length);assert(summary.report);
 const report=await call("pro_info",{report:summary.report});assert.deepEqual(report.structuredContent.failures,r.failures);
 const clean=await check([camera,{kind:"movement",object:"QA_prop",limit:0},{kind:"foot",object:"QA_prop"},{kind:"timing",...pair,expected:2},{kind:"contact",...pair,frames:[2,2]},{kind:"intersection",...pair,frames:[1,1]}]);
 assert.equal(clean.pass,true,JSON.stringify(clean));
 await call("validate_scene",{start:2,end:4,checks:[{kind:"foot",object:"QA_hand",vertex:99999}]},true);
 await call("validate_scene",{start:2,end:4,checks:[{kind:"contact",object:"QA_hand"}]},true);
 }
 const after=await call("scene",{});assert.equal(before.settings,after.settings);
 console.log("restored",after.settings);
}
}finally{child.stdin.end()}
