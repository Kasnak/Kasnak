// Draws the motifs (mm, y down) and lets the real Kasnak engine stitch them.
import fs from 'node:fs';import { open } from './mcp.mjs';
const flat=(d,n=14)=>{const t=d.match(/[MLCQZ]|-?[\d.]+/g);let i=0,c,x=0,y=0,o=[];const N=()=>+t[i++];
 while(i<t.length){if(/[A-Z]/.test(t[i]))c=t[i++];if(c==='Z')continue;
  if(c==='M'||c==='L'){x=N();y=N();o.push([x,y]);if(c==='M')c='L'}
  else if(c==='C'){const[a,b,e,f,g,h]=[N(),N(),N(),N(),N(),N()];for(let k=1;k<=n;k++){const s=k/n,r=1-s;o.push([r*r*r*x+3*r*r*s*a+3*r*s*s*e+s*s*s*g,r*r*r*y+3*r*r*s*b+3*r*s*s*f+s*s*s*h])}x=g;y=h}
  else if(c==='Q'){const[a,b,g,h]=[N(),N(),N(),N()];for(let k=1;k<=n;k++){const s=k/n,r=1-s;o.push([r*r*x+2*r*s*a+s*s*g,r*r*y+2*r*s*b+s*s*h])}x=g;y=h}}
 return o.filter((p,k)=>!k||Math.hypot(p[0]-o[k-1][0],p[1]-o[k-1][1])>.05).map(p=>p.map(v=>+v.toFixed(3)))};
const mir=p=>p.map(([x,y])=>[-x,y]);const tr=(p,dx,dy,a=0,s=1)=>{const c=Math.cos(a),q=Math.sin(a);return p.map(([x,y])=>[+(dx+s*(x*c-y*q)).toFixed(3),+(dy+s*(x*q+y*c)).toFixed(3)])};
const circ=(x,y,r,n=56)=>Array.from({length:n},(_,k)=>[+(x+r*Math.cos(k/n*6.2832)).toFixed(3),+(y+r*Math.sin(k/n*6.2832)).toFixed(3)]);

const C={brass:'#e2c27a',brassd:'#b68a3e',brassk:'#c79b4b',wlight:'#d69a5c',wdark:'#8e5626',steel:'#c3cbd4',steeld:'#7b8691',edge:'#9e3214',cloth:'#fbf6ea',thread:'#0e7c86',satin:'#e4572e',sdeep:'#bf3e1a',nar:'#b8243a',deep:'#8a1a2e',gold:'#d3a23a',teal:'#0b6b74',sea:'#2a8f92',indigo:'#23407a',sky:'#4a6fb0',linen:'#f7f1e4',wood:'#b07a45',ink:'#1b1a17'};
const F=(pts,color,angle,spacing=.5,o={})=>({shape:'polygon',points:pts,color:C[color],stitch:'fill',params:{angle_deg:angle,spacing,...o}});
const S=(pts,color,width=2,o={})=>({shape:'line',points:pts,color:C[color],stitch:'satin',params:{width,spacing:.45,...o}});
const R=(pts,color,stitch='run',o={})=>({shape:'line',points:pts,color:C[color],stitch,params:o});
const K=(pts,color,o={})=>({shape:'polygon',points:pts,color:C[color],stitch:'contour',params:{spacing:.5,...o}});
const place=(parts,dx,dy,a=0,s=1)=>parts.map(p=>({...p,points:tr(p.points,dx,dy,a,s),params:{...p.params,...(p.params.angle_deg!==undefined?{angle_deg:p.params.angle_deg+a*57.3}:{}),...(p.params.width?{width:Math.max(1.1,p.params.width*s)}:{})}}));
const recol=(parts,m)=>parts.map(p=>{const n=Object.keys(C).find(k=>C[k]===p.color);return{...p,color:C[m[n]||n]}});
const lale=()=>{const l=flat('M0 14 C -13 13 -17 2 -14 -11 C -12 -20 -15 -28 -21 -35 C -10 -32 -4 -21 -3 -9 C -2 0 -1 8 0 14 Z'),c=flat('M0 14 C -8 3 -9 -15 0 -42 C 9 -15 8 3 0 14 Z');
 return{leaves:[F(flat('M4 66 C -10 58 -27 44 -31 8 C -15 22 1 42 4 66 Z'),'teal',22),F(flat('M4 60 C 7 42 18 30 31 17 C 31 38 20 54 4 60 Z'),'sea',-32),R(flat('M1 59 C -8 46 -18 32 -27 16'),'linen','backstitch'),R(flat('M8 55 C 13 43 20 33 28 24'),'linen','backstitch')],
 stem:[S(flat('M0 12 C 2 28 6 46 4 74'),'teal',2.4)],
 head:[F(l,'nar',-58),F(mir(l),'nar',58),F(c,'gold',90),R(flat('M0 5 C -3 -5 -3 -17 0 -30'),'nar','backstitch'),R(flat('M0 5 C 3 -5 3 -17 0 -30'),'nar','backstitch')]}};
