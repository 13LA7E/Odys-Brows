// Picture in picture (Q-02) for the page's largest video; again to bring it back.
(async () => {
  if (document.pictureInPictureElement) { await document.exitPictureInPicture(); return 'closed'; }
  const area = (v) => { const r = v.getBoundingClientRect(); return r.width * r.height * (v.paused ? 1 : 10); };
  const video = [...document.querySelectorAll('video')].filter((v) => v.readyState > 0).sort((a, b) => area(b) - area(a))[0];
  if (!video) return 'no video';
  await video.requestPictureInPicture();
  return 'open';
})();
