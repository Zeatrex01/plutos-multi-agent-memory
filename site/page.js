// The planet from the launch film, moved by scrolling. Without this script the page is complete, only still.
{
  const $ = s => document.querySelector(s), all = s => [...document.querySelectorAll(s)];
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
  const seg = (v, a, b) => clamp((v - a) / (b - a));
  const mix = (a, b, p) => a + (b - a) * p;
  const ease = p => p < .5 ? 4 * p ** 3 : 1 - (2 - 2 * p) ** 3 / 2;

  // ---------- the planet ----------
  const story = $('#story'), sky = $('#sky'), g = sky.getContext('2d');
  const steps = all('.step'), wins = all('.told .win');
  const TAGS = [['Claude Code', '#8b7cf6', 0, 3.6], ['Codex', '#3bb3a3', 1, .3], ['Cursor', '#f2f2f3', 0, 6.1], ['MCP', '#f2a541', 1, 2.5]];
  const FIRST = { lon: -.5, lat: .42 }, SECOND = { lon: .3, lat: .3 };
  const TILT = [-24 * Math.PI / 180, 24 * Math.PI / 180], RINGS = ['#8b7cf6', '#3bb3a3'];
  let W = 0, H = 0;

  function size() {
    const d = Math.min(devicePixelRatio || 1, 2);
    W = sky.clientWidth; H = sky.clientHeight;
    sky.width = W * d; sky.height = H * d; g.setTransform(d, 0, 0, d, 0, 0);
  }
  const point = (c, lon, lat) => ({ x: c.x + c.r * Math.cos(lat) * Math.sin(lon), y: c.y - c.r * Math.sin(lat), z: Math.cos(lat) * Math.cos(lon) });

  // A note: a wide sheet near a window, a small card on the planet.
  function note(x, y, w, h, turn, old = 0) {
    g.save(); g.translate(x, y); g.rotate(turn);
    g.globalAlpha = 1 - old * .45; g.fillStyle = '#fbf3e6';
    g.beginPath(); g.roundRect(-w / 2, -h / 2, w, h, Math.min(12, h * .15)); g.fill();
    [.72, .86, .5].forEach((q, i) => { g.fillStyle = i ? '#b09a7c' : '#17110a'; g.beginPath(); g.roundRect(-w * .36, -h * .27 + i * h * .23, w * .72 * q, h * .1, 3); g.fill(); });
    if (old) { g.globalAlpha = 1; g.strokeStyle = '#17110a'; g.lineWidth = h * .11; g.lineCap = 'round'; g.beginPath(); g.moveTo(-w * .55, h * .39); g.lineTo(-w * .55 + w * 1.1 * old, h * .39 - h * .78 * old); g.stroke(); }
    g.restore();
  }
  function ring(c, k, front) {
    g.save(); g.translate(c.x, c.y); g.rotate(TILT[k]); g.strokeStyle = RINGS[k]; g.lineWidth = Math.max(1.25, c.r * .011);
    g.beginPath(); g.ellipse(0, 0, c.r * 2.143, c.r * .714, 0, front ? 0 : Math.PI, front ? Math.PI : 2 * Math.PI); g.stroke(); g.restore();
  }
  // The tools that share the memory, riding on the rings. They fade before the first window comes up.
  function tags(c, top, front) {
    const alpha = 1 - seg(top, H * .15, H * .5); if (!alpha) return;
    TAGS.forEach(([name, tint, k, start]) => {
      const a = start + top / H * .8; if ((Math.sin(a) >= 0) !== front) return;
      const x = c.r * 2.143 * Math.cos(a), y = c.r * .714 * Math.sin(a), q = TILT[k], px = Math.max(12, Math.min(17, c.r * .11));
      g.save(); g.globalAlpha = alpha; g.font = `700 ${px}px JetBrains, monospace`;
      const w = g.measureText(name).width + px * 3.2, h = px * 2.35;
      const tx = clamp(c.x + x * Math.cos(q) - y * Math.sin(q), W * .5 + w / 2 + 6, W - w / 2 - 12);
      g.translate(tx, c.y + x * Math.sin(q) + y * Math.cos(q));
      g.beginPath(); g.roundRect(-w / 2, -h / 2, w, h, 4); g.fillStyle = '#121214'; g.fill(); g.strokeStyle = '#34343a'; g.lineWidth = 1.5; g.stroke();
      g.beginPath(); g.arc(-w / 2 + px * 1.2, 0, px * .32, 0, 7); g.fillStyle = tint; g.fill();
      g.fillStyle = '#f2f2f3'; g.textBaseline = 'middle'; g.fillText(name, -w / 2 + px * 2, px * .06); g.restore();
    });
  }

  function draw() {
    const top = -story.getBoundingClientRect().top;
    if (top > story.offsetHeight) return;
    const calm = still.matches, small = W <= 860;
    const c = small ? { x: W / 2, y: H * mix(H >= 780 ? .83 : .91, .95, seg(top, 0, H * .6)), r: Math.min(W * .22, H * .13) } : { x: W * .75, y: H * .52, r: Math.min(W * .115, H * .27) };
    const spin = calm ? 0 : top / H * .16, base = .32;

    // How far each step has travelled up the screen: 0 when its window comes in, 1 when it is about in the middle.
    const at = wins.map(w => { const b = w.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2, w: b.width, p: seg(H - (b.top + b.height / 2), H * (small ? .3 : .26), H * (small ? .62 : .56)) }; });
    // On a phone the planet lies under the text: words come in once they are above it.
    steps.forEach(s => s.querySelectorAll('h2, p').forEach(e => { e.style.opacity = small && !calm ? seg(H - e.getBoundingClientRect().bottom, H * .3, H * .42) : ''; }));
    if (calm) at.forEach(a => { a.p = Math.round(a.p); });

    g.clearRect(0, 0, W, H);
    ring(c, 0, false); ring(c, 1, false); if (!small) tags(c, top, false);

    const shade = g.createRadialGradient(c.x - c.r * .24, c.y - c.r * .36, 0, c.x - c.r * .24, c.y - c.r * .36, c.r * 1.25);
    shade.addColorStop(0, '#ffd08a'); shade.addColorStop(1, '#e8892b');
    g.save(); g.beginPath(); g.arc(c.x, c.y, c.r, 0, 7); g.fillStyle = shade; g.fill(); g.clip();
    // The same scrolling orbit projected onto a longitude and latitude grid.
    g.strokeStyle = 'rgba(87,44,7,.38)';
    g.lineWidth = 1;
    for (let i = -5; i <= 5; i++) {
      const lat = i * Math.PI / 12;
      const dx = c.r * Math.cos(lat), y = c.y - c.r * Math.sin(lat);
      g.beginPath(); g.moveTo(c.x - dx, y); g.lineTo(c.x + dx, y); g.stroke();
    }
    for (let i = 0; i < 12; i++) {
      const lon = i * Math.PI / 12 + spin % (Math.PI / 12) - Math.PI / 2;
      g.beginPath();
      for (let j = -24; j <= 24; j++) {
        const q = point(c, lon, j * Math.PI / 48);
        g.lineTo(q.x, q.y);
      }
      g.stroke();
    }
    g.restore();

    const card = c.r * .28, tall = card * .74;
    const spot = n => point(c, n.lon + (spin - base) * .35, n.lat);
    if (at[0].p === 1) { const q = spot(FIRST); note(q.x, q.y, card * q.z, tall, FIRST.lon * .25, at[2].p === 1 ? seg(H - at[2].y, H * (small ? .62 : .56), H * (small ? .7 : .64)) || (calm ? 1 : 0) : 0); }
    if (at[2].p === 1) { const q = spot(SECOND); note(q.x, q.y, card * q.z, tall, SECOND.lon * .25); }
    ring(c, 1, true); ring(c, 0, true); if (!small) tags(c, top, true);

    // Notes in flight: saved ones go to the planet, read ones come back as copies.
    [[0, FIRST, 1], [1, FIRST, 0], [2, SECOND, 1], [3, SECOND, 0]].forEach(([i, n, down]) => {
      const a = at[i]; if (a.p <= 0 || a.p >= 1) return;
      const u = down ? ease(a.p) : 1 - ease(a.p), q = spot(n), ax = small ? a.x : a.x + a.w * .38, mx = (ax + q.x) / 2 + (small ? W * .2 : 0), my = small ? (a.y + q.y) / 2 : Math.max(a.y, q.y) + H * .12;
      const x = (1 - u) ** 2 * ax + 2 * u * (1 - u) * mx + u * u * q.x, y = (1 - u) ** 2 * a.y + 2 * u * (1 - u) * my + u * u * q.y;
      note(x, y, mix(a.w * (small ? .5 : .24), card * q.z, u ** .6), mix(72, tall, u ** .6), Math.sin(u * Math.PI) * -.3 + n.lon * .25 * u);
    });
  }

  let due = false;
  const ask = () => { if (!due) { due = true; requestAnimationFrame(() => { due = false; draw(); }); } };
  document.documentElement.classList.add('live');
  size(); draw();
  document.fonts.ready.then(ask);
  still.addEventListener("change", ask);
  addEventListener('scroll', ask, { passive: true });
  addEventListener('resize', () => { size(); ask(); });

  // ---------- ten cases ----------
  all('.runs ol').forEach(ol => { for (let i = 1; i <= 10; i++) { const li = document.createElement('li'); if (ol.dataset.miss === String(i)) li.className = 'miss'; ol.append(li); } });

  // ---------- copy buttons ----------
  all('.copy').forEach(box => {
    const b = document.createElement('button'); b.type = 'button'; b.textContent = 'Copy';
    b.addEventListener('click', async () => {
      const code = box.querySelector('code');
      try { await navigator.clipboard.writeText(code.textContent); b.textContent = 'Copied'; }
      catch { getSelection().selectAllChildren(code); b.textContent = 'Selected, now copy it'; }
      setTimeout(() => { b.textContent = 'Copy'; }, 1800);
    });
    box.append(b);
  });

  // ---------- the version comes from the newest GitHub release, so no release needs an edit here ----------
  fetch('https://api.github.com/repos/Zeatrex01/plutos-multi-agent-memory/releases/latest')
    .then(r => r.ok ? r.json() : Promise.reject())
    .then(({ tag_name, published_at }) => {
      const day = new Date(published_at).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
      if (/^v\d/.test(tag_name)) $('#release').textContent = `See what’s new in Plutos ${tag_name.slice(1)}, released ${day}`;
    })
    .catch(() => {}); // the plain link stays
}
