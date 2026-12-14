import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {createRequire} from 'node:module';
import {readFileSync,writeFileSync,appendFileSync,mkdirSync} from 'node:fs';
import {resolve} from 'node:path';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';
import {fixture,controls,probe,check,tolerance} from './grid.mjs';

const bin=resolve('target/pro060/release/rust-blender-mcp.exe');
const hash=x=>createHash('sha256').update(x).digest('hex');
const digest=hash(readFileSync(bin));
assert.equal(digest,'bcd1c9599d101bb5e1c6895395101b68ad97ece6564a2ba5a29ded578741f96e');
const enc=createRequire(resolve('../rust-blender-mcp-extended/target/token-study/package.json'))('js-tiktoken').getEncoding('o200k_base');
const tokens=s=>enc.encode(s,[],[]).length;
const now=()=>new Date().toISOString();
const run=now().replace(/[:.]/g,'-')+'-validation';
const dir='results/'+run;
mkdirSync(dir);
const save=(file,data)=>writeFileSync(dir+'/'+file,JSON.stringify(data,null,2)+'\n');
const log=(file,data)=>appendFileSync(dir+'/'+file+'.jsonl',JSON.stringify(data)+'\n');
const summary=s=>appendFileSync(dir+'/summary.md',s+'\n');
const stamp=performance.now();
const child=spawn(bin,['--pro','--exec','blender','--factory-startup'],{stdio:['pipe','pipe','inherit'],windowsHide:true});
const lines=createInterface({input:child.stdout})[Symbol.asyncIterator]();
const manifest={run,digest,node:process.version,serverPid:child.pid,tolerance,timeoutMs:120000,retries:0,
  mode:'Validation only. No model or competitive workload.',cache:'uncontrolled',tokenizer:'o200k_base',
  fixtureHash:hash(readFileSync('benchmark/grid.mjs')),runnerHash:hash(readFileSync('benchmark/validate.mjs')),
  order:Object.keys(controls),selection:'Preserve active object and selection',undo:'One undo restores observed baseline'};