const karanfil=()=>{const petal=(a,r,w)=>tr([[0,0],[-w*.5,-r*.45],[-w*.98,-r*.84],[-w*.72,-r*.83],[-w*.45,-r*.98],[-w*.2,-r*.89],[0,-r*1.04],[w*.2,-r*.89],[w*.45,-r*.98],[w*.72,-r*.83],[w*.98,-r*.84],[w*.5,-r*.45]],0,3,a);
 const head=[];for(const[k,a]of[-1.24,1.24,-.83,.83,-.42,.42,0].entries())head.push(F(petal(a,k===6?36:34-(k<2?3:0),8.3),k===2||k===3||k===6?'sky':'indigo',90+a*57.3));
 for(const a of[-1.04,-.63,-.21,.21,.63,1.04])head.push(R(tr([[0,-9],[0,-25]],0,3,a),'gold','bean'));
 head.push(F(flat('M-7 4 C -7 -4 7 -4 7 4 C 6 12 3 18 0 21 C -3 18 -6 12 -7 4 Z'),'gold',0));
 return{leaves:[F(flat('M2 68 C -6 55 -18 46 -33 43 C -27 56 -13 67 2 68 Z'),'teal',35),F(flat('M1 57 C 7 44 18 37 33 36 C 28 48 15 58 1 57 Z'),'sea',-30)],stem:[S(flat('M0 3 C -1 28 3 50 1 76'),'teal',2.4)],head}};
// the brand leaf, same curves as the logo mark (32-unit box): two halves stitched at opposed angles
export const LEAF={up:'M9.6 23.4 C 6 16.2 11.6 10.4 18 9.8 C 21 9.5 23.4 8.4 25.6 6.4 C 20.2 12.2 14.2 15.8 9.6 23.4 Z ',lo:'M9.6 23.4 C 14.2 15.8 20.2 12.2 25.6 6.4 C 23.6 9.4 23.3 11.8 22.4 14.8 C 20.6 21 16.2 24.6 9.6 23.4 Z ',stem:'M10.4 22.2 C 9 24.2 8 25.6 6.8 26.8'};
const brand=(k=4.4)=>{const f=(d,s=k)=>tr(flat(d),-16.2*s,-16.6*s,0,s);return[F(f(LEAF.up),'satin',-12),F(f(LEAF.lo),'sdeep',104),S(f(LEAF.stem),'sdeep',2.6),
 R(f('M10.2 22.5 C 14.5 15.9 20 12.3 24.3 7.8'),'linen','bean'),R(f('M12.2 19.4 C 11.2 17 11.3 14.6 12.4 12.6'),'linen','backstitch'),R(f('M15.4 15.6 C 14.9 14 15.2 12.6 16.2 11'),'linen','backstitch'),R(f('M13.6 17.7 C 15.4 19 17.2 19.4 19.2 19'),'linen','backstitch'),R(f('M17.4 14 C 18.8 14.9 20.2 15.1 21.7 14.7'),'linen','backstitch')]};
