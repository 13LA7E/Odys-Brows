// The warning before a page that is on a danger list. Pages can link here, so it only takes web addresses.
const q = new URLSearchParams(location.search);
let to = null;
try { to = new URL(q.get('u')); } catch { /* nothing to go to */ }
const web = to && /^https?:$/.test(to.protocol);
document.getElementById('host').textContent = web ? to.hostname : 'This address';
document.getElementById('what').textContent = q.get('w') === 'phishing' ? 'is reported as a fake page that steals passwords or card numbers.' : 'is reported for spreading harmful programs.';
document.getElementById('back').addEventListener('click', () => { if (history.length > 1) history.back(); else location.replace('about:blank'); });
const on = document.getElementById('on');
if (!web || window.top !== window) on.remove();
on.addEventListener('click', async () => { await browser.runtime.sendMessage({ proceed: to.href }); location.replace(to.href); });