let id=0,pid,attempt='setup',sampler;
const checks={};
const send=x=>child.stdin.write(JSON.stringify(x)+'\n');
async function rpc(method,params,backend){
  const q={jsonrpc:'2.0',id:++id,method,params};
  const started=now(), t=performance.now();
  let raw,timer,error;
  try {
    send(q);
    const timeout=new Promise((_,reject)=>{timer=setTimeout(()=>reject(Error('MCP timeout')),manifest.timeoutMs)});
    for(;;){
      const line=await Promise.race([lines.next(),timeout]);
      assert(!line.done,'Server closed');
      const msg=JSON.parse(line.value);
      if(msg.id!==id) continue;
      raw=line.value;
      if(msg.error||msg.result.isError) throw Error((msg.error?.message??msg.result.content[0].text).slice(0,240));
      return msg.result;
    }
  } catch(e){error=e.message;throw e}
  finally {
    const ms=performance.now()-t;
    clearTimeout(timer);
    log('calls',{attempt,id,method,tool:params.name,action:params.arguments?.action,backend,started,ms,error,
      requestTokens:tokens(JSON.stringify(q)),replyTokens:raw?tokens(raw):null});
  }
}
const call=(name,args,backend)=>rpc('tools/call',{name,arguments:args},backend);
const read=async()=>JSON.parse((await call('exec',{instance:pid,read_only:true,code:probe,extra:{max_output:250000}},'Python reads Blender data')).content[0].text.trim());
function record(outcome){
  summary(outcome);
  const row='| '+run.slice(0,10)+' | '+attempt+' validation | ';
  appendFileSync('WIN.md',row+'Undecided | ['+outcome+']('+dir+'/summary.md) |\n');
  appendFileSync('PROGRESS.md',row+'['+outcome+']('+dir+'/summary.md) |\n');
  console.log(attempt,outcome);
}
async function memory(){
  sampler=spawn('powershell.exe',['-NoProfile','-File',resolve('benchmark/sample.ps1'),String(child.pid),String(pid),resolve(dir,'memory.csv')],{windowsHide:true,stdio:['ignore','pipe','inherit']});
  const ready=await createInterface({input:sampler.stdout})[Symbol.asyncIterator]().next();
  assert.equal(ready.value,'ready','Memory sampler unavailable');
}
summary('# Runner validation only\n\nNo competitive samples. Baseline, expected failures and undo fingerprints are in checks.json. Calls include protocol overhead. Memory is process working set in bytes. Short spikes may be missed. No GPU samples or AI usage attributed.\n');
save('manifest.json',manifest);
log('usage',{thinkingMs:null,charge:null,tokens:null,reason:'Deterministic controls without a model request. No billing or thinking telemetry.'});
try {
  const init=await rpc('initialize',{protocolVersion:'2025-06-18',capabilities:{},clientInfo:{name:'grid-validation',version:'1'}},'server');
  send({jsonrpc:'2.0',method:'notifications/initialized'});
  const list=(await rpc('tools/list',{},'server')).tools;
  Object.assign(manifest,{server:init.serverInfo,tools:list.map(t=>t.name),schemaTokens:tokens(JSON.stringify(list)),instructionTokens:tokens(init.instructions||'')});
  save('manifest.json',manifest);
  assert.equal(init.serverInfo.version,'0.6.0');
  for(const name of ['session','exec','undo']) assert(manifest.tools.includes(name));
  const before=(await call('session',{action:'list'},'server')).content[0].text;
  assert(before.includes('exec policy blender, read-write'));
  const launch=await call('session',{action:'launch',headless:false},'server launches interactive Blender');
  pid=launch.structuredContent.pid;
  assert(Number.isInteger(pid)&&pid>0&&!before.includes('pid '+pid+' '));
  manifest.blenderPid=pid;
  manifest.launch=launch.content[0].text;
  save('manifest.json',manifest);
  assert.match(manifest.launch,/Blender 5\.3\.0 Release Candidate .*bridge 0\.6\.0 .*interactive/);
  assert(manifest.launch.includes('exec policy blender, read-write'));
  await memory();
  const baseline=await read();
  assert.deepEqual(baseline.slice(1,3),[[],[]]);
  assert.deepEqual(baseline[0][6],['Camera','Cube','Light']);
  checks.baseline=baseline;
  save('checks.json',checks);
  for(const [name,mutation] of Object.entries(controls)){
    attempt=name;
    const t=performance.now();
    log('attempts',{attempt,event:'start',at:now(),role:'control'});
    const expected={valid:[],misplaced:['transform Bench_037'],shared:['shared']}[name];
    const result=checks[name]={expected,expectedObjects:100,expectedDistinct:name==='shared'?99:100};
    await call('exec',{instance:pid,code:fixture+mutation},'Python fixture and Blender mesh API');
    try{
      result.observed=check(await read(),baseline);
      result.verifiedAt=now();
      result.verifyElapsedMs=performance.now()-t;
      assert.deepEqual(result.observed.issues,expected);
      assert.equal(result.observed.distinct,result.expectedDistinct);
    } finally {
      save('checks.json',checks);
      await call('undo',{instance:pid},'Blender undo via PyO3');
      const restored=await read();
      result.reset=hash(JSON.stringify(restored))===hash(JSON.stringify(baseline));
      save('checks.json',checks);
      assert(result.reset,'Baseline mismatch after one undo');
    }
    log('attempts',{attempt,event:'end',at:now(),ms:performance.now()-t,success:true,retries:0});
    record('Passed '+name+' control and one-step reset.');
  }
} catch(e){
  log('attempts',{attempt,event:'error',at:now(),sinceLaunchMs:performance.now()-stamp,success:false,error:e.message.slice(0,300)});
  record('Stopped at '+attempt+'. Check attempts.jsonl before resuming.');
  console.error(e.message.slice(0,300));process.exitCode=1;
} finally {
  sampler?.kill();
  sampler?.stdout.destroy();
  child.stdin.destroy();
  child.stdout.destroy();
  child.kill();
}
