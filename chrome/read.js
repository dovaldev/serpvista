(() => {
  if (location.pathname.startsWith('/sorry') || location.host.startsWith('consent.') ||
      document.querySelector('#captcha-form,form[action*="consent.google"],#recaptcha')) return 'verify';
  if (location.hostname==='accounts.google.com') return 'login';
  if(location.hostname !== 'www.google.com' || location.pathname !== '/search') return 'unknown';
  const message=document.body.innerText.trim().slice(0,600);
  if (/^(sign in to continue|inicia sesi[oó]n para continuar|iniciar sesi[oó]n para continuar|connectez-vous pour continuer)/i.test(message) ||
      /sign in to verify you.re a human and see more results/i.test(message)) return 'login';
  const hits = [], seen = new Set();
  for(const title of document.querySelectorAll('#rso h3, #search h3, #main [role=heading][aria-level="3"], #main h3')) {
    const a = title.closest('a[href]');
    if (!a || !title.getClientRects().length || a.closest('#tads,#bottomads,[data-text-ad],[data-ta-slot],g-scrolling-carousel')) continue;
    let u = new URL(a.href);
    if (u.hostname==='www.google.com' && u.pathname==='/url') {
      try { u = new URL(u.searchParams.get('q') || u.searchParams.get('url')) } catch {continue}
    }
    if (!/^https?:$/.test(u.protocol) || /^(www\.google\.com|.*googleadservices\.com)$/.test(u.hostname) || seen.has(u.href)) continue;
    seen.add(u.href);
    hits.push({link:u.href,title:title.innerText.slice(0,240)});
  }
  // Lightweight Google pages use redirect links with two lines instead of headings.
  if (!hits.length) {
    for (const a of document.links) {
      if (!a.getClientRects().length || a.closest('#tads,#bottomads,[data-text-ad],[data-ta-slot]')) continue;
      const redirect = new URL(a.href);
      const internal = redirect.hostname === 'www.google.com';
      if (internal && !['/url','/goto'].includes(redirect.pathname)) continue;
      const lines = a.innerText.split(/\n/).map(x=>x.trim()).filter(Boolean);
      if (lines.length < 2 || (!internal && !a.querySelector('[role=heading],h3'))) continue;
      const domain = lines.slice(1).join(' ').match(/(?:^|\s)(?:https?:\/\/)?([a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,})(?=[\s/›]|$)/i);
      if (!domain) continue;
      // Some Google redirects have opaque destinations. Use only the displayed
      // hostname for ranking, never attempt to recover the hidden URL.
      let u, label = (lines.length >= 3 && lines[1].startsWith('http') ? lines[2] : lines[0]).slice(0,240);
      try { u = internal ? new URL(redirect.searchParams.get('q') || redirect.searchParams.get('url')) : redirect }
      catch { u = new URL('https://' + domain[1]); label += ' · Solo dominio' }
      if (!/^https?:$/.test(u.protocol) || /(^|\.)(google|googleadservices)\.com$/.test(u.hostname) || seen.has(a.href)) continue;
      seen.add(a.href);
      hits.push({link:u.href,title:label});
    }
  }
  const offset = Number(new URL(location.href).searchParams.get('start') || 0);
  let next = null;
  for (const a of document.links) {
    const u = new URL(a.href, location.href);
    const n = Number(u.searchParams.get('start'));
    if (u.origin===location.origin && u.pathname==='/search' &&
        u.searchParams.get('q')===new URL(location.href).searchParams.get('q') &&
        Number.isInteger(n) && n>offset && n<=offset+10 && (!next || n<next)) next=n;
  }
  // Mobile may expose a "more results" button instead of an anchor.
  if (!next && Array.from(document.querySelectorAll('button,[role=button]')).some(b=>
      b.getClientRects().length && /^(more (search )?results|más resultados( de búsqueda)?|plus de résultats)$/i.test((b.innerText||b.getAttribute('aria-label')||'').trim()))) next=offset+10;
  return {hits:hits.slice(0,30),next,url:location.href};

})()
