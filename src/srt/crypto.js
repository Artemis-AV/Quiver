'use strict';

// SRT encryption (AES-CTR), as libsrt's haicrypt does it.
//
// A caller that has a passphrase sends a Key Material (KM) message in its
// handshake. It holds a random stream encrypting key (SEK), wrapped (RFC 3394)
// with a key derived from the passphrase: PBKDF2-HMAC-SHA1 over the last 8
// bytes of the salt, 2048 iterations. In HSv5 that one key protects both
// directions, so the listener unwraps it and encrypts what it sends with it.

const crypto = require('crypto');

const KM_SIGN = 0x2029; // "HAI" PnP vendor ID
const KM_TYPE = 2;      // key material message
const CIPHER = { NONE: 0, AES_CTR: 2, AES_GCM: 4 };
const KK = { EVEN: 1, ODD: 2, BOTH: 3 };
const PBKDF2_ITERATIONS = 2048;
const ICV = Buffer.from('a6a6a6a6a6a6a6a6', 'hex');

function parseKm(data) {
  if (!data || data.length < 16) return null;
  const w0 = data.readUInt32BE(0);
  const km = {
    version: (w0 >>> 28) & 0x7,
    type: (w0 >>> 24) & 0xf,
    sign: (w0 >>> 8) & 0xffff,
    kk: w0 & 0x3,
    keki: data.readUInt32BE(4),
    cipher: data[8],
    auth: data[9],
    se: data[10],
    saltLen: data[14] * 4,
    keyLen: data[15] * 4,
  };
  if (km.version !== 1 || km.type !== KM_TYPE || km.sign !== KM_SIGN || !km.kk) return null;
  if (![16, 24, 32].includes(km.keyLen) || km.saltLen < 8 || km.saltLen > 16) return null;
  const keys = km.kk === KK.BOTH ? 2 : 1;
  const wrappedLen = 8 + keys * km.keyLen;
  if (data.length < 16 + km.saltLen + wrappedLen) return null;
  km.salt = Buffer.from(data.subarray(16, 16 + km.saltLen));
  km.wrapped = Buffer.from(data.subarray(16 + km.saltLen, 16 + km.saltLen + wrappedLen));
  return km;
}

function deriveKek(passphrase, salt, keyLen) {
  return crypto.pbkdf2Sync(Buffer.from(String(passphrase), 'utf8'), salt.subarray(salt.length - 8), PBKDF2_ITERATIONS, keyLen, 'sha1');
}

function ecb(kek, decrypt) {
  const name = `aes-${kek.length * 8}-ecb`;
  const c = decrypt ? crypto.createDecipheriv(name, kek, null) : crypto.createCipheriv(name, kek, null);
  c.setAutoPadding(false);
  return c;
}

// RFC 3394 AES key unwrap. Returns null when the integrity check fails, which
// means the passphrase is wrong.
function unwrapKey(kek, wrapped) {
  if (wrapped.length < 24 || wrapped.length % 8) return null;
  const n = wrapped.length / 8 - 1;
  const a = Buffer.from(wrapped.subarray(0, 8));
  const r = [];
  for (let i = 1; i <= n; i++) r.push(Buffer.from(wrapped.subarray(i * 8, i * 8 + 8)));
  const aes = ecb(kek, true);
  const block = Buffer.alloc(16);
  for (let j = 5; j >= 0; j--) {
    for (let i = n; i >= 1; i--) {
      const t = BigInt(n * j + i);
      a.writeBigUInt64BE(a.readBigUInt64BE(0) ^ t, 0);
      a.copy(block, 0);
      r[i - 1].copy(block, 8);
      const b = aes.update(block);
      b.copy(a, 0, 0, 8);
      b.copy(r[i - 1], 0, 8, 16);
    }
  }
  if (!crypto.timingSafeEqual(a, ICV)) return null;
  return Buffer.concat(r);
}

// RFC 3394 AES key wrap (used by the tests to play the caller's part).
function wrapKey(kek, key) {
  const n = key.length / 8;
  const a = Buffer.from(ICV);
  const r = [];
  for (let i = 0; i < n; i++) r.push(Buffer.from(key.subarray(i * 8, i * 8 + 8)));
  const aes = ecb(kek, false);
  const block = Buffer.alloc(16);
  for (let j = 0; j <= 5; j++) {
    for (let i = 1; i <= n; i++) {
      a.copy(block, 0);
      r[i - 1].copy(block, 8);
      const b = aes.update(block);
      b.copy(a, 0, 0, 8);
      a.writeBigUInt64BE(a.readBigUInt64BE(0) ^ BigInt(n * j + i), 0);
      b.copy(r[i - 1], 0, 8, 16);
    }
  }
  return Buffer.concat([a, ...r]);
}

// Unwrap the caller's key(s). Returns { ok, reason, key, kk, salt }.
function acceptKm(km, passphrase) {
  if (km.cipher !== CIPHER.AES_CTR) return { ok: false, reason: 'unsupported-cipher' };
  const kek = deriveKek(passphrase, km.salt, km.keyLen);
  const keys = unwrapKey(kek, km.wrapped);
  if (!keys) return { ok: false, reason: 'bad-secret' };
  // Prefer the even key when both are present.
  const kk = km.kk === KK.ODD ? KK.ODD : KK.EVEN;
  const key = km.kk === KK.BOTH && kk === KK.ODD ? keys.subarray(km.keyLen) : keys.subarray(0, km.keyLen);
  return { ok: true, key: Buffer.from(key), kk, salt: km.salt };
}

// AES-CTR over a data packet's payload. The IV is the salt's first 112 bits
// XORed with the packet sequence number at bytes 10..13; the last two bytes count blocks.
function cryptPayload(key, salt, seq, payload) {
  const iv = Buffer.alloc(16);
  iv.writeUInt32BE(seq >>> 0, 10);
  for (let i = 0; i < 14; i++) iv[i] ^= salt[i] || 0;
  const c = crypto.createCipheriv(`aes-${key.length * 8}-ctr`, key, iv);
  return Buffer.concat([c.update(payload), c.final()]);
}

// Build a KM message (for tests).
function buildKm({ kk = KK.EVEN, keyLen = 16, salt, wrapped }) {
  const b = Buffer.alloc(16 + salt.length + wrapped.length);
  b.writeUInt32BE(((1 << 28) | (KM_TYPE << 24) | (KM_SIGN << 8) | kk) >>> 0, 0);
  b.writeUInt32BE(0, 4);
  b[8] = CIPHER.AES_CTR;
  b[9] = 0;
  b[10] = 2; // SE: MPEG-TS/SRT
  b[14] = salt.length / 4;
  b[15] = keyLen / 4;
  salt.copy(b, 16);
  wrapped.copy(b, 16 + salt.length);
  return b;
}

module.exports = { parseKm, deriveKek, unwrapKey, wrapKey, acceptKm, cryptPayload, buildKm, CIPHER, KK };
