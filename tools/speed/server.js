// A download server for tools/speed/run.sh: one large file with ranges, over HTTP/1.1 and HTTP/2,
// and a second port that gives each connection at most 60 Mbps, as many real servers do. The ports
// from 8451 on are the same without encryption, for browser.sh (a browser refuses our certificate).
const fs = require('fs');
const http = require('http');
const http2 = require('http2');
const https = require('https');
const [, , dir, megabytes] = process.argv;
const total = Number(megabytes) * 1e6;
const block = Buffer.alloc(1 << 20, 'constellations ');

function answerWith(perConnection) {
  return (req, res) => {
    if (req.url === '/') { res.setHeader('content-type', 'text/html'); res.end('<title>speed</title>'); return; }
    // Such as the site's icon: a second large download would share the line.
    if (!req.url.endsWith('.bin')) { res.statusCode = 404; res.end(); return; }
    const m = /^bytes=(\d+)-(\d*)$/.exec(req.headers.range || '');
    const from = m ? Number(m[1]) : 0;
    const to = m && m[2] ? Math.min(Number(m[2]) + 1, total) : total;
    const head = { 'content-length': to - from, 'accept-ranges': 'bytes', etag: '"one"', 'content-type': 'application/octet-stream' };
    if (m) head['content-range'] = `bytes ${from}-${to - 1}/${total}`;
    res.writeHead(m ? 206 : 200, head);
    let left = to - from;
    const began = Date.now();
    let sent = 0;
    const more = () => {
      while (left > 0 && !res.destroyed) {
        const ahead = perConnection ? sent * 8 / perConnection - (Date.now() - began) / 1000 : 0;
        if (ahead > 0.02) { setTimeout(more, ahead * 1000); return; }
        const n = Math.min(left, perConnection ? 65536 : block.length);
        left -= n;
        sent += n;
        if (!res.write(block.subarray(0, n))) { res.once('drain', more); return; }
      }
      res.end();
    };
    res.on('error', () => {});
    more();
  };
}

if (dir === '-') {
  http.createServer(answerWith(0)).listen(8451, '127.0.0.1');
  http.createServer(answerWith(60e6)).listen(8453, '127.0.0.1');
} else {
  const options = { key: fs.readFileSync(`${dir}/key.pem`), cert: fs.readFileSync(`${dir}/cert.pem`) };
  const h2 = http2.createSecureServer({ ...options, allowHTTP1: true }, answerWith(0));
  h2.on('sessionError', () => {});
  h2.listen(8442, '127.0.0.1');
  https.createServer(options, answerWith(0)).listen(8441, '127.0.0.1');
  https.createServer(options, answerWith(60e6)).listen(8443, '127.0.0.1');
}
