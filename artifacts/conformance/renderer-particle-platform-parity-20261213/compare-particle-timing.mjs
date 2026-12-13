import { readFileSync } from 'node:fs';
function events(file) { return readFileSync(file, 'utf8').trim().split(/\r?\n/).map(JSON.parse).filter(x => x.operation === 'ParticleEvaluation'); }
const [windowsFile = 'target/arrow-browser-parity-20261213-timeline-advance/trace-windows-release.jsonl', linuxFile = 'target/arrow-browser-parity-20261213-timeline-advance/trace-linux-release.jsonl'] = process.argv.slice(2);
const win = events(windowsFile);
const linux = events(linuxFile);
const key = x => `${x.data.handle}:${x.data.particle.join(':')}`;
const lm = new Map(linux.map(x => [key(x), x]));
const scalar = ['spawn_time','lifetime','age','progress'];
const stages = ['effect_corners','local_corners','final_corners','pixels'];
const stats = Object.fromEntries([...scalar,...stages].map(k=>[k,{different:0,maxAbs:0}]));
const propertyStats = Object.fromEntries(['x','y','width','height','rotation','alpha'].map(k=>[k,{different:0,maxAbs:0}]));
let maxFinalF64=0, finalF32Different=0, first;
for (const w of win) {
 const l=lm.get(key(w)); if(!l) continue;
 for(const k of scalar){const d=Math.abs(w.data[k]-l.data[k]); if(d) stats[k].different++; stats[k].maxAbs=Math.max(stats[k].maxAbs,d);}
 for(const k of Object.keys(propertyStats)){const d=Math.abs(w.data.properties[k]-l.data.properties[k]); if(d) propertyStats[k].different++; propertyStats[k].maxAbs=Math.max(propertyStats[k].maxAbs,d);}
 for(const k of stages){const a=w.data[k].flat(),b=l.data[k].flat(); for(let i=0;i<a.length;i++){const d=Math.abs(a[i]-b[i]); if(d)stats[k].different++; stats[k].maxAbs=Math.max(stats[k].maxAbs,d); if(k==='final_corners'){maxFinalF64=Math.max(maxFinalF64,d);const x=Buffer.alloc(4),y=Buffer.alloc(4);x.writeFloatLE(a[i]);y.writeFloatLE(b[i]);if(x.readUInt32LE()!==y.readUInt32LE())finalF32Different++;}}}
 if(!first && scalar.some(k=>w.data[k]!==l.data[k]) || !first && Object.keys(propertyStats).some(k=>w.data.properties[k]!==l.data.properties[k])) first={key:key(w),windows:{spawn_time:w.data.spawn_time,lifetime:w.data.lifetime,age:w.data.age,progress:w.data.progress,properties:w.data.properties},linux:{spawn_time:l.data.spawn_time,lifetime:l.data.lifetime,age:l.data.age,progress:l.data.progress,properties:l.data.properties}};
}
console.log(JSON.stringify({windowsFile,linuxFile,windowsEvents:win.length,linuxEvents:linux.length,scalarStats:stats,propertyStats,finalCornerMaxF64Delta:maxFinalF64,finalCornerF32DifferentComponents:finalF32Different,firstTimingOrPropertyDifference:first},null,2));
