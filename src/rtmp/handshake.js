'use strict';

// RTMP handshake, server side. Supports both the plain handshake and the
// "digest" (Flash Player 9+) variant that ffmpeg, OBS, librtmp and most
// hardware players use and verify.

const crypto = require('crypto');

const SIG_SIZE = 1536;
const DIGEST = 32;

const FMS_KEY_TEXT = Buffer.from('Genuine Adobe Flash Media Server 001', 'ascii'); // 36 bytes
const FP_KEY_TEXT = Buffer.from('Genuine Adobe Flash Player 001', 'ascii'); // 30 bytes
const KEY_TAIL = Buffer.from([
  0xf0, 0xee, 0xc2, 0x4a, 0x80, 0x68, 0xbe, 0xe8, 0x2e, 0x00, 0xd0, 0xd1, 0x02, 0x9e, 0x7e, 0x57,
  0x6e, 0xec, 0x5d, 0x2d, 0x29, 0x80, 0x6f, 0xab, 0x93, 0xb8, 0xe6, 0x36, 0xcf, 0xeb, 0x31, 0xae,
]);
const FMS_KEY_FULL = Buffer.concat([FMS_KEY_TEXT, KEY_TAIL]); // 68 bytes

const hmac = (data, key) => crypto.createHmac('sha256', key).update(data).digest();

// Two places a digest can live inside a 1536-byte handshake block.
const offsetScheme0 = (sig) => ((sig[8] + sig[9] + sig[10] + sig[11]) % 728) + 12;
const offsetScheme1 = (sig) => ((sig[772] + sig[773] + sig[774] + sig[775]) % 728) + 776;

function digestOf(sig, offset, key) {
  const msg = Buffer.concat([sig.subarray(0, offset), sig.subarray(offset + DIGEST)]);
  return hmac(msg, key);
}

// Returns the scheme (0 or 1) whose embedded client digest checks out, or -1.
function detectClientScheme(c1) {
  for (const [scheme, fn] of [[1, offsetScheme1], [0, offsetScheme0]]) {
    const off = fn(c1);
    if (digestOf(c1, off, FP_KEY_TEXT).equals(c1.subarray(off, off + DIGEST))) return scheme;
  }
  return -1;
}

// Build S0+S1+S2 for the client's C1.
function makeResponse(c1) {
  const s0 = Buffer.from([3]);
  const clientVersion = c1.readUInt32BE(4);
  const scheme = clientVersion === 0 ? -1 : detectClientScheme(c1);

  if (scheme < 0) {
    // Plain handshake: S1 is time + zero + random, S2 echoes C1.
    const s1 = Buffer.alloc(SIG_SIZE);
    crypto.randomFillSync(s1, 8);
    return Buffer.concat([s0, s1, Buffer.from(c1)]);
  }

  const fn = scheme === 1 ? offsetScheme1 : offsetScheme0;

  // S1: our uptime, a server version (>= 3 tells clients to verify us), random
  // fill, and a digest keyed with the Flash Media Server key.
  const s1 = Buffer.alloc(SIG_SIZE);
  crypto.randomFillSync(s1, 8);
  s1.writeUInt32BE(0, 0);
  s1.set([4, 5, 0, 1], 4);
  const s1Off = fn(s1);
  digestOf(s1, s1Off, FMS_KEY_TEXT).copy(s1, s1Off);

  // S2: random bytes signed with a key derived from the client's own digest.
  const c1Off = fn(c1);
  const clientDigest = c1.subarray(c1Off, c1Off + DIGEST);
  const s2 = Buffer.alloc(SIG_SIZE);
  crypto.randomFillSync(s2, 0, SIG_SIZE - DIGEST);
  const key = hmac(clientDigest, FMS_KEY_FULL);
  hmac(s2.subarray(0, SIG_SIZE - DIGEST), key).copy(s2, SIG_SIZE - DIGEST);

  return Buffer.concat([s0, s1, s2]);
}

module.exports = { SIG_SIZE, makeResponse, detectClientScheme };
