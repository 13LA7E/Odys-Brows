// Stands in for the desktop's savefile.js: what the pages make goes to the app as a download, and the app writes it to Downloads.

/** Resolves to { path, name, size }, as on the desktop. */
export async function saveFile(blob, name) {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([blob], { type: 'application/octet-stream' }));
  // The engine opens whatever ends in .pdf in a viewer of its own instead of handing it over. The app takes this ending off.
  a.download = `${name}.keep`;
  document.body.append(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000);
  await new Promise((done) => { setTimeout(done, 150); }); // several in a row are taken one after the other
  return { path: '', name, size: blob.size };
}
