function createMemoryScene(canvas) {
  const g = canvas.getContext('2d');
  const ink = '#edf2f1', copper = '#e29a6d';
  let seed = 1023;
  const random = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  const ease = x => (x = Math.max(0, Math.min(x, 1)), x*x*(3-2*x));
  const mix = (x,y,t) => x + (y-x)*t;

  // Sample an offscreen type outline so the same particles form the final word.
  const mask = document.createElement('canvas');
  mask.width = 800; mask.height = 250;
  const ctx = mask.getContext('2d');
  ctx.font = 'bold 220px Georgia, serif';
  ctx.textAlign = 'center';
  ctx.fillText('Plutos',400,200);
  const pixels = ctx.getImageData(0,0,800,250).data;
  const points = [];
  for(let y=0; y<250; y+=3) for(let x=0; x<800; x+=3) {
    if (pixels[(y*800+x)*4+3] < 100) continue;
    const z = random()*2-1, a = random()*Math.PI*2;
    const ring = Math.sqrt(1-z*z);
    points.push({x:(x-400)/600, y:(y-126)/600, z, phase:random(),
      rx:ring*Math.sin(a), rz:ring*Math.cos(a)});
  }
  const step=(v,a,b)=>ease((v-a)/(b-a));
  const blend=(a,b,u)=>'rgb('+a.map((n,i)=>Math.round(mix(n,b[i],u))).join(',')+')';
  const faces=[
    [[-1,-.61],[1.15,-.36],[-.45,.04]],
    [[-.45,.04],[1.15,-.36],[-.3,.7]],
    [[-.3,.7],[-.13,.26],[1.15,-.36]],
    [[-.63,.38],[1.15,-.36],[.18,.62]]
  ];
  const white=[[247,249,248],[117,136,153],[55,73,89],[199,216,225]];
  const amber=[[255,187,98],[203,77,19],[130,49,15],[255,130,45]];
  function plane(x,y,r,angle,heat,opacity){
    g.save();g.translate(x,y);g.rotate(angle);g.scale(r,r);g.globalAlpha=opacity;
    faces.forEach((tri,i)=>{
      g.beginPath();
      for(const pt of tri)g.lineTo(...pt);
      g.closePath();
      const grad=g.createLinearGradient(-1,.1,1.1,-.4);
      grad.addColorStop(0,blend(white[i],amber[i],heat));
      grad.addColorStop(1,blend(white[i].map(n=>n*.76),amber[i].map(n=>n*.8),heat));
      g.fillStyle=grad;g.fill();
      g.lineWidth=.009;g.strokeStyle='rgba(255,255,255,.42)';g.stroke();
    });
    g.restore();
  }
  function orbits(x,y,r,opacity,t){
    if(opacity<=0)return;
    g.save();g.translate(x,y);g.globalAlpha=opacity;
    for(const sign of [-1,1]){
      g.save();g.rotate(sign*.3);
      g.beginPath();g.ellipse(0,0,r*1.68,r*.44,0,0,Math.PI*2);
      g.strokeStyle='#65717c';g.stroke();
      g.beginPath();const a=sign*(t*3+.35);
      g.arc(r*1.68*Math.cos(a),r*.44*Math.sin(a),3,0,Math.PI*2);
      g.fillStyle=copper;g.fill();g.restore();
    }
    g.restore();
  }
  const flight = createFlightScene(g, plane);
  const extensionScene = createExtensionScene(g, plane);
  return function draw(position,w,h){
    const progress = position>13 ? 13+Math.max(0,position-18) : position;
    if(position>13 && position<19){
      g.clearRect(0,0,w,h);
      const enter=step(position,13,13.85);
      if(enter<1) flight(13,w,h,1-enter);
      extensionScene(position,w,h,enter*(1-step(position,18,18.86)));
      if(position<=18) return;
    }
    const t = progress>13 ? progress-7 : Math.min(progress,6);
    const interlude = position<=13 ? step(progress,6,6.75) : 0;
    if(interlude===1){
      g.clearRect(0,0,w,h);
      flight(progress,w,h,1);
      return;
    }
    if(position<=13 || position>=19) g.clearRect(0,0,w,h);
    g.save();
    if(progress>6 && progress<7) g.translate(w*interlude,-h*interlude*.42);

    const mobile=w<700, cx=w/2, cy=h*(mobile ? .405:.42);
    const radius=Math.min(w*.252,h*.245);
    const spread=Math.min(w*.242,h*.54);
    const r=Math.min(spread*.57,h*.155);
    const split=step(t,0,1), send=step(t,3,4), receive=step(t,4,5);
    const launch=step(t,5,6), end=step(t,6,7);
    const leftHeat=step(t,1.1,2), rightHeat=step(t,4.53,5);
    const missed=step(t,2,2.94)*(1-step(t,3,3.9));
    const xA=cx-spread*(1-launch*.65)+end*w*.99;
    const xB=cx+spread*(1-launch*.22)+end*w*.96;
    const offset=mobile?h*.07:0;
    const yA=cy-offset-missed*r*.38+launch*r*.73-end*h*.38;
    const yB=cy+offset+missed*r*.32-launch*r*.77-end*h*.5;
    const wordSize=Math.min(w*.86,h*1.2,1100);
    const rotation=t*2.5, sn=Math.sin(rotation),cs=Math.cos(rotation);
    const heat=step(t,2.9,3.95);
    const hot=blend([237,242,241],[255,145,63],heat);
    const cloud=send*(1-receive);
    const stars=[];
    // A broken path between the two copies closes as the memory forms.
    if(missed>0){
      const pace=step(t,2,2.88);
      g.save();
      g.globalAlpha=missed;
      g.setLineDash([3,6]);g.lineDashOffset=-t*50;
      for(const side of [0,1]){
        const x=side?xB:xA, y=side?yB:yA;
        const edge=side?cx+13:cx-13;
        g.strokeStyle=side?'#a1b6c3':'#ff994e';
        g.lineWidth=1.6;
        g.beginPath();g.moveTo(x,y);
        g.bezierCurveTo(x,cy,edge,y,edge,cy);
        g.stroke();
      }
      g.fillStyle='#ff994e';g.beginPath();
      g.arc(mix(xA,cx-13,pace),mix(yA,cy,pace),4,0,2*Math.PI);g.fill();
      g.restore();
    }
    // Split the opening globe, carry the change between agents, then form the wordmark.
    for(let i=0;i<points.length;i++){
      const p=points[i];
      const depth=p.rz*cs-p.rx*sn, dx=p.rx*cs+p.rz*sn;
      const side=i%2;
      const separate=step(t,p.phase*.24,.95);
      const size=1.05+.47*depth;
      const path=step(t,3+p.phase*.35,4.75+p.phase*.25);
      const arc=Math.sin(path*Math.PI);
      const near=step(t,2.95,3.55)*(1-step(t,4.55,5.13));
      const merge=step(t,6+p.phase*.32,6.98);
      const sx=mix(cx+dx*radius,(side?xB:xA)+dx*r*1.37,separate);
      const sy=mix(cy+p.z*radius,(side?yB:yA)+p.z*r*1.37,separate);
      const x=mix(mix(sx,mix(xA,xB,path)+dx*radius*(.11+cloud*.47),near),cx+p.x*wordSize,merge);
      const y=mix(mix(sy,mix(yA,yB,path)-arc*radius*(1-cloud)*.58+p.z*radius*(.1+cloud*.48),near),cy+p.y*wordSize,merge);
      const fade=mix(1,.22,separate)+near*.78;
      const dot=mix(size,Math.max(1.22,wordSize/225),merge);
      g.globalAlpha=mix((.6+.4*depth)*fade,.98,merge)*(progress>13 ? step(progress,13,13.45) : 1);
      g.fillStyle=side&&!rightHeat&&t<3?ink:(!side&&leftHeat&&t<3?'#ff994e':hot);
      g.fillRect(x-dot/2,y-dot/2,dot,dot);
      if(i%49===0 && depth>0)stars.push([x,y]);
    }
    if(split<1){
      g.strokeStyle='#a9c2ce';
      stars.forEach(([x,y],i)=>{
        for(let k=0;k<i;k++){
          const [X,Y]=stars[k],dist=Math.hypot(x-X,y-Y)/radius;
          if(dist>.68)continue;
          g.globalAlpha=(1-split)*(.45-.64*dist);
          g.beginPath();g.moveTo(x,y);g.lineTo(X,Y);g.stroke();
        }
      });
    }
    g.globalAlpha=1;
    orbits(cx,cy,radius,1-split,t);
    orbits(cx,cy,radius*.58,cloud,t);
    if(split>0 && end<1 && progress<=7){
      const show=split*(1-end);
      const labels=show*(1-launch);
      // Leave a curved flight trail behind both copies as they move into formation.
      for(const [x,y,side] of [[xA,yA,0],[xB,yB,1]]){
        const orange=side?rightHeat:leftHeat;
        g.save();g.globalAlpha=show*(1-cloud)*(.25+.55*launch);
        g.strokeStyle=orange?'#ff954e':'#bdc7cc';g.setLineDash([4,7]);
        g.lineDashOffset=-t*48;g.beginPath();g.moveTo(x-r*.52,y+r*.18);
        g.bezierCurveTo(x-r*1.9,y+r*.92,x-r*2.25,y-r*1.1,x-r*3.3,y+r*.45);
        g.stroke();g.restore();
        plane(x,y,r*split*(1-.26*cloud),-.32*(1-split)+.13*Math.sin(t*3+side*2)-.25*launch+missed*(side ? .48:-.28),orange,show);
        g.globalAlpha=labels;g.fillStyle=orange?'#ffac71':ink;
        g.font=(mobile?12:15)+'px JetBrains,monospace';g.textAlign='center';
        g.fillText(side?'Cursor':'Codex',x,y+r*1.29+16);
        g.globalAlpha=1;
      }
    }
    g.restore();
    if(interlude>0) flight(progress,w,h,interlude);
  };
}
