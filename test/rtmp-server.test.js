'use strict';
// Exercises the RTMP server with real ffmpeg clients:
//  1. a player that connects before the stream is live waits, then plays
//  2. timestamps beyond 0xFFFFFF (extended timestamps) play correctly
//  3. an encoder restart mid-stream doesn't break a connected player
const { spawn } = require('child_process');
const { RtmpServer } = require('../src/rtmp/server');
const { FlvDemuxer } = require('../src/rtmp/flv');

const PORT = 19360;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function encoder(seconds) {
  // A live-paced FLV test stream: 30 fps H.264 + AAC.
  return spawn('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-re',
    '-f', 'lavfi', '-i', `testsrc2=size=640x360:rate=30:duration=${seconds}`,
    '-f', 'lavfi', '-i', `sine=frequency=440:sample_rate=48000:duration=${seconds}`,
    '-c:v', 'libx264', '-preset', 'ultrafast', '-tune', 'zerolatency', '-g', '30', '-bf', '0',
    '-c:a', 'aac', '-b:a', '96k', '-f', 'flv', 'pipe:1'], { stdio: ['ignore', 'pipe', 'inherit'] });
}

function feed(stream, seconds) {
  return new Promise((resolve) => {
    const enc = encoder(seconds);
    const demux = new FlvDemuxer();
    demux.on('header', () => stream.begin());
    demux.on('tag', (t) => stream.push(t));
    enc.stdout.on('data', (d) => demux.push(d));
    enc.on('exit', resolve);
  });
}

function player(key, frames) {
  return new Promise((resolve) => {
    const p = spawn('ffmpeg', ['-hide_banner', '-nostats', '-loglevel', 'error', '-i', `rtmp://127.0.0.1:${PORT}/live/${key}`,
      '-frames:v', String(frames), '-f', 'null', '-'], { stdio: ['ignore', 'ignore', 'pipe'] });
    let err = '';
    p.stderr.on('data', (d) => { err += d; });
    p.on('exit', (code) => resolve({ code, err: err.trim() }));
  });
}

(async () => {
  const server = new RtmpServer({ port: PORT });
  await server.listen();
  const stream = server.register('test', 'Test');
  let failures = 0;
  const check = (label, ok, extra = '') => {
    console.log(`${ok ? 'PASS' : 'FAIL'} ${label}${extra ? ` (${extra})` : ''}`);
    if (!ok) failures++;
  };

  // 1. player waits for the stream to go live
  const waiting = player('test', 45);
  await sleep(1500);
  check('player connected before going live is waiting', stream.players.size === 1);
  const fed = feed(stream, 3);
  const r1 = await waiting;
  check('waiting player played 45 frames once live', r1.code === 0, r1.err);
  await fed;
  stream.end();

  // 2. extended timestamps (> 0xFFFFFF ms, i.e. after ~4.7 hours on air)
  stream.lastTs = 0x1000000 + 5000;
  const late = feed(stream, 4);
  await sleep(800);
  const r2 = await player('test', 60);
  check('player decodes a stream with extended timestamps', r2.code === 0 && stream.lastTs > 0xffffff, `${r2.err} lastTs=${stream.lastTs}`);
  await late;
  stream.end();

  // 3. encoder restart while a player is connected
  const first = feed(stream, 2);
  await sleep(600);
  const across = player('test', 90); // needs frames from both sessions
  await first;
  const second = feed(stream, 3);
  const r3 = await across;
  check('player survives an encoder restart', r3.code === 0, r3.err);
  await second;

  server.close();
  console.log(failures ? `${failures} failure(s)` : 'all passed');
  process.exit(failures ? 1 : 0);
})();
