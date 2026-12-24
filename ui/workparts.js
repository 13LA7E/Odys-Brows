// What the pages you work on a file with are made of (Pictures and PDF, Q-29, Q-30).

export const el = (tag, cls, text) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
};

export const size = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1e3))} KB`);

export function action(label, run, strong, off) {
  const b = el('button', 'work-action', label);
  b.disabled = !!off;
  b.style.cssText = `border:0;background:none;font:inherit;font-size:13.5px;padding:6px 0;cursor:${off ? 'default' : 'pointer'};color:var(${off ? '--node' : strong ? '--accent' : '--text-soft'});flex:none;`;
  b.addEventListener('click', run);
  return b;
}

export function segments(name, options, selected, pick) {
  const box = el('div', 'work-segments');
  box.setAttribute('role', 'group');
  box.setAttribute('aria-label', name);
  box.style.cssText = 'display:flex;padding:3px;border-radius:10px;background:var(--w-field);';
  options.forEach((o) => {
    const b = el('button', null, o);
    const on = o === selected;
    b.setAttribute('aria-pressed', on);
    b.style.cssText = `border:0;font:inherit;padding:0 13px;margin:0;cursor:pointer;height:30px;border-radius:7px;font-size:13px;background:${on ? 'var(--w-segment-selected)' : 'transparent'};color:var(${on ? '--text-strong' : '--text-muted'});`;
    b.addEventListener('click', () => pick(o));
    box.append(b);
  });
  return box;
}

export function row(name, ...parts) {
  const r = el('div', 'work-row');
  r.style.cssText = 'display:flex;align-items:center;flex-wrap:wrap;gap:8px 18px;min-height:44px;';
  const label = el('div', null, name);
  label.style.cssText = 'width:72px;flex:none;font-size:13px;color:var(--text-muted);';
  r.append(label, ...parts);
  return r;
}
