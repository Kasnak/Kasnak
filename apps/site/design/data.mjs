// Writes src/machines.json (from `kasnak list machines > machines.txt`) and src/sew.json (from src/sew/*.exp
// and the *.colors.json that motifs.mjs leaves in the working folder).
import {readExp} from '../src/exp.ts';
import fs from 'node:fs';const S=decodeURIComponent(new URL('../src/',import.meta.url).pathname).replace(/^\/(?=[A-Z]:)/,'');
// machines: brand -> [model, formats, largest hoop that comes with it]
const out=[];let brand='';for(const l of fs.readFileSync('machines.txt','utf8').split(/\r?\n/)){if(/^[A-Z]/.test(l)){brand=l.trim();continue}
 let m=l.match(/^  (\S+)\s+(.+?) — formats: ([^;]+);/);if(m){if(brand!=='Generic')out.push([brand,m[2].replace(/ \((home|commercial|industrial|semi-pro|[a-z-]+)\)$/,''),m[3].toUpperCase().split(', ').join(' '),'',0]);continue}
 m=l.match(/(\d+) × (\d+) mm(.*)$/);if(m&&out.length&&brand!=='Generic'&&!/sold separately/.test(m[3])){const r=out.at(-1),a=m[1]*m[2];if(a>r[4]){r[4]=a;r[3]=`${m[1]} × ${m[2]}`}}}
fs.writeFileSync(S+'machines.json',JSON.stringify(out.map(r=>r.slice(0,4))).replace(/\],\[/g,'],\n['));
console.log(out.length,new Set(out.map(r=>r[0])).size,out.slice(0,3),out.filter(r=>!r[3]).length,'without hoop');
// sewing manifest: size, stitch count and one colour per block
const col=n=>JSON.parse(fs.readFileSync(n+'.colors.json'));
const man={};for(const f of fs.readdirSync(S+'sew').filter(f=>f.endsWith('.exp')).sort()){const n=f.slice(0,-4),d=readExp(new Uint8Array(fs.readFileSync(S+'sew/'+f)));
 const blocks=d.st.at(-1)+1;const c=n==='word'?['#e4572e']:n==='name'?['#b8243a']:n==='nar'?['#b8243a','#f3dba6','#2a8f92','#0b6b74']:col(n);
 if(c.length!==blocks)throw new Error(n+' '+c.length+' colours for '+blocks+' blocks');
 man[n]={n:d.st.length/5,d:d.drops,x:+d.x0.toFixed(1),y:+d.y0.toFixed(1),w:+d.w.toFixed(1),h:+d.h.toFixed(1),c}}
fs.writeFileSync(S+'sew.json',JSON.stringify(man,null,0).replace(/\},"/g,'},\n"'));console.log(Object.entries(man).map(([k,v])=>k+':'+v.n).join(' '));
