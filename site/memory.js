// Three views of the same points. No network, telemetry or rendering library.
(() => {
  const canvas = document.querySelector('#memory');
  const g = canvas.getContext('2d');
  const pause = document.querySelector('#pause');
  const chapters = [...document.querySelectorAll('[data-act]')];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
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
    points.push({x:(x-400)/600, y:(y-126)/600, z, a, ring:Math.sqrt(1-z*z),
      phase:random(), group:points.length%3});
  }
  const labels = [['DECISION','api.port = 9443'],['CODE','connect()'],['SESSION','test sync()']];
  let w,h,visible=true,paused=reduced.matches,time=paused?12:0,frame,last=0,act=-1;
  function draw() {
    const phone = w<680, cx=w/2, cy=(h-42)/2;
    const radius = Math.min(w*.24,(h-55)*.366);
    const join = ease((time-1.3)/3.4), word = ease((time-7.8)/2.7);
    const size = Math.min(w*.85,(h-60)*2.05,900);
    const chapter = time<3?0:time<9?1:2;
    if (chapter!==act) {
      act=chapter;
      chapters.forEach((b,i)=>b.setAttribute('aria-pressed',String(i===act)));
    }
    g.clearRect(0,0,w,h);
    const stars = [];
    const tilt = -.32;
    for (let i=0;i<points.length;i++) {
      const p=points[i], spin=p.a+time*.39;
      const depth = p.ring*Math.cos(spin);
      const dx=p.ring*Math.sin(spin),dy=p.z;
      const az=p.group*2.094-1.57;
      const gather=ease((time-1.2-p.phase*.75)/2.8);
      const spread=1+(1-gather)*.2;
      const sx=cx+Math.cos(az)*Math.min(w*.32,h*.65)*(1-gather);
      const sy=cy+Math.sin(az)*radius*.58*(1-gather);
      const r=radius*(.31+.69*gather)*spread;
      const m=ease((time-7.55-p.phase*1.25)/2.05);
      const x=mix(sx+r*(dx*Math.cos(tilt)-dy*Math.sin(tilt)),cx+p.x*size,m);
      const y=mix(sy+r*(dx*Math.sin(tilt)+dy*Math.cos(tilt)),cy+p.y*size,m);
      const b=(depth+1)*.5;
      const dot=mix(.55+b*1.32,Math.max(1.18,size/233),m);
      g.globalAlpha=mix(.14+b*.79,.97,m);
      g.fillStyle=i%67===0?copper:ink;
      g.fillRect(x-dot/2,y-dot/2,dot,dot);
      if(i%47===0 && depth>0) stars.push([x,y]);
    }
    g.globalAlpha=1;
    if(word<1) {
      g.lineWidth=.8;g.strokeStyle='#a3c1ca';
      stars.forEach(([x,y],i)=>{
        for(let k=0;k<i;k++) {
          const [X,Y]=stars[k], dist=Math.hypot(x-X,y-Y);
          if(dist>radius*.64)continue;
          g.globalAlpha=(1-word)*(.4-dist/radius*.6);
          g.beginPath();g.moveTo(x,y);g.lineTo(X,Y);g.stroke();
        }
      });
      g.globalAlpha=(1-word)*join;
      for(const angle of [-.28,.28]) {
        g.beginPath();g.ellipse(cx,cy,radius*1.72,radius*.44,angle,0,Math.PI*2);
        g.strokeStyle='#53636b';g.stroke();
        const a=time*(angle<0?1:-1);
        g.save();g.translate(cx,cy);g.rotate(angle);
        g.fillStyle=copper;g.beginPath();g.arc(radius*1.72*Math.cos(a),radius*.44*Math.sin(a),3,0,7);g.fill();g.restore();
      }
      labels.forEach(([label,value],i)=>{
        const x=i===0?cx:cx+(i===1?-1:1)*Math.min(w*.305,radius*1.58);
        const y=i===0?cy-radius-18:cy+radius*(phone?1.03:.98);
        g.globalAlpha=1-word;g.textAlign='center';
        g.font=(phone?10:12)+'px JetBrains, monospace';g.fillStyle='#c6ced3';
        g.fillText(label,x,y-12);
        if(!phone){g.fillStyle=ink;g.fillText(value,x,y+7);}
      });
    }
    g.globalAlpha=1;
  }
  function step(now) {
    if(!visible || paused)return;
    if(now-last>=32){
      time+=Math.min(.06,(now-last)/1000);last=now;
      if(time>=11){time=11;paused=true;update();}
      draw();
    }
    if(!paused)frame=requestAnimationFrame(step);
  }
  function update(){
    cancelAnimationFrame(frame);
    pause.textContent=paused?'▶':'Ⅱ';
    pause.setAttribute('aria-label',paused?'Play animation':'Pause animation');
    draw();
    if(visible&&!paused){last=performance.now();frame=requestAnimationFrame(step);}
  }
  pause.onclick=()=>{if(time>=11)time=0;paused=!paused;update();};
  chapters.forEach((b,i)=>b.onclick=()=>{time=[.8,6,11][i];paused=true;update();});
  reduced.addEventListener('change',()=>{if(reduced.matches){paused=true;time=11;update();}});
  new ResizeObserver(()=>{
    const d=Math.min(devicePixelRatio,2);
    w=canvas.clientWidth;h=canvas.clientHeight;
    canvas.width=w*d;canvas.height=h*d;g.setTransform(d,0,0,d,0,0);draw();
  }).observe(canvas);
  new IntersectionObserver(([entry])=>{visible=entry.isIntersecting;update();}).observe(canvas);
})();
