// Shows the desktop's Pictures or PDF page (ui/pictures.js, ui/pdfpage.js) on the phone. This page is a plain one of its
// own: it reaches neither the app nor the network. A file comes in through the file chooser and goes out as a download.

import { renderPdfPage } from './pdfpage.js';
import { renderPicturesPage } from './pictures.js';

const [look, given] = decodeURIComponent(window.location.hash.slice(1)).split(/:(.*)/s);
const [kind, accent, paper] = look.split(';');
document.documentElement.style.setProperty('--accent', `#${accent}`);
document.documentElement.style.setProperty('--bg', `#${paper}`);
const app = document.getElementById('app');
const none = () => {};

// What the desktop's words get wrong here.
const WORDS = [['Drop PDF files here, or ', 'PDF files: '], ['Drop pictures here, paste one, or ', 'Pictures: '], ['on this computer', 'on this phone'], ['Click a page to choose it, twice to open it. Drag to move.', 'Tap a page to choose it, twice to open it.'], ['or click something', 'or tap something'], ['Click', 'Tap']];
// They need the desktop: Word files, and a folder window.
const NOT_HERE = new Set(['Word to PDF', 'To Word', 'Show in folder']);
function here(root) {
  for (const b of root.querySelectorAll('.work-action')) if (NOT_HERE.has(b.textContent)) b.remove();
  const w = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  while (w.nextNode()) {
    const n = w.currentNode;
    for (const [from, to] of WORDS) if (n.data.includes(from)) n.data = n.data.replace(from, to);
  }
}
new MutationObserver(() => here(app)).observe(app, { childList: true, subtree: true });

(kind === 'pdf' ? renderPdfPage : renderPicturesPage)(app, { tab: 1, tabs: [1] }, {
  onShow: none, onTaken: none, onWord: none, onFromWord: none, canWord: () => false,
});

// The app hands over one file by answering the chooser with it, and touches this to open it.
if (given) {
  const b = document.createElement('button');
  b.id = 'given';
  b.textContent = `Open ${given}`;
  b.addEventListener('click', () => { b.remove(); app.querySelector('input[type=file]').click(); });
  document.body.append(b);
  document.title = 'ready';
}
