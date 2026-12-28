// Puts a saved login into the form, once; nothing of it stays in the page afterwards. USER and WORD
// are the login; WORD is empty where only the name is asked for.
const put = (e, value) => {
  if (!e || e.readOnly || e.disabled || e.value === value) return;
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(e, value);
  e.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
  e.dispatchEvent(new Event('change', { bubbles: true }));
};
let at = document.activeElement;
while (at && at.shadowRoot && at.shadowRoot.activeElement) at = at.shadowRoot.activeElement;
let scope = input(at) ? scopeOf(at) : document;
if (!wordsIn(scope).length && !inputs(scope).some((e) => isStep(e) && seen(e))) scope = document;
const word = signIn(scope);
if (word || !wordsIn(scope).length) {
  if (word) scope = scopeOf(word);
  const name = word ? nameFor(scope, word) : inputs(scope).find((e) => isStep(e) && seen(e));
  if (USER) put(name, USER);
  if (word && WORD) put(word, WORD);
}
