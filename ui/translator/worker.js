// One worker of the built-in translator (Q-09b): Mozilla's Bergamot engine with one or two models
// (two: by way of English). It is given text and gives text back; it cannot reach the browser or
// the web pages. A classic worker, because the engine's script is one.
'use strict';
importScripts('bergamot-translator.js');

// The engine reads its models from memory aligned like this.
const ALIGNMENT = { model: 256, lex: 64, vocab: 64, srcvocab: 64, trgvocab: 64 };
// As Firefox sets it (translations-engine.worker.js), for models whose names end in "alphas.bin",
// which all of ours do.
const CONFIG = `
            beam-size: 1
            normalize: 1.0
            word-penalty: 0
            max-length-break: 128
            mini-batch-words: 1024
            workspace: 128
            max-length-factor: 2.0
            skip-cost: true
            cpu-threads: 0
            quiet: true
            quiet-translation: true
            gemm-precision: int8shiftAlphaAll
            alignment: soft
            `;

let engine = null;
let service = null;
let models = [];

const load = async (url) => {
  const answer = await fetch(url);
  if (!answer.ok) throw new Error(`Not found: ${url}`);
  return answer.arrayBuffer();
};

async function start(wanted) {
  const wasmBinary = await load('bergamot.wasm');
  engine = await new Promise((resolve, reject) => {
    const made = loadBergamot({
      INITIAL_MEMORY: 41943040,
      print() {},
      wasmBinary,
      // The text comes one sentence at a time (translate.js); the engine would cut "30. Januar".
      getOrCreateSentenceSegmenter: () => ({ segment: (text) => [{ segment: text }] }),
      onAbort: () => reject(new Error('The translator could not be started.')),
      onRuntimeInitialized: () => queueMicrotask(() => resolve(made)),
    });
  });
  service = new engine.BlockingService({ cacheSize: 0 });
  for (const m of wanted) {
    const files = {};
    for (const [kind, name] of m.files) {
      const data = new Uint8Array(await load(`../translation-models/${name}`));
      files[kind] = new engine.AlignedMemory(data.length, ALIGNMENT[kind]);
      files[kind].getByteArrayView().set(data);
    }
    const vocabulary = new engine.AlignedMemoryList();
    if (files.vocab) vocabulary.push_back(files.vocab);
    else { vocabulary.push_back(files.srcvocab); vocabulary.push_back(files.trgvocab); }
    models.push(new engine.TranslationModel(m.from, m.to, CONFIG, files.model, files.lex, vocabulary, null));
  }
}

// Soft hyphens break words apart (as in Firefox).
const clean = (text) => text.replaceAll('\u00AD', '');

// One at a time: together, short texts are padded to the length of the longest, which takes longer.
const translate = (texts) => texts.map((text) => (text.trim() ? translateOne(text) : text));

function translateOne(text) {
  const messages = new engine.VectorString();
  const options = new engine.VectorResponseOptions();
  let answers = null;
  try {
    messages.push_back(clean(text));
    options.push_back({ qualityScores: false, alignment: true, html: true });
    answers = models.length > 1
      ? service.translateViaPivoting(models[0], models[1], messages, options)
      : service.translate(models[0], messages, options);
    return answers.get(0).getTranslatedText();
  } finally {
    messages.delete(); options.delete(); answers?.delete();
  }
}

let ready = null;
onmessage = async ({ data }) => {
  try {
    ready ??= start(data.models);
    await ready;
    postMessage({ job: data.job, texts: translate(data.texts) });
  } catch (error) {
    postMessage({ job: data.job, error: String(error?.message || error) });
  }
};
