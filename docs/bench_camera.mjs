// Run from the checkout root after cargo build --release. Requires Node 20+.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { mkdtempSync, writeFileSync } from "node:fs";
import { resolve, join } from "node:path";
import assert from "node:assert/strict";

const dir = mkdtempSync(resolve("target/camera-qa-"));
const path = join(dir, "framing.blend");
const exe = resolve("target/release/rust-blender-mcp" + (process.platform === "win32" ? ".exe" : ""));
const server = spawn(exe, ["--exec", "off", "--factory-startup"], { stdio: ["pipe", "pipe", "inherit"] });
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
  await request("initialize", {protocolVersion:"2025-06-18", capabilities:{}, clientInfo:{name:"camera-bench",version:"1"}});
  send({method:"notifications/initialized"});
  const tools = (await request("tools/list", {})).tools.map(t => t.name);
  assert(tools.includes("camera_qa"));
  const session = await call("session", {action:"launch",headless:true});
  console.log(dir, server.pid, session.content[0].text);
  if (process.env.CAMERA_FIXTURE) {
    const fixture = resolve(process.env.CAMERA_FIXTURE);
    await call("file", {action:"open",path:fixture});
    const result = await call("camera_qa", {objects:["Cube"],start:1,end:20});
    assert.equal(result.structuredContent.failed_frames.length, 17);
    console.log("Cold sample complete", performance.now());
    await call("session", {action:"close"});
  } else {
    await call("animate", {action:"key",target:"object:Cube",interpolation:"LINEAR",keys:[
      {path:"location",frame:1,value:[0,0,0]}, {path:"location",frame:20,value:[8,0,0]}
    ]});
    await call("object", {action:"create",kind:"cube",name:"Screen",location:[3.68,-3.46,2.48],options:{size:2}});
    await call("file", {action:"save_as",path});
    await call("file", {action:"open",path});
    const qa = async args => (await call("camera_qa", {objects:["Cube"],...args})).structuredContent;
    const visible = await qa({start:1});
    assert.equal(visible.pass, true);
    const blocked = await qa({start:1,occluders:["Screen"]});
    assert.equal(blocked.frames[0].objects[0].blocked, 9);
    const args = {start:1,end:20};
    const report = await qa(args);
    assert(report.failed_frames.length > 0 && report.failed_frames.length < 20);
    assert.equal(report.first_failure, 4);
    assert.equal(report.last_failure, 20);
    assert.equal(report.worst_frame, 7);
    await assert.rejects(qa({start:17,objects:["MissingSubject"]}), /MissingSubject/);
    assert.equal((await qa({})).frames[0].frame, 1);
    for (let i=0;i<5;i++) await qa(args);
    const ms = [];
    for (let i=0;i<30;i++) {
      const start = performance.now();
      const current = await qa(args);
      ms.push(performance.now()-start);
      assert.deepEqual(current, report);
    }
    const sorted = ms.toSorted((a,b)=>a-b);
    const summary = {median:(sorted[14]+sorted[15])/2,p95:sorted[28],min:sorted[0],max:sorted[29]};
    writeFileSync(join(dir,"results.json"), JSON.stringify({tools,summary,ms,report,blocked},null,2));
    console.log(JSON.stringify({summary,failed:report.failed_frames}));
    await call("set", {target:"object:Camera",values:{"data.type":"ORTHO","data.ortho_scale":10,"data.shift_x":0.1}});
    const ortho = await qa(args);
    const width = row => row.objects[0].bounds[2]-row.objects[0].bounds[0];
    assert(Math.abs(width(ortho.frames[0])-width(ortho.frames.at(-1))) < 1e-6);
    await call("file", {action:"save_as",path:join(dir,"ortho.blend")});
    writeFileSync(join(dir,"ortho.json"),JSON.stringify(ortho,null,2));
    if (process.env.CAMERA_ASSET_CHECK === "1") {
      const found = await call("assets", {action:"search",kind:"texture",query:"brick"});
      console.log("Asset search",found.content[0].text.slice(0,120));
    }
    await call("session", {action:"close"});
  }
} finally {
  server.stdin.end();
}
