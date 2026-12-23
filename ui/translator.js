// The built-in translator's workers (Q-09b). The shell sends text, a worker translates it, the
// answer goes back. Workers are made when needed and go again when nothing was asked for a while:
// each holds 150 to 250 MB.
const IDLE = 30000;
const workers = new Map(); // languages and number -> { worker, jobs, timer }

function drop(key, why) {
  const w = workers.get(key);
  if (!w) return;
  workers.delete(key);
  clearTimeout(w.timer);
  w.worker.terminate();
  for (const job of w.jobs) answer({ job, error: why });
}

function answer({ job, texts, error }) {
  window.odysseyBridge?.(JSON.stringify({ type: 'texts-translated', job, texts: texts || null, error: error || '' }));
}

export function translateTexts({ job, lane, fresh, models, texts }) {
  const key = `${models.map((m) => `${m.from}-${m.to}`).join('+')}:${lane}`;
  if (fresh) drop(key, 'Started again.');
  let w = workers.get(key);
  if (!w) {
    w = { worker: new Worker(new URL('translator/worker.js', import.meta.url)), jobs: new Set(), timer: 0 };
    w.worker.onmessage = ({ data }) => {
      w.jobs.delete(data.job);
      answer(data);
      if (!w.jobs.size) w.timer = setTimeout(() => drop(key, ''), IDLE);
    };
    w.worker.onerror = (e) => drop(key, e.message || 'The translator stopped.');
    workers.set(key, w);
  }
  clearTimeout(w.timer);
  w.jobs.add(job);
  w.worker.postMessage({ job, models, texts });
}
