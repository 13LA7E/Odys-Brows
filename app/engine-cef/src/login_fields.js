// What a sign-in form is made of. Shared by login_watch.js and login_fill.js (see logins.rs).
const was = new WeakSet(); // password fields a "show password" button has turned into text fields
const words_ = (e) => `${e.name || ''} ${e.id || ''}`.toLowerCase();
const hint = (e) => (e.getAttribute('autocomplete') || '').toLowerCase();
const CODE = /cvc|cvv|\bcsc\b|otp|one-?time|captcha/; // card and one-time codes are no passwords
const NAME = /^(user|user[-_]?name|user[-_]?id|login|login[-_]?id|loginfmt|email|e-?mail|identifier|account)$/i;
const input = (e) => !!e && e.tagName === 'INPUT';
const seen = (e) => {
  const r = e.getBoundingClientRect();
  return r.width > 8 && r.height > 8 && getComputedStyle(e).visibility !== 'hidden';
};
const isWord = (e) => input(e) && (e.type === 'password' || was.has(e)) && !CODE.test(`${words_(e)} ${hint(e)}`);
const isName = (e) => input(e) && /^(text|email|tel)$/.test(e.type) && !was.has(e) && !CODE.test(`${words_(e)} ${hint(e)}`);
/** A field that asks for the name alone: the first of two pages. Not the e-mail field of a newsletter. */
const isStep = (e) => isName(e) && (/\busername\b/.test(hint(e)) || (!/email/i.test(e.name || e.id) && (NAME.test(e.name) || NAME.test(e.id))));
const scopeOf = (e) => e.form || e.getRootNode();
const inputs = (scope) => [...(scope.elements || scope.querySelectorAll('input'))].filter(input);
const wordsIn = (scope) => inputs(scope).filter((e) => isWord(e) && seen(e));
/** A form for a new account or a new password: nothing saved belongs in it. */
const isNew = (words) => words.length > 1 || words.some((e) => hint(e).includes('new-password'));
/** The password field to sign in with; a page can have a form for a new account beside it. */
const signIn = (scope) => wordsIn(scope).find((e) => !isNew(wordsIn(scopeOf(e))));
/** The field with the name that goes with password field `word`. */
const nameFor = (scope, word) => {
  const all = inputs(scope);
  const names = all.filter((e) => isName(e) && !e.disabled);
  const before = names.filter((e) => seen(e) && (!word || all.indexOf(e) < all.indexOf(word)));
  return names.find((e) => /\busername\b/.test(hint(e)) && seen(e))
    || names.find((e) => /\bemail\b/.test(hint(e)) && seen(e))
    || before.at(-1) || null;
};
