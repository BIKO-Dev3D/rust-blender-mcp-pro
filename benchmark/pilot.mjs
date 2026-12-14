import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {createRequire} from 'node:module';
import {existsSync,readFileSync,writeFileSync,appendFileSync,mkdirSync} from 'node:fs';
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
const mode=process.argv[2];
assert(/^(preflight|A|B|C|replay)$/.test(mode));
const root='results/01-grid100-run01';
mkdirSync(root,{recursive:true});
const run=mode+'-'+now().replace(/[:.]/g,'-');
const dir=root+'/'+run;
mkdirSync(dir);
const save=(file,data)=>writeFileSync(dir+'/'+file,JSON.stringify(data,null,2)+'\n');
const log=(file,data)=>appendFileSync(dir+'/'+file+'.jsonl',JSON.stringify(data)+'\n');
const summary=s=>appendFileSync(dir+'/summary.md',s+'\n');
const stamp=performance.now();
const pid=28792;
const child=spawn(bin,['--pro','--exec','blender','--pid',String(pid)],{stdio:['pipe','pipe','inherit'],windowsHide:true});
const lines=createInterface({input:child.stdout})[Symbol.asyncIterator]();
const manifest={run,digest,node:process.version,serverPid:child.pid,blenderPid:pid,tolerance,timeoutMs:120000,retries:1,
 mode,cache:'uncontrolled first call or warm process per schedule',tokenizer:'o200k_base',
 fixtureHash:hash(readFileSync('benchmark/grid.mjs')),runnerHash:hash(readFileSync('benchmark/pilot.mjs')),
 selection:'Preserve active object and selection',undo:'One undo restores observed baseline'};
