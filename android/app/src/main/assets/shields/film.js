// Which of a page's videos is the one it is about, and which of the files it loaded belong to that one. Used in web pages
// (before video.js), by background.js and by the test; it only counts what it is given and touches nothing.
(() => {
  /** Below this a video is a decoration: a preview in a list, a banner, an advertisement. */
  const LEAST = 45;
  const SMALL = /(^|[\s_-])(ads?|adv|advert\w*|banner\w*|sponsor\w*|promo\w*|outstream|teaser\w*|thumb\w*|preview\w*|related|recommend\w*|suggest\w*)($|[\s_-])/i;
  const NOT = /(^|[\s_-])(no|without|hide|block)-?ads?($|[\s_-])/i;

  /**
   * How much a video looks like the film of the page. `w`, `h`: its size, `screen`: the narrow side of the screen; `length` in
   * seconds; `names`: what the parts of the page around it are called; `touched`: the owner tapped on it to play it.
   */
  const weigh = (f) => {
    if (!(f.w > 0 && f.h > 0)) return 0;
    const share = Math.min(1, (f.w * f.h) / (f.screen * f.screen * 9 / 16));
    let n = 40 * share - (share < .25 ? 15 : 0);
    n += f.length === Infinity || f.length >= 60 ? 30 : f.length >= 20 ? 15 : 0;
    n += (f.muted ? 0 : 25) + (f.touched ? 30 : 0) + (f.controls ? 10 : 0) + (f.going ? 8 : 0);
    if (f.loop && f.muted) n -= 35;
    if (f.link) n -= 25;
    if ((f.names || []).some((x) => SMALL.test(x) && !NOT.test(x))) n -= 45;
    return Math.max(0, Math.round(n));
  };

  /**
   * What was loaded (`list`: url, kind "file" or "list", size, frame, and whether a <video> itself asked for it), parted into
   * what belongs to the film `v` and the rest. A film with an address of its own is that address. One that a script feeds
   * (`fed`) was not asked for by any <video>: what a <video> asked for is then another one, a banner or a preview.
   */
  const files = (list, v) => {
    const part = (yes) => ({ mine: list.filter(yes), rest: list.filter((x) => !yes(x)) });
    const own = v?.source || v?.stream;
    if (own) { const { mine, rest } = part((x) => x.url === own || x.asked === own); return { mine: [{ size: mine[0]?.size || 0, url: own, kind: v.source ? 'file' : 'list' }], rest }; }
    if (!v?.fed) return { mine: [], rest: list };
    const fed = list.filter((x) => !x.media), here = fed.filter((x) => x.frame === v.frame), from = here.length ? here : fed;
    const lists = from.filter((x) => x.kind === 'list');
    // Without a list of pieces the largest file is the film.
    const mine = lists.length ? lists : from.filter((x) => x.kind === 'file').sort((a, b) => b.size - a.size).slice(0, 1);
    return { mine, rest: list.filter((x) => !mine.includes(x)) };
  };

  globalThis.constellationsFilm = { LEAST, weigh, files };
})();
