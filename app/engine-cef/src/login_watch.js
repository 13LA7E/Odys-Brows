// Tells the browser about sign-in forms, through the console: pages have no bridge. What it says a
// page could see anyway (it was just typed there). KEY tells the browser which document speaks; a
// page can't read it, so one frame can't speak for another.
const tell = console.debug.bind(console);
const say = (what, more) => tell('__ody_login__:' + JSON.stringify({ k: KEY, w: what, ...more }));
let watching = 0;

/** The password that was typed: the new one where the old is asked for too. */
const chosen = (words) => {
  const full = words.filter((e) => e.value);
  return full.find((e) => hint(e).includes('new-password')) || full[Math.min(1, full.length - 1)];
};
/** A name that the page only keeps, as on the second of two pages. */
const kept = (scope) => inputs(scope).find((e) => e.value && e.value.length < 200 && !isWord(e) && (NAME.test(e.name) || NAME.test(e.id) || /\busername\b/.test(hint(e))));

/** Something was pressed that may sign in. The browser waits until the form is gone, or the page. */
const sent = (scope) => {
  const words = wordsIn(scope);
  const word = chosen(words);
  if (!word) {
    const step = inputs(scope).find((e) => isStep(e) && e.value && seen(e));
    if (step && !words.length) say('name', { u: step.value });
    return;
  }
  const name = nameFor(scope, word);
  say('sent', { u: (name && name.value) || (kept(scope) || {}).value || '', p: word.value, n: isNew(words) });
  clearInterval(watching);
  let left = 100;
  let away = 0;
  watching = setInterval(() => {
    // Away for a second: a form that only makes room for a spinner comes back.
    away = word.isConnected && seen(word) || wordsIn(document).length ? 0 : away + 1;
    if (away >= 4) say('gone');
    if (away >= 4 || --left <= 0) clearInterval(watching);
  }, 250);
};

/** Is there a form to sign in with? Said once for the name and once for the password. */
let told = 0;
const look = () => {
  if (told === 3) return;
  const words = wordsIn(document);
  const word = signIn(document);
  const bit = words.length ? 2 : inputs(document).some((e) => isStep(e) && seen(e)) ? 1 : 0;
  if (!bit || told & bit) return;
  told |= bit;
  say('form', { p: bit === 2, n: bit === 2 && !word });
};
const soon = () => { for (const ms of [400, 1500, 3500]) setTimeout(look, ms); };

addEventListener('submit', (e) => { if (e.target && e.target.elements) sent(e.target); }, true);
addEventListener('keydown', (e) => {
  const t = e.composedPath()[0];
  if (e.key !== 'Enter' || !input(t)) return;
  if (isWord(t) || isName(t)) sent(scopeOf(t));
  soon();
}, true);
addEventListener('input', (e) => { const t = e.composedPath()[0]; if (input(t) && t.type === 'password') was.add(t); }, true);
addEventListener('click', (e) => {
  const t = e.composedPath()[0];
  const button = t && t.closest && t.closest('button,input[type=submit],input[type=button],input[type=image],[role=button]');
  if (button) { sent(button.form || button.closest('form') || button.getRootNode()); soon(); }
  if (!e.isTrusted || !input(t) || t.value) return;
  const words = wordsIn(scopeOf(t));
  if (isWord(t) || (isName(t) && (words.length || isStep(t)))) {
    if (isNew(words)) return;
    const name = words.length && nameFor(scopeOf(t), words[0]);
    say('field', { u: (name && name.value) || '', p: words.length > 0 });
  }
}, true);
if (document.readyState === 'loading') addEventListener('DOMContentLoaded', () => { look(); soon(); });
else { look(); soon(); }
addEventListener('load', soon);