let id=0,attempt='setup',sampler;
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
  const row='| '+now().slice(0,10)+' | '+attempt+' pilot | ';
  appendFileSync('WIN.md',row+'Undecided | ['+outcome+']('+dir+'/summary.md) |\n');
  appendFileSync('PROGRESS.md',row+'['+outcome+']('+dir+'/summary.md) |\n');
  console.log(attempt,outcome);
}
async function memory(){
  sampler=spawn('powershell.exe',['-NoProfile','-File',resolve('benchmark/sample.ps1'),String(child.pid),String(pid),resolve(dir,'memory.csv')],{windowsHide:true,stdio:['ignore','pipe','inherit']});
  const ready=await createInterface({input:sampler.stdout})[Symbol.asyncIterator]().next();
  assert.equal(ready.value,'ready','Memory sampler unavailable');
}
summary('# Grid pilot '+run+'\n');
save('manifest.json',manifest);
log('usage',{thinkingMs:null,charge:null,tokens:null,reason:'No billing or thinking telemetry. Fresh model totals reconciled separately in parent usage.jsonl.'});
const baseline=JSON.parse(readFileSync('results/2026-12-14T07-57-51-830Z-validation/checks.json')).baseline;
const equal=x=>JSON.stringify(x)===JSON.stringify(baseline);
const strategies={};
function validate(method,q){
  assert(['batch','exec'].includes(q.name));
  const args=q.arguments;
  assert(!args.instance && !args.dry_run);
  if(method==='A') assert.equal(q.name,'batch');
  if(method==='B') assert.equal(q.name,'exec');
  if(q.name==='batch'){
    assert(args.atomic===true);
    for(const s of args.steps){
      assert(['object','exec','set','mesh_edit'].includes(s.op));
      if(method==='A') assert(s.op!=='exec');
    }
  }
}
async function trial(method,phase,q){
  attempt=phase+'-'+method;
  validate(method,q);
  const prior=await read();
  assert(equal(prior),'Unexpected scene before attempt');
  const start=now(), t=performance.now();
  log('attempts',{attempt,event:'start',start,method,phase});
  const result=checks[attempt]={expected:'100 independent cubes, no issues and one undo'};
  const backend=q.name==='exec'?'Python via PyO3 and Blender API':'Rust batch via PyO3 and Blender operators. See strategy for steps.';
  try {
    await call(q.name,{...q.arguments,instance:pid},backend);
  } catch(e){
    if(e.message==='MCP timeout') throw e;
    result.error=e.message.slice(0,200);
  }
  const after=await read();
  result.observed=check(after,baseline);
  result.verifiedAt=now();
  result.throughCheckMs=performance.now()-t;
  save('checks.json',checks);
  result.changed=!equal(after);
  if(result.changed) await call('undo',{instance:pid},'Blender undo via PyO3');
  result.reset=equal(await read());
  result.success=!!(!result.error&&result.changed&&result.reset&&!result.observed.issues.length);
  save('checks.json',checks);
  const row={attempt,event:'end',method,phase,start,ms:performance.now()-t,...result};
  log('attempts',row);
  record((result.success?'Passed':'Failed')+' '+attempt+' reset='+result.reset+'.');
  if(!result.success) console.log(result.error,result.observed.issues.slice(0,4));
  assert(result.reset,'Reset failed. Stop before any further calls.');
  return result.success;
}
try {
  const init=await rpc('initialize',{protocolVersion:'2025-06-18',capabilities:{},clientInfo:{name:'grid-pilot',version:'1'}},'server');
  send({jsonrpc:'2.0',method:'notifications/initialized'});
  const list=(await rpc('tools/list',{},'server')).tools;
  Object.assign(manifest,{server:init.serverInfo,tools:list.map(t=>t.name),schemaTokens:tokens(JSON.stringify(list)),instructionTokens:tokens(init.instructions||'')});
  assert.equal(init.serverInfo.version,'0.6.0');
  const sessions=(await call('session',{action:'list'},'server')).content[0].text;
  assert(sessions.includes('exec policy blender, read-write')&&sessions.includes('pid 28792 | Blender 5.3.0 Release Candidate | bridge 0.6.0 | interactive'));
  manifest.policy='blender';
  save('manifest.json',manifest);
  await memory();
  assert(equal(await read()),'Baseline differs from control');
  if(mode==='preflight'){
    checks.baseline=true;
    save('checks.json',checks);
    record('Read-only baseline matched.');
  } else if(mode==='replay'){
    const order=['ABC','BCA','CAB','ABC','BCA','CAB'];
    manifest.schedule=order;
    for(const m of 'ABC'){
      const path=readFileSync(root+'/'+m+'.path','utf8').trim();
      const raw=readFileSync(path+'/strategy.json');
      assert.equal(hash(raw),JSON.parse(readFileSync(path+'/manifest.json')).strategyHash);
      strategies[m]=JSON.parse(raw);
      save(m+'.json',strategies[m]);
    }
    save('manifest.json',manifest);
    for(const [i,methods] of order.entries()) for(const m of methods){
      const ok=await trial(m,i?'round'+i:'warmup',strategies[m]);
      if(!ok) await trial(m,(i?'round'+i:'warmup')+'-retry',strategies[m]);
    }
  } else {
    const q=JSON.parse(readFileSync(0,'utf8').trim());
    validate(mode,q);
    save('strategy.json',q);
    manifest.strategyHash=hash(readFileSync(dir+'/strategy.json'));
    const flag=root+'/'+mode+'.first';
    const retry=existsSync(flag);
    const previous=retry?readFileSync(flag,'utf8'):null;
    if(retry){
      assert(!existsSync(root+'/'+mode+'.path'));
      assert(JSON.parse(readFileSync(previous+'/checks.json'))['fresh-'+mode].reset);
      manifest.retryOf=previous;
      writeFileSync(root+'/'+mode+'.retry',dir,{flag:'wx'});
    } else writeFileSync(flag,dir,{flag:'wx'});
    save('manifest.json',manifest);
    if(await trial(mode,retry?'retry':'fresh',q)) writeFileSync(root+'/'+mode+'.path',dir,{flag:'wx'});
    else process.exitCode=2;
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

