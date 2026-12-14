import {readFileSync,writeFileSync} from "node:fs";
import assert from "node:assert/strict";
const adaptive=!!process.env.FACE_ADAPTIVE;
const read=f=>readFileSync((adaptive?"target/facial-adaptive/":"target/facial-study/")+f,"utf8");
const out={},median=v=>v.sort((a,b)=>a-b)[Math.floor(v.length/2)];
for(const side of ["official","pro"]){
const data=JSON.parse(read(side+"-bench.json"));assert(!data.failure);
const mem=read(side+"-bench-memory.csv").trim().split(/\r?\n/).slice(1).map(l=>l.split(",").slice(0,3).map(Number));
const result=out[side]={initial:data.catalog+data.instructions,definitions:data.catalog,instructions:data.instructions,outputs:data.outputs};
for(const name of ["centered","fixture"]){
 const trials=[];
 for(let i=0;i<5;i++){
 const calls=data.rows.filter(r=>r.task.startsWith(name+"-")&&r.rep===i);
 assert.equal(calls.length,4);assert(!calls.some(c=>c.error));
 const setup=data.rows.slice(data.rows.indexOf(calls[0])-2,data.rows.indexOf(calls[0]));
 assert.equal(setup[0].task,side==="official"?"ready":"launch");
 if(side==="pro")setup.push(data.rows.find((r,j)=>r.task==="close"&&j>data.rows.indexOf(calls[3])));
 const m=mem.filter(([t,b,s])=>t>=calls[0].start&&t<=calls[3].end+30&&b&&s);
 const sum=k=>calls.reduce((a,r)=>a+r[k],0);
 assert(m.length>0);
 trials.push({withSetup:sum("request")+sum("response")+setup.reduce((a,t)=>a+t.request+t.response,0),ms:sum("ms"),audit:calls[0].ms,split:sum("ms")-calls[0].ms,splitTokens:calls.slice(1).reduce((a,r)=>a+r.request+r.response,0),request:sum("request"),response:sum("response"),tokens:sum("request")+sum("response"),MiB:m.length?Math.max(...m.map(([,b,s])=>(b+s)/1048576)):null,samples:m.length,calls});
 }
 const summary=Object.fromEntries(["withSetup","ms","audit","split","splitTokens","tokens","MiB"].map(k=>[k,median(trials.map(t=>t[k]).filter(t=>t!==null))]));
 console.log(side,name,summary,trials.map(t=>t.samples));
 const g=JSON.parse(read(side+name+".json")),ref=JSON.parse(read("official"+name+".json"));
 const geo={},authored=JSON.parse(read("authored.json")),original=JSON.parse(read("officialfixture.json"));
 assert.deepEqual(g.Basis,ref.Basis);
 for(const key of ["Smile","Blink","Frown"]){
 assert.deepEqual(g[key],ref[key]);
 const l=g[key+"Left"],r=g[key+"Right"],b=g.Basis;
 let left=0,right=0,maxError=0,diff=0,wrongSide=0;
 for(let j=0;j<b.length;j+=3){
 const dist=(x,y)=>Math.hypot(...[0,1,2].map(d=>x[j+d]-y[j+d]));
 const dl=dist(l,b),dr=dist(r,b);
 if(dl>1e-6)left++;if(dr>1e-6)right++;
 const x=b[j]-(name==="fixture"?5593:0);
 const width=data.outputs[name+"-"+key].falloff??320;if(x>width&&dr>1e-6||x< -width&&dl>1e-6)wrongSide++;
 maxError=Math.max(maxError,Math.hypot(...[0,1,2].map(d=>l[j+d]+r[j+d]-b[j+d]-g[key][j+d])));
 diff=Math.max(diff,dist(l,ref[key+"Left"]),dist(r,ref[key+"Right"]));
 }
 let err2=0,norm2=0;
 for(const [suffix,control] of [["_L",l],["_R",r]]){
 const artist=authored[(key==="Blink"?"eye":"mouth")+key+suffix];
 for(let i=0;i<artist.length;i++){
 const target=artist[i]-original.Basis[i];
 err2+=(control[i]-b[i]-target)**2;norm2+=target**2;
 }}
 geo[key]={left,right,wrongSide,maxError,diff,relativeErrorPercent:100*Math.sqrt(err2/norm2)};
 }if(side==="pro"){
 for(const key of ["Smile","Blink","Frown"]){
 const v=geo[key];assert(v.left>0&&v.right>0&&v.wrongSide===0&&v.maxError<0.001);
 if(!adaptive&&name==="centered")assert.equal(v.diff,0);
 assert.equal(data.outputs[name+"-"+key].center,name==="fixture"?5593:0);
 }}
 console.log(geo);result[name]={summary,trials,geo};
}
}
writeFileSync(adaptive?"docs/facial-adaptive.json":"docs/facial-results.json",JSON.stringify(out,null,2)+"\n");

