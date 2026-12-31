// The same flight path becomes a call graph, a pinned note and a saved route.
function createFlightScene(g, plane) {
  const orange='#ff964e', white='#f6f4eb', grey='#a9b7c1';
  const mix=(a,b,v)=>a+(b-a)*v;
  function path(pts,color,width=1,fill=false){
    g.beginPath();
    for(const p of pts)g.lineTo(...p);
    if(fill){g.fillStyle=color;g.fill();}
    else{g.strokeStyle=color;g.lineWidth=width;g.stroke();}
  }
  function circle(x,y,r,color){
    g.fillStyle=color;g.beginPath();g.arc(x,y,r,0,Math.PI*2);g.fill();
  }
  function text(s,x,y,n,color=white){
    g.fillStyle=color;g.font=n+'px JetBrains,monospace';
    g.textAlign='center';g.textBaseline='middle';g.fillText(s,x,y);
  }
  function layer(a,fn){
    if(a<=0)return;
    g.save();g.globalAlpha*=a;fn();g.restore();
  }
  return function flight(t,w,h,alpha){
    const step=(a,b)=>{
      const u=Math.max(0,Math.min(1,(t-a)/(b-a)));
      return u*u*(3-2*u);
    };
    const phone=w<680, X=Math.min(w*.405,h*.55), Y=Math.min(h*.22,w*.39);
    const unit=Math.min(X,Y), font=Math.max(11,Math.min(19,X*.066));
    const scan=step(6.1,7), trace=step(7,8), fork=step(8,9);
    const pin=step(9,10), file=step(10,11), night=step(11,12), dawn=step(12,13);
    g.save();g.translate(w/2,h*(phone ? .405 : .42));g.globalAlpha=alpha;
    // Sheets stream past the search beam. Only the matching file stays.
    layer(1-trace,()=>{
      for(const i of [-2,2,-1,1,0]){
        const x=i*X*(.32+trace*.36)+(1-scan)*X*1.8;
        const y=Math.abs(i)*Y*.1;
        layer(i ? .46 : 1,()=>{
          g.translate(x,y);g.rotate(i*.105);
          const r=unit*.61;
          const paper=[[-r,-r],[r*.6,-r],[r,-r*.6],[r,r],[-r,r],[-r,-r]];
          path(paper,'#14212a',1,true);path(paper,i?'#667586':orange,1.4);
          path([[r*.6,-r],[r*.6,-r*.6],[r,-r*.6]],grey);
          for(let j=0;j<8;j++){
            const py=(j-3.1)*r*.19;
            path([[-r*.73,py],[r*(.2+.48*Math.sin(i+j*5)),py]],j===4&&!i?orange:'#415567',2);
          }
          if(!i){
            const y0=mix(-r*.85,r*.17,scan);
            g.fillStyle='#ff9b4825';g.fillRect(-r,y0-font,r*2,font*2);
            path([[-1.12*r,y0+font],[1.12*r,y0+font]],orange,1.5);
            text('flight.py',0,1.36*r,font);
          }
        });
      }
    });
    // Travel from turn to steer to tilt. Then follow the callers of steer.
    layer((.05+.95*scan)*(1-pin),()=>{
      const from=[mix(0,-X*.73,trace),mix(unit*.1,-Y*.49,trace)];
      const mid=[0,0],tip=[X*.73,-Y*.49],land=[-X*.73,Y*.49];
      function route(a,b,v,opacity){
        layer(opacity,()=>{
          const points=[];
          for(let i=0;i<=64;i++){
            const f=i/64;
            points.push([mix(a[0],b[0],f),mix(a[1],b[1],f*f*(3-2*f))]);
          }
          path(points,'#485662',1.5);
          const j=Math.round(v*64);
          path(points.slice(0,j+1),orange,2);
          circle(...points[j],4,white);
          if(j>32){
            g.save();
            g.translate(...points[32]);
            g.rotate(Math.atan2(points[33][1]-points[31][1],points[33][0]-points[31][0]));
            const a=font*.45;
            path([[-a,-a],[a,0],[-a,a]],orange,2);
            g.restore();
          }
        });
      }
      route(from,mid,step(7,7.48),1-fork);
      route(mid,tip,step(7.42,8),trace*(1-.83*fork));
      route(mid,from,step(8.05,8.6),fork);
      route(mid,land,step(8.32,8.96),fork);
      function node([x,y],name,lit,weight){
        layer(weight,()=>{
          const r=font*1.46;
          circle(x,y,r+1.5,lit?orange:'#658091');circle(x,y,r,'#14202a');
          if(lit)circle(x,y,r*.85,'#422a1b');
          plane(x,y,r*.61,lit?-.22:.18,lit?1:0,g.globalAlpha);
          text(name,x,y+r+font*1.14,font,lit?orange:white);
        });
      }
      node(from,'turn()',true,trace);
      node(mid,'steer()',t>7.42,trace);
      node(tip,'tilt()',t>7.9&&t<8.4,trace*(1-.66*fork));
      node(land,'land()',t>8.71,fork);
      layer(1-trace,()=>{
        g.fillStyle='#15232c';g.fillRect(-unit*.49,unit*.1-font*.76,unit*.98,font*1.52);
        text('turn()',0,unit*.1,font,orange);
      });
    });
    // Drop the decision into the project folder, keeping its orange pin in view.
    layer(pin*(1-night),()=>{
      const r=unit*.92;
      g.translate(0,Y*.09);
      const y=mix(Y*.53,0,file);
      const folder=[[-r,y-r*.55],[-r*.26,y-r*.55],[-r*.06,y-r*.35],[r,y-r*.35],[r,y+r*.69],[-r,y+r*.69],[-r,y-r*.55]];
      layer(file,()=>{path(folder,'#633317',1,true);path(folder,orange,1.5);});
      g.save();
      g.translate(-X*.56*(1-pin),Y*(.7*(1-pin)-.04+file*.06));
      g.rotate(-.25*(1-pin)+.055*file);
      g.fillStyle='#f8f1e2';g.fillRect(-r*.78,-r*.58,r*1.56,r*1.12);
      plane(0,-r*.19,r*.37,-.12,1,g.globalAlpha);
      text('Keep it orange.',0,r*.29,font,'#322a21');
      const drop=(1-step(9.32,10))*Y*.52;
      path([[0,-r*.43-drop],[0,-r*.64-drop]],'#602800',3);
      circle(0,-r*.66-drop,font*.91,'#b74816');circle(0,-r*.69-drop,font*.8,orange);
      g.restore();
      const front=[[-r,y-r*.08],[r,y-r*.08],[r*.94,y+r*.69],[-r*.94,y+r*.69],[-r,y-r*.08]];
      layer(file,()=>{
        path(front,'#202e37',1,true);path(front,orange,1.6);
        text('My project',0,y+r*.3,font);
      });
    });
    // The saved waypoint stays fixed as night gives way to morning.
    layer(night,()=>{
      const horizon=Y*.67;
      const sunX=X*(-.58+.87*dawn);
      const sunY=Y*(-.56+.95*Math.sin(dawn*Math.PI));
      for(let i=0;i<74;i++){
        const x=Math.sin(i*127.3)*X, y=Math.cos(i*77.1)*Y*.76;
        circle(x,y,1.1,'#8798a7');
      }
      const glow=g.createRadialGradient(sunX,sunY,0,sunX,sunY,unit*.53);
      glow.addColorStop(0,'#ff924956');glow.addColorStop(1,'#ff924900');
      circle(sunX,sunY,unit*.53,glow);
      circle(sunX,sunY,unit*.21,dawn>.5?'#ffb56d':'#ebebdc');
      layer(1-dawn,()=>circle(sunX+unit*.08,sunY-unit*.055,unit*.2,'#19222a'));
      for(let k=0;k<3;k++){
        const ridge=[[-X,Y]];
        for(let i=0;i<=140;i++){
          const a=i*.1+dawn*(k+1);
          ridge.push([X*(i/70-1),horizon+Y*(k*.17-.31-.12*Math.sin(a)-.09*Math.sin(a*2.7)-.04*Math.cos(a*6))]);
        }
        ridge.push([X,Y]);
        path(ridge,['#32414a','#21303b','#11191f'][k],1,true);
      }
      const route=[];
      for(let i=0;i<=100;i++){
        const u=i/100;
        route.push([X*(u*1.82-.91),Y*(.13*Math.sin(2*Math.PI*u)-.42*u*u+.13)]);
      }
      g.setLineDash([4,6]);path(route,'#85949f',1.5);g.setLineDash([]);
      const k=Math.round(50*night+40*dawn);
      path(route.slice(0,k+1),orange,2);
      const [a,b]=route[50];
      circle(a,b,8,orange);circle(a,b,4,'#1b2027');
      text(dawn>.5?'Resumed':'Saved',a,b+font*1.85,font);
      const [x,y]=route[k];
      plane(x,y-unit*.24,unit*.21,-.12,1,g.globalAlpha);
    });
    g.restore();
  };
}
