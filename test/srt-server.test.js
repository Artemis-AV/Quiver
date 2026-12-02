'use strict';
// Exercises the SRT listener with real libsrt receivers (ffmpeg built with
// libsrt, or srt-live-transmit from the SRT tools):
//  1. RFC 3394 key unwrap test vector
//  2. a receiver decodes the stream
//  3. two receivers at once
//  4. encryption: right passphrase plays, wrong or missing passphrase is refused
//  5. 5% packet loss between server and receiver is repaired by retransmission
//  6. a receiver that connects, leaves and comes back
const { spawn, execFileSync } = require('child_process');
const dgram = require('dgram');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { SrtServer } = require('../src/srt/server');
const { TsChunker } = require('../src/srt/ts-chunker');
const SC = require('../src/srt/crypto');

const PORT = 19370;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let failures = 0;
const check = (label, ok, extra = '', always = false) => {
  console.log(`${ok ? 'PASS' : 'FAIL'} ${label}${extra && (!ok || always) ? ` (${extra})` : ''}`);
  if (!ok) failures++;
};

const has = (cmd, args) => { try { return execFileSync(cmd, args, { stdio: ['ignore', 'pipe', 'ignore'] }).toString(); } catch { return null; } };
// SRT_RECEIVER=srt-live-transmit forces the SRT tools even when ffmpeg has libsrt.
const ffmpegSrt = process.env.SRT_RECEIVER !== 'srt-live-transmit' && /^\s*srt\s*$/m.test(has('ffmpeg', ['-hide_banner', '-protocols']) || '');
const SLT = process.env.SRT_LIVE_TRANSMIT || 'srt-live-transmit';
const slt = has(SLT, ['-version']) !== null;

// Count the video frames in a TS file with whatever ffmpeg there is (no ffprobe needed).
function countFrames(file) {
  try {
    const out = execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'quiet', '-i', file, '-map', '0:v:0', '-f', 'framecrc', '-'], { maxBuffer: 64 * 1024 * 1024 }).toString();
    return out.split('\n').filter((l) => /^0,/.test(l)).length;
  } catch {
    return 0;
  }
}

// A live-paced MPEG-TS test stream: 30 fps H.264 + AAC, 1 s GOP.
function encoder(server, seconds) {
  const enc = spawn('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-re',
    '-f', 'lavfi', '-i', `testsrc2=size=640x360:rate=30:duration=${seconds}`,
    '-f', 'lavfi', '-i', `sine=frequency=440:sample_rate=48000:duration=${seconds}`,
    '-c:v', 'libx264', '-preset', 'ultrafast', '-tune', 'zerolatency', '-g', '30', '-bf', '0', '-b:v', '1500k',
    '-c:a', 'aac', '-b:a', '96k', '-f', 'mpegts', '-flush_packets', '1', 'pipe:1'], { stdio: ['ignore', 'pipe', 'inherit'] });
  const chunker = new TsChunker((p) => server.send(p));
  enc.stdout.on('data', (d) => chunker.push(d));
  return new Promise((resolve) => enc.on('exit', resolve));
}

