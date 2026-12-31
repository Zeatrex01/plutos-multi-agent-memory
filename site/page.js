{
  const $ = s => document.querySelector(s), all = s => [...document.querySelectorAll(s)];
  const trace = $('.trace');
  all('.choice button').forEach(button => {
    button.addEventListener('click', () => {
      const name = button.textContent;
      const middle = name === 'connect';
      trace.classList.toggle('middle', middle);
      all('.choice button').forEach(b => b.setAttribute('aria-pressed', String(b === button)));
      trace.querySelector('code').textContent = 'plutos lookup . impact:' + name;
      trace.querySelector('p').textContent = middle
        ? '1 direct caller · 0 indirect callers'
        : '2 direct callers · 1 indirect caller';
    });
  });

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
