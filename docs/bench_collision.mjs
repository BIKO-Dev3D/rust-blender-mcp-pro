// Run from the checkout root after cargo build --release. Requires Node 20+.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { mkdtempSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";
import assert from "node:assert/strict";

const dir = mkdtempSync(resolve("target/collision-"));
const path = join(dir, "contact.blend");
const exe = resolve("target/release/rust-blender-mcp" + (process.platform === "win32" ? ".exe" : ""));
const reference = !process.argv[2] && process.env.QA_REFERENCE;
const server = spawn(exe, ["--exec", reference ? "full" : "off", "--factory-startup"], { stdio: ["pipe", "pipe", "inherit"] });
const lines = createInterface({input: server.stdout})[Symbol.asyncIterator]();
let id = 0;
const send = msg => server.stdin.write(JSON.stringify({jsonrpc:"2.0", ...msg}) + "\n");
async function request(method, params) {
  send({method, params, id: ++id});
  for (;;) {
    const line = await lines.next();
    assert(!line.done, "Server exited");
    const reply = JSON.parse(line.value);
    if (reply.id !== id) continue;
    if (reply.error) throw Error(JSON.stringify(reply.error));
    return reply.result;
  }
}
async function call(name, args) {
  const result = await request("tools/call", {name, arguments: args});
  if (result.isError) throw Error(name + " " + JSON.stringify(result.content));
  return result;
}
try {
  await request("initialize", {protocolVersion:"2025-06-18", capabilities:{}, clientInfo:{name:"collision-bench",version:"1"}});
  send({method:"notifications/initialized"});
  const tools = (await request("tools/list", {})).tools.map(t => t.name);
  assert.equal(new Set(tools).size,23);
  assert(tools.includes("collision_advanced"));
  const session=await call("session",{action:"launch",headless:true});
  const pid=session.structuredContent.pid;
  const invoke=(name,args)=>call(name,{...args,instance:pid});
  const check=async args=>(await invoke("collision_advanced",args)).structuredContent;
  const result={tools,benchmarks:[]};
  console.log(dir,pid);
  function save() { writeFileSync(join(dir,"results.json"),JSON.stringify(result,null,2)); }
  const marker=process.env.MEMORY_MARKER;
  const mark=x=>{if(marker)writeFileSync(marker,pid+" "+x)};
  async function benchmark(label,cases,count) {
    const times={}, first={};
    for (const [k,f] of Object.entries(cases)) {
      first[k]=await f();
      await f();
      times[k]=[];
    }
    for (let i=0;i<count;i++) {
      const entries=Object.entries(cases);
      if(i%2) entries.reverse();
      for (const [k,f] of entries) {
        mark(label+" "+k+" "+i);
        const start=performance.now();
        const got=await f();
        times[k].push(performance.now()-start);
        mark("idle");
        assert.deepEqual(got,first[k]);
      }
    }
    const summary={};
    for(const [k,t] of Object.entries(times)){
      const s=t.toSorted((a,b)=>a-b);
      summary[k]={median:(s[count/2-1]+s[count/2])/2,p95:s[Math.ceil(.95*count)-1]};
    }
    result.benchmarks.push({label,summary,times,first});
    console.log(label,JSON.stringify(summary));save();
    return first;
  }
  if(process.argv[2]) {
    const scene=process.argv[2];
    const objects=process.argv.slice(3);
    assert(objects.length>=2);
    await invoke("file",{action:"open",path:resolve(scene)});
    result.subjects=objects;
    const observed=await benchmark("production",{
      intersections:()=>check({action:"intersections",objects}),
      overlaps:async()=> (await invoke("measure",{action:"overlaps",objects})).content[0].text,
      all:()=>check({objects})
    },50);
    const hits=observed.overlaps.split("\n").filter(line=>line.endsWith("triangle pairs cross"));
    const pairs=observed.intersections.pairs;
    assert.equal(pairs.length,objects.length*(objects.length-1)/2);
    assert.equal(hits.length,pairs.filter(p=>p.intersects).length);
    for (const pair of pairs) {
      assert.equal(pair.intersects,hits.some(line=>line.startsWith(pair.a+" x "+pair.b+": ")));
    }
  } else {
    const cube=(name,location,size)=>({op:"object",args:{action:"create",kind:"cube",name,location,options:{size}}});
    const names=Array.from({length:100},(_,i)=>"Test_"+i);
    const offsets=[0,.5,-.25,2];
    const steps=[cube("Base",[0,0,-20],40),
      ...names.map((name,i)=>cube(name,[(i%10-4.5)*3,(Math.floor(i/10)-4.5)*3,1+offsets[i%4]],2)),
      cube("Inner",[0,0,-20],2),cube("Outside",[50,0,1],2),
      cube("Pedestal",[50.25,-0.2,-0.625],0.25)];
    await invoke("batch",{steps});
    await invoke("mesh_edit",{op:"set_geometry",objects:["Sheet"],
      verts:[[50,0,1],[52,0,1],[50,2,1]],faces:[[0,1,2]]});
    await invoke("file",{action:"save_as",path});
    await invoke("file",{action:"open",path});
    const supports=["Base"];
    const pair=await check({objects:["Inner","Outside"],supports});
    assert.equal(pair.pairs[0].relation,"contained");
    assert.equal(pair.pairs[0].intersects,false);
    assert.equal(pair.pairs[0].depth,21);
    assert.equal(pair.objects[1].floating,true);
    assert.equal(pair.objects[1].gap,null);
    result.special=pair;
    const narrow=await check({objects:["Outside"],supports:["Pedestal"]});
    assert.equal(narrow.objects[0].gap,0.5);
    assert.equal(narrow.objects[0].floating,true);
    const sheet=await check({objects:["Sheet","Outside"],action:"penetration"});
    assert.equal(sheet.pairs[0].method,"sampled_intrusion");
    assert.equal(sheet.pairs[0].depth,1);
    const plane=await check({objects:["Test_1","Test_2"],ground_z:0.5,action:"floating"});
    assert.equal(plane.objects[0].floating,false);
    assert.equal(plane.objects[1].below_ground,true);
    result.extra={narrow,sheet,plane};
    await assert.rejects(check({objects:["Base"],supports}),/disjoint/);
    await assert.rejects(check({objects:["Base"],tolerance:-1}),/nonnegative/);
    await assert.rejects(check({objects:["Camera"]}),/mesh/);
    if(process.env.QA_REFERENCE) {
      const ref=JSON.stringify(resolve(process.env.QA_REFERENCE));
      await invoke("exec",{read_only:true,code:'import sys; sys.dont_write_bytecode=True; sys.path.insert(0,'+ref+'); import qa_check'});
    }
    for (const size of [10,50,100]) {
      const objects=names.slice(0,size);
      const cases={
        all:()=>check({objects,supports}),
        floating:()=>check({objects,supports,action:"floating"}),
        placement:async()=> (await invoke("measure",{objects,ground:supports,tolerance:.001,action:"placement"})).structuredContent
      };
      if(process.env.QA_REFERENCE) cases.python=async()=>{
        const code='import json,qa_check; print(json.dumps(qa_check.run(objects='+JSON.stringify([...supports,...objects])+',tol=0.001,uv=False)["floating"]))';
        const r=await invoke("exec",{code,read_only:true,max_output:50000});
        return JSON.parse(r.content[0].text.trim().split("\n")[0]);
      };
      const r=await benchmark("cubes"+size,cases,20);
      assert.equal(r.all.objects.length,size);
      assert.deepEqual(r.all.objects,r.floating.objects);
      for(let i=0;i<size;i++){
        const z=offsets[i%4],p=r.all.pairs[i],o=r.all.objects[i];
        assert.equal(o.name,objects[i]);
        assert.equal(p.intersects,z<=0);
        assert.equal(o.floating,z>0);
        assert.equal(o.gap,Math.max(0,z));
        assert.equal(p.depth,Math.max(0,-z));
        assert(Math.abs(r.placement.items[i].gap-z)<1e-5);
        if(r.python)assert.equal(r.python.some(f=>f.object===o.name),o.floating);
      }
    }
    await invoke("set",{target:"object:Outside",values:{scale:[-1,2,1.75]}});
    const scaled=await check({objects:["Outside"],supports:["Pedestal"]});
    assert.equal(scaled.pairs[0].depth,0.25);
    await invoke("modifier",{objects:["Outside"],type:"BEVEL",props:{width:0.1,segments:2}});
    const evaluated=await check({objects:["Outside"],supports:["Pedestal"]});
    assert(evaluated.triangles>scaled.triangles);
    result.extra.scaled=scaled;
    result.extra.evaluated=evaluated;
  }
  await call("session",{action:"close",pid});
  result.validated=true;
  save();
} finally {
  server.stdin.end();
}