// Receive `frames` video frames from srt://127.0.0.1:<port>; resolves { code, err, frames }.
function receiver(port, frames, { passphrase = '', latencyMs = 120, timeoutMs = 20000 } = {}) {
  return new Promise((resolve) => {
    let proc;
    let err = '';
    let done = false;
    const finish = (res) => { if (!done) { done = true; clearTimeout(timer); resolve(res); } };
    if (ffmpegSrt) {
      const url = `srt://127.0.0.1:${port}?mode=caller&latency=${latencyMs * 1000}${passphrase ? `&passphrase=${encodeURIComponent(passphrase)}` : ''}`;
      // A small probe: by default ffmpeg buffers 5 s of a live TS before it starts decoding.
      proc = spawn('ffmpeg', ['-hide_banner', '-nostats', '-loglevel', 'error', '-probesize', '65536', '-analyzeduration', '500000',
        '-i', url, '-frames:v', String(frames), '-f', 'null', '-'], { stdio: ['ignore', 'ignore', 'pipe'] });
      proc.stderr.on('data', (d) => { err += d; });
      proc.on('exit', (code) => finish({ code, err: err.trim() }));
    } else {
      // srt-live-transmit writes the TS to a file; ffmpeg then counts its frames.
      const ts = path.join(os.tmpdir(), `srt-rx-${process.pid}-${Date.now()}.ts`);
      const url = `srt://127.0.0.1:${port}?mode=caller&latency=${latencyMs}${passphrase ? `&passphrase=${encodeURIComponent(passphrase)}` : ''}`;
      proc = spawn(SLT, ['-q', url, 'file://con'], { stdio: ['ignore', fs.openSync(ts, 'w'), 'pipe'] });
      proc.stderr.on('data', (d) => { err += d; });
      const poll = setInterval(() => {
        if (countFrames(ts) >= frames) {
          clearInterval(poll);
          proc.kill('SIGINT'); // lets it close the connection properly
          finish({ code: 0, err: err.trim() });
        }
      }, 1000);
      proc.on('exit', (code) => { clearInterval(poll); finish({ code: code || 1, err: err.trim() }); });
    }
    const timer = setTimeout(() => { try { proc.kill('SIGKILL'); } catch { /* gone */ } finish({ code: 'timeout', err: err.trim() }); }, timeoutMs);
    proc.on('exit', () => {
      // libsrt's own error lines look like "12:34:56.789012/*E:SRT.in: ..."
      for (const line of err.split('\n')) if (/\*E:SRT\.|INVALID SIZE/.test(line)) complaints.push(line.trim());
    });
  });
}
const complaints = [];

// A UDP relay that drops a share of the server's data packets on the way to
// the receiver. Retransmissions get through, so every loss must be repaired.
function lossyProxy(listenPort, targetPort, lossRate) {
  const sock = dgram.createSocket('udp4');
  const up = dgram.createSocket('udp4');
  let client = null;
  const stats = { data: 0, dropped: 0 };
  sock.on('message', (msg, rinfo) => { client = rinfo; up.send(msg, targetPort, '127.0.0.1'); });
  up.on('message', (msg) => {
    if (!client) return;
    const isData = !(msg[0] & 0x80);
    const retransmitted = isData && msg.length >= 8 && (msg[4] & 0x04);
    if (isData && !retransmitted) {
      stats.data++;
      if (Math.random() < lossRate) { stats.dropped++; return; }
    }
    sock.send(msg, client.port, client.address);
  });
  sock.bind(listenPort, '127.0.0.1');
  up.bind(0, '127.0.0.1');
  return { stats, close: () => { sock.close(); up.close(); } };
}

