import { readFileSync, writeFileSync } from 'node:fs'
import assert from 'node:assert/strict'
const file = path => new URL('../' + path, import.meta.url)
const data = path => JSON.parse(readFileSync(file(path), 'utf8'))
const {official, rust, pro} = data('docs/pro-results.json')
const servers = [official, rust, pro]
assert(servers.every(s => s.calls === 522 && s.valid === s.calls))
const trials = data('results/01-grid100-run01/metrics.json')
const groups = ['A','B','C'].map(id => trials.filter(t => t.method === id && /^round[1-5]$/.test(t.phase)))
assert(groups.every(g => g.length === 5 && g.every(t => t.success && t.reset)))
const median = fn => groups.map(g => g.map(fn).sort((a,b) => a-b)[2])
const white = '#f3f7ff', muted = '#b2c2d7', mint = '#52e4bf', orange = '#ffae76', blue = '#89b6ff'
const text = (x,y,label,size=20,color=white,weight=500,anchor='start') =>
  '<text x="'+x+'" y="'+y+'" font-size="'+size+'" fill="'+color+'" font-weight="'+weight+'" text-anchor="'+anchor+'">'+label+'</text>'
function chart(name, title, caption, labels, colors, panels, footer) {
  const height = 166 + panels.length*177
  const svg = ['<svg xmlns="http://www.w3.org/2000/svg" width="1040" height="'+height+'" viewBox="0 0 1040 '+height+'" font-family="Arial, Helvetica, sans-serif" role="img">',
    '<title>'+title+'</title><desc>'+caption+'. '+footer+'</desc>',
    '<rect width="1040" height="'+height+'" rx="22" fill="#0d1726"/>',
    '<path d="M36 31h30" stroke="'+mint+'" stroke-width="5"/>',
    text(80,37,'RUST BLENDER MCP PRO     /     '+caption,16,mint,700),
    text(34,84,title,36,white,700), text(1004,81,'Lower is better',18,muted,500,'end')]
  panels.forEach(([heading,values,unit],i) => {
    const y = 110 + i*177
    svg.push('<rect x="20" y="'+y+'" width="1000" height="166" fill="#152337" rx="14"/>',text(38,y+34,heading,22,white,700))
    values.forEach((v,j) => {
      assert(Number.isFinite(v) && v>0)
      const cy = y+63+j*37, width = 574*v/Math.max(...values)
      const value = unit ? v.toFixed(2)+' '+unit : v.toLocaleString('en-US')
      svg.push(text(38,cy+7,labels[j],20,muted),
        '<rect x="273" y="'+(cy-8)+'" width="574" height="16" rx="4" fill="#293b52"/>',
        '<rect x="273" y="'+(cy-8)+'" width="'+width.toFixed(3)+'" height="16" rx="3" fill="'+colors[j]+'"/>',
        text(997,cy+7,value,21,colors[j],700,'end'))
    })
  })
  svg.push(text(36,height-23,footer,17,muted),'</svg>')
  writeFileSync(file('docs/'+name+'.svg'),svg.join('\n')+'\n')
}
chart('server-comparison','Camera-heavy workload','01     /     522 SCORED CALLS PER SERVER',
  ['Blender Authors MCP','Rust extended','Rust Pro'],[blue,orange,mint],[
    ['Serialized payload tokens · requests and full replies', servers.map(s=>s.taskTokens)],
    ['Total time across scored calls', servers.map(s=>s.sumTaskMs/1000),'s'],
    ['Peak observed working set · Blender and server', servers.map(s=>s.peakMiB),'MiB']
  ],'13 Dec 2026    /    Windows · Blender 5.3 RC    /    Reply detail varied. Payload counts exclude model context.')
chart('cube-comparison','100 independently editable cubes','02     /     MCP PRO 0.6.0',
  ['Dedicated batch','Python via exec','AI choice · Python'],[mint,orange,blue],[
    ['Median workload call',median(t=>t.ms),'ms'],
    ['Median time through verification',median(t=>t.throughCheckMs),'ms'],
    ['Median workload payload tokens',median(t=>t.requestTokens+t.replyTokens)]
  ],'14 Dec 2026    /    Five replays per method    /    All 15 replays passed. The mesh creation strategies differed.')
