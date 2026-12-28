// Turns the names of disguised trackers into numbers, in a thread of its own.
import { Disguised } from './links.js';
onmessage = (e) => { const { all } = Disguised.read(e.data); postMessage(all, [all.buffer]); };
