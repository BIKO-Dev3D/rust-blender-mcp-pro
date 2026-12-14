import {spawn} from "node:child_process";
import {createInterface} from "node:readline";
import {resolve} from "node:path";
import assert from "node:assert/strict";
const pid=Number(process.argv[2]);
assert(Number.isInteger(pid)&&pid>0);
const bin=resolve(process.argv[3] || "target/pro060/release/rust-blender-mcp.exe");
for (const mode of ["blender","guarded","off"]) {
 const child=spawn(bin,["--pro","--exec",mode],{stdio:["pipe","pipe","inherit"],windowsHide:true});
 const it=createInterface({input:child.stdout})[Symbol.asyncIterator]();
 let id=0;
 async function request(method,params){
  child.stdin.write(JSON.stringify({jsonrpc:"2.0",method,params,id:++id})+"\n");
  for(;;){const l=await it.next();assert(!l.done,"closed");const o=JSON.parse(l.value);if(o.id!==id)continue;assert(!o.error,JSON.stringify(o.error));return o.result}
 }
 async function call(name,args,fail=false){
  const r=await request("tools/call",{name,arguments:args});
  const message=r.content[0]?.text;
  assert.equal(!!r.isError,fail,message);
  return message;
 }
 try{
  const init=await request("initialize",{protocolVersion:"2025-06-18",capabilities:{},clientInfo:{name:"access-review",version:"1"}});
  child.stdin.write(JSON.stringify({jsonrpc:"2.0",method:"notifications/initialized"})+"\n");
  const list=(await request("tools/list",{})).tools;
  assert.equal(list.length,28);
  const session=await call("session",{action:"use",pid});
  console.log(mode,session);
  assert(session.includes("0.6.0")&&session.includes(mode));
  const run=(code,fail=false)=>call("exec",{code,instance:pid,read_only:true},fail);
  if(mode==="blender"){
   const reply=await run("import bpy, sys, pathlib\nfrom bl_ext.blender_org.mpfb.services.rigservice import RigService\nprint(RigService.__name__,sys.exit.__name__,bpy.ops.object.select_all.poll(),bpy.context.scene.name)");
   console.log(reply);
   assert(reply.includes("RigService blender_access_exit"));
   for(const op of ["quit_blender","read_factory_settings","read_factory_userpref","read_userpref"]){
    // Request only the operator reference. Never invoke these operations.
    const msg=await run("bpy.ops.wm."+op,true);
    assert(msg.includes("Blender access blocks bpy.ops.wm."+op),msg);
    console.log("Blocked",op);
   }
   assert((await run("raise ValueError('scope-test')",true)).includes("scope-test"));
  }else if(mode==="guarded"){
   assert((await run("import pathlib",true)).includes("guarded"));
   assert((await run("print(callable(bpy.ops.wm.read_userpref))")).includes("True"));
  }else{
   assert((await run("print(1)",true)).includes("disabled"));
  }
  console.log(mode,"PASS",init.serverInfo.version);
 }finally{child.stdin.end()}
}
