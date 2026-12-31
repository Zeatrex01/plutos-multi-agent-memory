// Illustrate the optional extensions with a project decision and a public source.
// Scrolling never sends a query, opens a conversation or fetches the example.
function createExtensionScene(g, plane) {
  const ink='#f3f2ea', orange='#ffa45d', muted='#a0b5c4', slate='#17222c';
  const lerp=(x,y,t)=>x+(y-x)*t;
  const tau=Math.PI*2;
  function layer(alpha,draw){
    if(alpha<=0)return;
    g.save();g.globalAlpha*=alpha;draw();g.restore();
  }
  function line(points,color,width=1){
    g.beginPath();
    for(const p of points)g.lineTo(...p);
    g.strokeStyle=color;g.lineWidth=width;g.stroke();
  }
  function dot(x,y,r,color){
    g.fillStyle=color;g.beginPath();g.arc(x,y,r,0,tau);g.fill();
  }
  function label(s,x,y,n,color=ink){
    g.fillStyle=color;
    g.font=n+'px JetBrains,monospace';
    g.textAlign='center';g.textBaseline='middle';g.fillText(s,x,y);
  }
  function frame(x,y,w,h,stroke){
    g.beginPath();g.roundRect(x-w/2,y-h/2,w,h,Math.min(h*.19,16));
    g.fillStyle=slate;g.fill();g.strokeStyle=stroke;g.lineWidth=1.4;g.stroke();
  }
  return (t,w,h,alpha)=>{
    const step=(a,b)=>{
      const u=Math.max(0,Math.min(1,(t-a)/(b-a)));
      return u*u*(3-2*u);
    };
    const X=Math.min(.4*w,.53*h),Y=Math.min(.215*h,.41*w);
    const r=Math.min(X,Y),font=Math.max(11,Math.min(18,r*.095));
    const pick=step(14,15), fly=step(15,16), search=step(16,17), cache=step(17,18);
    g.save();g.translate(w/2,h*(w<680 ? .405 : .42));g.globalAlpha=alpha;
    // Previous designs slide past. Only the pinned orange design enters the new chat.
    layer(1-fly,()=>{
      const slide=1-step(13,14);
      for(const i of [-1,1,0]){
        const selected=i===0;
        const x=i*X*(.655+.52*pick)-slide*X*1.8;
        const y=Y*(-.22+Math.abs(i)*.12+pick*.15);
        layer(selected?1:(1-pick)*.64,()=>{
          g.translate(x,y);
          g.rotate(i*(.15+.36*pick));
          const size=Math.min(X*.27,r*.59)*(selected?1+.23*pick:1);
          frame(0,0,size*2,size*1.84,selected?orange:'#658091');
          if(selected){
            circlePin(size);
          }else{
            plane(0,0,size*.68,i*.24,0,g.globalAlpha);
          }
        });
      }
      function circlePin(size){
        line([[0,-size*.78],[0,-size*1.05]],orange,2);
        dot(0,-size*1.04,size*.113,orange);
        plane(0,0,size*.68,-.13,1,g.globalAlpha);
      }
      const base=.83*Y;
      frame(0,base,Math.max(12*font,X*.98),font*2.6,'#61798b');
      label(pick<.52?'Which color?':'Keep it orange.',0,base,font,pick<.52?ink:orange);
      const packets=step(14,14.75);
      for(let i=0;i<6;i++){
        const v=(packets*1.3-i*.06);
        if(v>0&&v<1)dot(0,lerp(Y*.1,base-font*1.4,v),3,orange);
      }
    });
    // Airflow lines roll off the wing and wrap around a globe.
    layer(fly*(1-cache),()=>{
      const R=r*.77;
      for(let j=-6;j<=6;j++){
        const pts=[];
        for(let i=0;i<=72;i++){
          const f=i/72, x=(2*f-1)*X;
          const bulge=Math.exp(-((x/r)**2)*2.1);
          const y=Y*(j*.135+(j<0?-.31:.28)*bulge);
          const latitude=j*.213;
          const a=f*Math.PI-Math.PI/2;
          pts.push([lerp(x,R*Math.cos(latitude)*Math.sin(a),search),
            lerp(y,R*Math.sin(latitude),search)]);
        }
        line(pts,'#506774',1);
        const k=Math.floor(((t*1.4+j*.09)%1)*72);
        line(pts.slice(Math.max(0,k-6),k+1),j%3?muted:orange,2);
      }
      layer(1-search,()=>{
        const y=-Y*.71;
        line([[0,-r*.26],[0,y],[-7,y+9],[0,y],[7,y+9]],orange,2);
        label('Lift',0,y-font*1.3,font,orange);
        plane(0,0,r*.52,-.05,1,g.globalAlpha);
      });
      layer(search,()=>{
        for(let k=0;k<9;k++){
          const a=(k/9+t*.23)*Math.PI;
          g.beginPath();g.ellipse(0,0,Math.max(.1,R*Math.abs(Math.sin(a))),R,0,0,tau);
          g.strokeStyle='#627987';g.stroke();
        }
        g.beginPath();g.arc(0,0,R,0,tau);g.strokeStyle=muted;g.stroke();
        const arc=[];
        for(let k=0;k<=80;k++){
          const u=k/80;
          arc.push([R*(u*1.65-.87),R*(.42-.85*u-.77*Math.sin(u*Math.PI))]);
        }
        line(arc.slice(0,1+Math.round(80*search)),orange,2);
        dot(...arc[0],4,ink);dot(...arc[Math.round(80*search)],6,orange);
        frame(0,R*.4,font*10,font*2.1,orange);
        label('NASA Glenn',0,R*.4,font);
      });
    });
    // Fold the result into a local reference, retaining its attribution.
    layer(cache,()=>{
      g.translate(X*(1-cache),0);g.rotate((1-cache)*.24);
      const b=Math.min(X*.94,r*1.6);
      frame(0,0,b*1.92,r*1.56,'#728995');
      line([[-b*.77,-r*.34],[b*.77,-r*.34]],'#556775');
      label('NASA Glenn',0,-r*.55,font,orange);
      label('What Is Lift?',0,-r*.09,font*1.33);
      plane(0,r*.32,r*.27,-.1,1,g.globalAlpha);
      const y=r*.78;
      frame(0,y,font*12.5,font*2.25,orange);
      label('Saved locally',0,y,font,orange);
    });
    g.restore();
  };
}
