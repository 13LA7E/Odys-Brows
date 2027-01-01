// How far an article has been read, for the pill and the Helm. Nothing is kept, here or in the app: the number goes with the page.
// The PC's browser has this file too (app/engine-cef/src/live.rs).
(() => {
  /** Says it to `tell` whenever it changes, below 0 for a page that is no article. What it returns says it again. */
  const watch = (say) => {
    let article = null, words = 0, told = '', timer = 0;
    const long = (el) => { let n = 0; for (const p of el.querySelectorAll('p')) n += p.textContent.trim().length; return n; };
    /** The part with the text: 300 words or more, and longer than two screens. */
    const find = () => {
      let most = 0; article = null;
      const named = [...document.querySelectorAll('article, [itemprop=articleBody], main, [role=main]')].slice(0, 40);
      const parents = new Set([...document.querySelectorAll('p')].slice(0, 400).map((p) => p.parentElement));
      for (const el of named.length ? named : parents) { const n = long(el); if (n > most * 1.15) { most = n; article = el; } }
      if (most < 1800 || article.getBoundingClientRect().height < innerHeight * 2) article = null;
      words = most / 5.6;
      tell();
    };
    const tell = () => {
      timer = 0;
      if (article && !article.isConnected) { article = null; setTimeout(find, 300); }
      const r = article?.getBoundingClientRect();
      const share = r ? Math.min(1, Math.max(0, (innerHeight * .85 - r.top) / r.height)) : -1;
      const now = JSON.stringify({ read: Math.round(share * 100) / 100, left: share < 0 ? 0 : Math.ceil(words * (1 - share) / 220) });
      if (now !== told) { told = now; say(JSON.parse(now)); }
    };
    addEventListener('load', () => { setTimeout(find, 900); setTimeout(() => { if (!article) find(); }, 3500); });
    addEventListener('pageshow', (e) => { if (e.persisted) { told = ''; find(); } });
    addEventListener('resize', () => { if (article) { clearTimeout(timer); timer = setTimeout(tell, 300); } });
    document.addEventListener('scroll', () => { if (article && !timer) timer = setTimeout(tell, 180); }, { passive: true });
    return () => { told = ''; if (article) tell(); else if (document.readyState === 'complete') find(); };
  };
  if (!globalThis.browser?.runtime) globalThis.constellationsReading = watch;
  else if (window === top) { const again = watch((m) => browser.runtime.sendMessage(m).catch(() => {})); browser.runtime.onMessage.addListener((m) => { if (m.read === 'again') again(); }); }
})();