const M={};
{ // The whole logo as a stitch-out: cloth, hoop, screw, leaf, vein and thread. 64-unit icon box, hoop centre = origin, 1.5 mm a unit.
 const U=1.5,at=(cx,cy)=>p=>p.map(([x,y])=>[+((x-cx)*U).toFixed(3),+((y-cy)*U).toFixed(3)]);
 const ring=(r,band,color)=>({shape:'ring',x:0,y:0,width:+(2*(r+band/2)*U).toFixed(2),band:+(band*U).toFixed(2),rotation_deg:-90,color:C[color],stitch:'satin',params:{spacing:.42}});
 const dash=(pts,on,off,color,w)=>{const o=[];let d=0,cur=[pts[0]],ink=true;for(let i=1;i<pts.length;i++){let a=pts[i-1];const b=pts[i];let L=Math.hypot(b[0]-a[0],b[1]-a[1]);while(L>1e-6){const need=(ink?on:off)-d;if(L<need){d+=L;if(ink)cur.push(b);break}const t=need/L,c=[a[0]+(b[0]-a[0])*t,a[1]+(b[1]-a[1])*t];if(ink){cur.push(c);o.push(bar(cur,color,w))}ink=!ink;cur=[c];d=0;a=c;L=Math.hypot(b[0]-a[0],b[1]-a[1])}}if(ink&&cur.length>1&&d>on*.5)o.push(bar(cur,color,w));return o};
 const bar=(c,color,w)=>{const a=c[0],b=c[c.length-1],L=Math.hypot(b[0]-a[0],b[1]-a[1]),ux=(b[0]-a[0])/L,uy=(b[1]-a[1])/L,h=w/2,e=h*.55,p=(t,n)=>[+(a[0]+ux*t-uy*n).toFixed(3),+(a[1]+uy*t+ux*n).toFixed(3)];return F([p(-e,-h*.5),p(0,-h),p(L,-h),p(L+e,-h*.5),p(L+e,h*.5),p(L,h),p(0,h),p(-e,h*.5)],color,Math.atan2(uy,ux)*57.2958,.36)};
 const box=(q,x,y,w,h)=>q([[x,y],[x+w,y],[x+w,y+h],[x,y+h]]);
 const hoop=(main)=>[F(circ(0,0,22.9*U,72),'cloth',45,.46),ring(23,1.5,'wdark'),ring(25.3,3.5,'wood'),ring(main?27.3:27.2,1.5,'wlight')];
 { const q=at(32,34.75),k=p=>q(p.map(([x,y])=>[x/16,y/16]));
  const leaf=k(flat('M318 760 C 318 540 500 384 728 384 C 728 610 546 760 318 760 Z')),o=[...hoop(0)];
  o.push(F(box(q,28.4,3.9,2.8,6),'wdark',0,.42),F(box(q,32.8,3.9,2.8,6),'wdark',0,.42),S(q([[25.2,6.75],[38.8,6.75]]),'steel',3.6));
  o.push(F(leaf,'satin',-38,.45));
  const th=-38*Math.PI/180,dx=Math.cos(th),dy=Math.sin(th),nx=-dy,ny=dx;
  for(let c=-20;c<20;c+=2.25){const hit=[];for(let i=0;i<leaf.length;i++){const a=leaf[i],b=leaf[(i+1)%leaf.length],da=a[0]*nx+a[1]*ny-c,db=b[0]*nx+b[1]*ny-c;if(da*db<0){const t=da/(da-db),x=a[0]+(b[0]-a[0])*t,y=a[1]+(b[1]-a[1])*t;hit.push(x*dx+y*dy)}}hit.sort((m,n)=>m-n);if(hit.length===2&&hit[1]-hit[0]>4)o.push(S([hit[0]+.6,hit[1]-.6].map(t=>[+(nx*c+dx*t).toFixed(3),+(ny*c+dy*t).toFixed(3)]),'sdeep',.65,{pull_comp:0}))}
  o.push(S(leaf.slice(0,15),'edge',1.1),S(leaf.slice(14),'edge',1.1),...dash(k([[352,726],[690,420]]),38/16*U,24/16*U,'cloth',1.5),...dash(k(flat('M318 760 C 380 830 520 846 650 790')),46/16*U,28/16*U,'thread',2.3));
  M.logo_now=o;}
 { const q=at(32,34.6),lf=d=>q(flat(d).map(([x,y])=>[19.4+(x-9.6)*1.63,45.2+(y-23.4)*1.63])),arc=[];for(let a=141;a>=50;a-=2)arc.push([32+18.2*Math.cos(a*Math.PI/180),34.6+18.2*Math.sin(a*Math.PI/180)]);
  M.logo_new=[...hoop(1),F(box(q,27,3.2,3.6,8.6),'brassd',0,.42),F(box(q,33.4,3.2,3.6,8.6),'brassd',0,.42),S(q([[23.6,6.6],[40.6,6.6]]),'brass',3),F(box(q,40.2,3.6,3.8,6),'brassk',90,.42),
   F(lf(LEAF.up),'satin',-14,.45),F(lf(LEAF.lo),'sdeep',106,.45),...dash(lf('M10.4 22.2 C 14.6 15.8 19.4 12.6 24 8.1'),3.9,2.5,'cloth',1.5),...dash(q(arc),4.9,4.1,'thread',2.6)];}
 { const q=at(32,32),lf=d=>q(flat(d).map(([x,y])=>[x*1.9-1.2,y*1.9+3.6]));
  M.logo_small=[F(circ(0,0,25*U,72),'cloth',45,.46),ring(27.6,4.6,'wood'),F(lf(LEAF.up),'satin',-14,.45),F(lf(LEAF.lo),'sdeep',106,.45)];}
}
{const u=p=>p.map(([x,y])=>[+((x-32)*1.9).toFixed(3),+((y-34.6)*1.9).toFixed(3)]),lf=d=>u(flat(d).map(([x,y])=>[19.4+(x-9.6)*1.63,45.2+(y-23.4)*1.63]));
 const arc=[];for(let a=141;a>=52;a-=3)arc.push([32+18.2*Math.cos(a*Math.PI/180),34.6+18.2*Math.sin(a*Math.PI/180)]);
 M.icon=[F(lf(LEAF.up),'satin',-12,.45),F(lf(LEAF.lo),'sdeep',104,.45),R(u(arc),'teal','bean',{stitch_length:3.4}),R(lf('M10.2 22.5 C 14.5 15.9 20 12.3 23.8 8.3'),'linen','bean',{stitch_length:3.2})];}
{const l=lale(),c=karanfil();M.lale=[...l.leaves,...l.stem,...l.head];M.karanfil=[...c.leaves,...c.stem,...c.head];M.yaprak=brand();}
{const pearl=(x,y)=>[K(circ(x,y,10.5),'indigo'),F(circ(x+3.4,y-3.4,6.2),'gold',45)];
 const w=flat('M-27 4 C -20 -5 -12 -5 -5 1 C 2 7 10 7 17 1 C 21 -2 25 -3 29 -1 C 23 1 20 4 15 7 C 7 12 -3 12 -10 7 C -16 3 -21 2 -27 4 Z');
 M.cintemani=[...pearl(-24,13),...pearl(0,13),...pearl(-12,-9),F(tr(w,21,-3,-1.05),'nar',30),F(tr(w,34,3,-1.05),'nar',30)];}
{const pts=[];for(let x=-150;x<=150;x+=2)pts.push([x,+(6*Math.sin(x/16)).toFixed(2)]);const leaf=(x,y,a,s)=>tr(flat('M0 0 C -5.4 -5 -4.6 -13 1 -19 C 5 -13 5 -5 0 0 Z'),x,y,a,s);
 const o=[R(pts,'teal','stem',{})],lv=[];let k=0;for(let x=-143;x<=146;x+=14.2){const y=6*Math.sin(x/16),up=k%2?1:-1;lv.push([x,y,up,k++])}
 for(const[c,f]of[['teal',k=>k%3===1],['nar',k=>k%3===0],['gold',k=>k%3===2]])for(const[x,y,up,k]of lv)if(f(k))o.push(F(leaf(x,y,up<0?.5:Math.PI-.5,.56),c,up*38,.45));
 M.sarmasik=o;}
{ // Oya: needle-lace scallops
 const o=[];const arcs=(r,dy)=>{const p=[];for(let i=0;i<20;i++)for(let k=0;k<=12;k++){const t=Math.PI*(1-k/12);p.push([+(-142.5+i*15+r*Math.cos(t)).toFixed(2),+(dy+r*Math.sin(t)).toFixed(2)])}return p};
 o.push(S([[-150,0],[150,0]],'gold',1.6),R(arcs(7.5,1),'gold','bean'),R(arcs(4.2,1),'gold','run'));
 for(let i=0;i<20;i++)o.push(F(circ(-142.5+i*15,11,1.9,20),i%2?'gold':'gold',0,.45));M.oya=o;}
{ // Demet: the bouquet sewn in the hoop
 const l=lale(),c=karanfil(),cl=place([...c.leaves.slice(0,1),...c.stem],-15,-2,-.42,.52),cr=place([...c.leaves.slice(1),...c.stem],15,-2,.42,.52);
 const L=place(l.leaves,0,-4,0,.66);
 M.demet=[...L,...cl,...cr,...place(l.stem,0,-4,0,.66),...place(c.head,-15,-2,-.42,.52),...place(c.head,15,-2,.42,.52),...place(l.head,0,-6,0,.74),
  F(flat('M2 30 C -8 25 -17 26 -18 33 C -17 39 -8 38 2 33 Z'),'nar',60),F(flat('M2 30 C 12 25 21 26 22 33 C 21 39 12 38 2 33 Z'),'nar',-60),F(circ(2,31.6,3.2,24),'deep',0)];}
{const rect=(x,y,w,h)=>[[x-w/2,y-h/2],[x+w/2,y-h/2],[x+w/2,y+h/2],[x-w/2,y+h/2]];
 M.skein=[-13.2,-6.6,0,6.6,13.2].map(x=>S([[x,-15],[x,15]],'nar',6.7,{spacing:.42}));
 M.s_satin=[S(flat('M-9 3 C -4 -5 3 6 9 -3'),'nar',4)];M.s_tatami=[F(rect(0,0,18,9),'nar',20,.5)];M.s_running=[R(flat('M-9 3 C -4 -6 3 7 9 -3'),'nar','run',{})];M.s_bean=[R(flat('M-9 3 C -4 -6 3 7 9 -3'),'nar','bean',{})];M.s_contour=[K(flat('M-9 0 C -9 -7 9 -7 9 0 C 9 7 -9 7 -9 0 Z'),'nar')];}
const only=process.argv[2];const k=await open();
for(const[n,parts]of Object.entries(M)){if(only&&only!==n)continue;
 await k.call('new_design',{name:n});await k.call('set_design_settings',{sew_as_listed:true,...(n.startsWith('logo')?{travel_threshold:0,trim_threshold:0.5}:{})});
 for(const p of parts){try{await k.call('add_shape',{...p,terse:true})}catch(e){console.log(n,p.stitch,e.message.slice(0,200))}}
 await k.call('export_design',{format:'exp',path:process.cwd().replace(/\\/g,'/')+`/${n}.exp`,overwrite:true});
 const r=await k.call('render_preview',{size_px:768});fs.writeFileSync(n+'.png',Buffer.from(r.image,'base64'));
 fs.writeFileSync(n+".colors.json",JSON.stringify(parts.map(p=>p.color).filter((c,i,a)=>c!==a[i-1])));
 console.log(n,(await k.call('get_stats')).text.slice(0,160).replace(/\s+/g,' '));
}
k.close();
