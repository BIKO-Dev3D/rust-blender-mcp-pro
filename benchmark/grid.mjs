// Validation fixtures only. No competitive strategies are generated here.
export const fixture = `import bpy
for i in range(100):
    name = 'Bench_%03d' % i
    m = bpy.data.meshes.new(name)
    m.from_pydata([(x,y,z) for z in (-.5,.5) for y in (-.5,.5) for x in (-.5,.5)], [], [(0,2,3,1),(4,5,7,6),(0,1,5,4),(2,6,7,3),(0,4,6,2),(1,3,7,5)])
    o = bpy.data.objects.new(name, m)
    bpy.context.scene.collection.objects.link(o)
    o.location = (2*(i%10), 2*(i//10), 0)
`;
export const controls = {
  valid: '',
  misplaced: "bpy.data.objects['Bench_037'].location.x += 1",
  shared: "bpy.data.objects['Bench_072'].data = bpy.data.objects['Bench_071'].data"
};

// Read Blender data independently of the creating code. Verify geometry in JS.
export const probe = `import bpy, json
d = bpy.data
c = bpy.context
s = c.scene
def matrix(o):
    return [v for row in o.matrix_world for v in row]
def mesh(m):
    return [[list(v.co) for v in m.vertices],[list(p.vertices) for p in m.polygons],len(m.edges)]
def state(o):
    return [o.name,o.type,o.data.name if o.data else None,matrix(o),sorted(a.name for a in o.users_collection),o.select_get(),len(o.modifiers),o.hide_render,o.hide_viewport]
def bench(o):
    return o.name.startswith('Bench_')
base = [s.name, s.frame_current, c.mode, c.view_layer.objects.active.name if c.view_layer.objects.active else None, sorted(o.name for o in c.selected_objects), sorted(state(o) for o in d.objects if not bench(o)), sorted(o.name for o in s.objects if not bench(o)), sorted([m.name,mesh(m)] for m in d.meshes if not bench(m)), sorted(a.name for a in d.collections), sorted(a.name for a in d.materials),list(s.cursor.location),s.camera.name if s.camera else None]
rows = [[state(o),mesh(o.data) if o.type=='MESH' else None,list(o.dimensions),list(o.scale),o.name in s.objects] for o in d.objects if bench(o)]
print(json.dumps([base,rows,sorted(m.name for m in d.meshes if bench(m)),s.collection.name],separators=(',',':')))`;

export const tolerance = 1e-5;
const near = (a,b) => a.length===b.length && b.every((v,i)=>Number.isFinite(a[i]) && Math.abs(a[i]-v)<=tolerance);
const same = (a,b) => JSON.stringify(a)===JSON.stringify(b);
function cube([verts,faces,edges]){
  if(verts.length!==8 || edges!==12 || faces.length!==6) return false;
  const corners=verts.map(v=>v.map(Math.sign));
  if(new Set(corners.map(String)).size!==8 || !verts.every(v=>near(v.map(Math.abs),[.5,.5,.5]))) return false;
  const planes=new Set();
  for(const f of faces){
    if(f.length!==4 || new Set(f).size!==4 || f.some(i=>!corners[i])) return false;
    const points=f.map(i=>corners[i]);
    const axis=[0,1,2].find(k=>points.every(p=>p[k]===points[0][k]));
    if(axis===undefined || points.some((p,i)=>p.filter((x,k)=>x!==points[(i+1)%4][k]).length!==1)) return false;
    planes.add([axis,points[0][axis]].join());
  }
  return planes.size===6;
}
export function check([base,rows,meshes,root],baseline){
  const issues=[];
  if(!same(base,baseline[0]) || root!==baseline[3]) issues.push('baseline');
  const objects=new Map(rows.map(r=>[r[0][0],r]));
  const distinct=new Set(rows.map(r=>r[0][2])).size;
  if(rows.length!==100 || meshes.length!==100) issues.push('counts');
  if(distinct!==100) issues.push('shared');
  for(let i=0;i<100;i++){
    const name='Bench_'+String(i).padStart(3,'0'), row=objects.get(name);
    if(!row){issues.push('missing '+name);continue}
    const [[,type,,world,collections,selected,mods,renderHidden,hidden],geometry,dims,scale,member]=row;
    if(type!=='MESH'||!member||!(same(collections,[root])||same(collections,['Collection']))||selected||mods||renderHidden||hidden) issues.push('state '+name);
    if(!near(world,[1,0,0,2*(i%10),0,1,0,2*Math.floor(i/10),0,0,1,0,0,0,0,1])||!near(scale,[1,1,1])) issues.push('transform '+name);
    if(!geometry||!cube(geometry)||!near(dims,[1,1,1])) issues.push('geometry '+name);
  }
  return {objects:rows.length,distinct,issues};
}
