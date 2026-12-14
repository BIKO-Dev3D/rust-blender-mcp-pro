import {readFileSync,writeFileSync} from 'node:fs'
const root=new URL('../docs/',import.meta.url)
const white='#f5f8ff',cyan='#57e8e1',orange='#ff9760',muted='#a9bbd2'
const t=(x,y,s,size=22,c=white,w=500,a='start')=>'<text x="'+x+'" y="'+y+'" font-size="'+size+'" fill="'+c+'" font-weight="'+w+'" text-anchor="'+a+'">'+s+'</text>'
const box=(x,y,w,h,c,r=14)=>'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'" rx="'+r+'" fill="'+c+'"/>'
const line=(d,c,w=2)=>'<path d="'+d+'" stroke="'+c+'" stroke-width="'+w+'" fill="none" stroke-linecap="round" stroke-linejoin="round"/>'
function save(name,h,title,body){
  const svg='<svg xmlns="http://www.w3.org/2000/svg" width="1120" height="'+h+'" viewBox="0 0 1120 '+h+'" font-family="Arial, Helvetica, sans-serif"><title>'+title+'</title>\n'+body.join('\n')+'\n</svg>\n'
  writeFileSync(new URL('brand/'+name+'.svg',root),svg)
}
// Sweep a triangulated tube along a trefoil and draw faces from back to front.
const {sin,cos,hypot,PI}=Math
const center=u=>[sin(u)+2*sin(2*u),cos(u)-2*cos(2*u),-sin(3*u)]
const sub=(a,b)=>a.map((v,i)=>v-b[i])
const cross=([x,y,z],[a,b,c])=>[y*c-z*b,z*a-x*c,x*b-y*a]
const unit=v=>v.map(x=>x/hypot(...v))
const rows=108,cols=16
function point(i,j){
  const u=i*2*PI/rows,v=j*2*PI/cols
  const p=center(u),dir=unit(sub(center(u+.001),center(u-.001)))
  const n=unit(cross(dir,[0,0,1])),b=cross(n,dir)
  const [x,y,z]=p.map((a,k)=>a+.6*(cos(v)*n[k]+sin(v)*b[k]))
  return [895+54*(x*.966-y*.259),196-54*(x*.259+y*.966),z*54]
}
const faces=[]
for(let i=0;i<rows;i++)for(let j=0;j<cols;j++){
 const a=point(i,j),b=point(i+1,j),c=point(i+1,j+1),d=point(i,j+1)
 for(const f of [[a,b,c],[a,c,d]]){
  const [x,y,z]=unit(cross(sub(f[1],f[0]),sub(f[2],f[0])))
  if(z<0)continue
  const depth=f.reduce((s,p)=>s+p[2],0)/3
  const light=Math.max(.12,.42-.27*x-.35*y+.21*z+.002*depth)
  const rgb=(i<rows/3?[255,130,62]:[58,220,238]).map(k=>Math.min(255,Math.round(k*light+Math.max(0,light-.91)*350)))
  const path=f.map(p=>p.slice(0,2).map(q=>q.toFixed(1)).join(',')).join(' ')
  faces.push([depth,'<polygon points="'+path+'" fill="rgb('+rgb.join(',')+')" stroke="#091523" stroke-opacity=".62" stroke-width=".8"/>'])
 }
}
const hero=['<defs><radialGradient id="sky" cx="80%" cy="50%" r="74%"><stop stop-color="#153853"/><stop offset="1" stop-color="#091322"/></radialGradient><pattern id="grid" width="32" height="32" patternUnits="userSpaceOnUse"><path d="M32 0H0V32" stroke="#77c2ff" stroke-opacity=".11" fill="none"/></pattern></defs>',
 box(0,0,1120,420,'url(#sky)',22),box(640,0,480,420,'url(#grid)',22),
 line('M48 54h40',orange,5),t(103,60,'BLENDER AUTOMATION    /    OPEN SOURCE',18,muted,700),
 t(44,154,'Rust Blender',78,white,700),t(44,232,'MCP',78,white,700),t(243,232,'Pro',78,cyan,700),
 t(48,290,'Inspect scenes. Build rigs. Check motion.',27,white),
 ...faces.sort((a,b)=>a[0]-b[0]).map(f=>f[1])]
let x=48
for(const [label,width,col] of [['v0.6.0',103,cyan],['28 TOOLS',132,white],['APACHE 2.0',158,white],['EXPERIMENTAL',193,orange]]){
 hero.push(box(x,335,width,43,'#192b41',9),t(x+width/2,363,label,18,col,700,'middle'));x+=width+10
}
save('hero',420,'Rust Blender MCP Pro · 28 tools',hero)
const tiles=[]
const people=[['AO','Abdellah','Project lead',orange],['>_','Codex','AI lead',cyan],['01','Character','AI specialist',cyan],['02','Motion','AI specialist',cyan],['03','Dynamics','AI specialist',cyan],['EL','EL4CTEO','Upstream',orange]]
people.forEach(([icon,name,role,c],i)=>{
 const x=94+i*186
 tiles.push(box(x-88,3,176,168,'#101e31'),'<circle cx="'+x+'" cy="50" r="31" stroke="'+c+'" stroke-width="2" fill="#192e45"/>',t(x,58,icon,23,c,700,'middle'),t(x,112,name,24,white,700,'middle'),t(x,144,role,19,muted,500,'middle'))
})
save('team',174,'Project and upstream credits',tiles)
const {pro,official}=JSON.parse(readFileSync(new URL('pro-results.json',root)))
const pct=k=>((1-pro[k]/official[k])*100).toFixed(1)+'%'
const stats=[box(0,0,1120,210,'#0c1829'),t(36,43,'CAMERA-HEAVY SUITE    /    PRO VS BLENDER AUTHORS MCP',19,muted,700)]
;[[pct('taskTokens'),'fewer payload tokens'],[pct('sumTaskMs'),'less total call time'],[pro.valid+' / '+pro.calls,'Pro checks passed']].forEach(([n,l],i)=>{
 const x=36+i*365
 if(i) stats.push(line('M'+(x-28)+' 70v106','#293d55'))
 stats.push(t(x,127,n,58,i===2?orange:cyan,700),t(x,171,l,24))
})
save('stats',210,'Historical comparison of measured MCP traffic and calls',stats)
const arch=[box(0,0,1120,316,'#0c1829'),t(34,43,'REQUEST PATH    /    RUST MCP SERVER AND BRIDGE',19,muted,700)]
for(const [x,y,w,label,detail,color] of [[28,136,188,'AI client','Tool request',white],[256,136,198,'Rust MCP','Policy + routing',cyan],[502,68,337,'Dedicated tools','Rust checks + PyO3',cyan],[502,204,337,'exec','Python script + bpy',orange],[887,136,205,'Blender','Scene + render',white]]){
 arch.push(box(x,y,w,88,'#192c43'),t(x+w/2,y+36,label,24,color,700,'middle'),t(x+w/2,y+66,detail,19,muted,500,'middle'))
}
arch.push(line('M216 180h38m-9 -7 9 7-9 7M454 180h24v-68h22m-8 -7 8 7-8 7M478 180v68h22m-8 -7 8 7-8 7M839 112h22v68h24m-9 -7 9 7-9 7M839 248h22v-68',muted,2.5))
save('architecture',316,'Dedicated operations and Python execution inside the Rust bridge',arch)
