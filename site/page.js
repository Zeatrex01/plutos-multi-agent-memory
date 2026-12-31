(() => {
  const main = document.querySelector('#start');
  const overview = document.querySelector('.overview');
  const toggle = document.querySelector('.switch');
  const titles = [...document.querySelector('.titles').children];
  const canvas = main.querySelector('canvas');
  const nav = document.querySelector('nav');
  const finish = document.querySelector('.finish');
  const hint = document.querySelector('.hint');
  const meter = document.querySelector('.meter');
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const names = ['start','design','orange','missed','remember','recall','together','find','calls','impact','pin','local','handoff','resume','new-chat','context','lift','research','offline','plutos'];
  const requested = new URLSearchParams(location.search).get('view');
  const auto = requested !== 'static' && requested !== 'animated';
  const simple = auto ? reduced.matches : requested === 'static';
  toggle.hidden=false;
  toggle.href=simple?'?view=animated':'?view=static';
  toggle.textContent=simple?'Animated view':'Static view';
  if(auto) reduced.addEventListener('change',()=>location.reload());
  if(simple){
    main.remove();
    overview.id='start';
    const sections=[...overview.querySelectorAll('[data-section]')];
    sections.forEach(section=>section.id=section.dataset.section);
    const index=names.indexOf(location.hash.slice(1));
    const key=['start','remember','impact','resume','context','research','start']
      [[1,7,10,14,16,19,20].findIndex(stop=>index<stop)];
    if(index>0)document.getElementById(key).scrollIntoView({behavior:'instant'});
    // Draw each illustration once at its displayed size, with no scroll loop.
    const observer=new ResizeObserver(entries=>{
      for(const {target,contentRect:{width,height}} of entries){
        if(!width||!height)continue;
        const ratio=Math.min(2,devicePixelRatio);
        target.width=Math.round(width*ratio);
        target.height=Math.round(height*ratio);
        target.getContext('2d').setTransform(ratio,0,0,ratio,0,0);
        createMemoryScene(target)(Number(target.dataset.frame),width,height);
      }
    });
    const pictures=overview.querySelectorAll('canvas');
    document.fonts.ready.then(()=>pictures.forEach(picture=>observer.observe(picture)));
    return;
  }
  overview.remove();
  main.hidden=false;
  const last = names.length - 1;
  const stops = [0,1,4,6,7,8,9,10,12,15,17,last];
  const links = names.map((id,i) => {
    if (i) {
      const stop = document.createElement('div');
      stop.id=id;
      stop.className='stop';
      stop.style.top=i*78+'svh';
      main.append(stop);
    }
    const a=document.createElement('a');
    a.href='#'+id;
    a.setAttribute('aria-label',titles[i].textContent);
    if(stops.includes(i)) nav.append(a);
    return a;
  });
  main.style.height=(100+last*78)+'svh';
  const detail = document.querySelector('aside');
  const extension = document.querySelector('#extension');
  const source = document.querySelector('#source');
  const repo = 'https://github.com/Zeatrex01/plutos-multi-agent-memory/tree/main/';
  let previous = -1;
  const render = createMemoryScene(canvas);
  let pending=false, width, height, range;
  function paint() {
    pending=false;
    const progress = Math.max(0,Math.min(1,scrollY/range));
    const t=progress*last;
    const index=Math.round(t);
    render(t,width,height);
    const current = stops.filter(n=>n<=index).pop();
    titles.forEach((title,i)=>{
      const distance = t-i;
      title.style.opacity=Math.min(1,Math.max(0,(.52-Math.abs(distance))*4.6));
      title.style.transform='translateY(-50%) translateY('+(-distance*55)+'px)';
      if (i===current) links[i].setAttribute('aria-current','step');
      else links[i].removeAttribute('aria-current');
    });
    if(previous!==index){
      const context=index<16;
      detail.hidden=index<14||index===last;
      extension.textContent=context?'Context add-on':'Research add-on';
      extension.href=repo+(context?'plugins/plutos-context':'extensions/research');
      source.hidden=index<17;
      previous=index;
    }
    hint.style.visibility=t<.45?'visible':'hidden';
    finish.style.visibility=index===last?'visible':'hidden';
    meter.style.transform='scaleX('+progress+')';
  }
  function requestPaint(){
    if(!pending){pending=true;requestAnimationFrame(paint);}
  }
  function size(){
    width=canvas.clientWidth; height=canvas.clientHeight;
    range=Math.max(1,main.offsetHeight-innerHeight);
    const ratio=Math.min(1.65,devicePixelRatio);
    canvas.width=width*ratio;canvas.height=height*ratio;
    canvas.getContext('2d').setTransform(ratio,0,0,ratio,0,0);
    requestPaint();
  }
  size();
  new ResizeObserver(size).observe(canvas);
  addEventListener('resize',size);
  addEventListener('scroll',requestPaint,{passive:true});

  document.fonts.ready.then(requestPaint);
})();