(async () => {
  // 1. key unwrap
  const kek = Buffer.from('000102030405060708090A0B0C0D0E0F', 'hex');
  const wrapped = Buffer.from('1FA68B0A8112B447AEF34BD8FB5A7B829D3E862371D2CFE5', 'hex');
  const unwrapped = SC.unwrapKey(kek, wrapped);
  check('RFC 3394 unwrap test vector', unwrapped && unwrapped.toString('hex') === '00112233445566778899aabbccddeeff');
  check('RFC 3394 wrap test vector', SC.wrapKey(kek, Buffer.from('00112233445566778899AABBCCDDEEFF', 'hex')).equals(wrapped));
  check('unwrap with the wrong key fails', SC.unwrapKey(Buffer.alloc(16, 7), wrapped) === null);

  if (!ffmpegSrt && !slt) {
    console.log('SKIP live SRT tests: no receiver (install ffmpeg built with libsrt, or the SRT tools)');
    process.exit(failures ? 1 : 0);
  }
  console.log(`receiver: ${ffmpegSrt ? 'ffmpeg (libsrt)' : 'srt-live-transmit'}`);

  // 2 + 3. plain stream, one then two receivers
  const server = new SrtServer({ port: PORT, latencyMs: 120 });
  await server.listen();
  const events = [];
  server.on('connect', (e) => events.push(['connect', e]));
  server.on('disconnect', (e) => events.push(['disconnect', e]));
  const feeding = encoder(server, 20);
  await sleep(500);
  const r1 = await receiver(PORT, 60);
  check('a receiver decodes 60 frames', r1.code === 0, r1.err);
  // A receiver that closes cleanly says so; one that's killed is noticed after 5 s of silence.
  for (let i = 0; i < 65 && !events.some((e) => e[0] === 'disconnect'); i++) await sleep(100);
  check('connect and disconnect were reported', events.some((e) => e[0] === 'connect') && events.some((e) => e[0] === 'disconnect'));
  const [a, b] = await Promise.all([receiver(PORT, 90), (async () => { await sleep(300); return receiver(PORT, 90); })()]);
  check('two receivers at once', a.code === 0 && b.code === 0, `${a.err} ${b.err}`);

  // 6. the same receiver address coming back
  const again = await receiver(PORT, 30);
  check('a receiver can reconnect', again.code === 0, again.err);
  await feeding;
  server.close();
  await sleep(200);

  // 4. encryption
  const secure = new SrtServer({ port: PORT + 1, latencyMs: 120, passphrase: 'hornets-on-air-2026' });
  await secure.listen();
  const rejected = [];
  secure.on('rejected', (e) => rejected.push(e.why));
  const feeding2 = encoder(secure, 12);
  await sleep(500);
  const good = await receiver(PORT + 1, 60, { passphrase: 'hornets-on-air-2026' });
  check('encrypted: the right passphrase decodes 60 frames', good.code === 0, good.err);
  const wrong = await receiver(PORT + 1, 30, { passphrase: 'not-the-passphrase', timeoutMs: 8000 });
  check('encrypted: a wrong passphrase is refused', wrong.code !== 0 && rejected.includes('wrong passphrase'), `${wrong.code} ${rejected.join('; ')}`);
  const none = await receiver(PORT + 1, 30, { timeoutMs: 8000 });
  check('encrypted: no passphrase is refused', none.code !== 0 && rejected.includes('a passphrase is required'), `${none.code} ${rejected.join('; ')}`);
  await feeding2;
  secure.close();
  await sleep(200);

  // 5. packet loss
  const lossy = new SrtServer({ port: PORT + 2, latencyMs: 200 });
  await lossy.listen();
  let rexmit = 0;
  lossy.on('disconnect', (e) => { rexmit += e.stats.retransmitted; });
  const proxy = lossyProxy(PORT + 3, PORT + 2, 0.05);
  // The receiver connects first, so it gets the stream from its first packet:
  // any decoder error at all then means data was lost for good.
  const receiving = receiver(PORT + 3, 240, { latencyMs: 200 });
  for (let i = 0; i < 50 && !lossy.receivers; i++) await sleep(100);
  const feeding3 = encoder(lossy, 12);
  const rx = await receiving;
  for (let i = 0; i < 65 && lossy.receivers; i++) await sleep(100); // its stats arrive with the disconnect
  check('5% loss: 240 frames decode without a single error', rx.code === 0 && !rx.err, rx.err.split('\n').slice(0, 3).join(' | '));
  check('5% loss: lost packets were retransmitted', proxy.stats.dropped > 0 && rexmit >= proxy.stats.dropped * 0.8, `dropped ${proxy.stats.dropped} of ${proxy.stats.data}, retransmitted ${rexmit}`, true);
  check('the receiver found nothing wrong with our packets', !complaints.length, complaints.slice(0, 3).join(' | '));
  proxy.close();
  await feeding3;
  lossy.close();

  console.log(failures ? `${failures} failure(s)` : 'all passed');
  process.exit(failures ? 1 : 0);
})();
