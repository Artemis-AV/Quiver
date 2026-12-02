//! SRT encryption: the receiver sends key material (its stream key, wrapped
//! with a key derived from the shared passphrase); we unwrap it, encrypt with
//! AES-CTR, and echo the key material to confirm.

use aes::cipher::{KeyIvInit, StreamCipher};

const KM_SIGN: u32 = 0x2029; // "HAI" PnP vendor ID
const KM_TYPE: u32 = 2; // key material message
pub const CIPHER_AES_CTR: u8 = 2;
const KK_EVEN: u8 = 1;
const KK_ODD: u8 = 2;
const KK_BOTH: u8 = 3;
const PBKDF2_ITERATIONS: u32 = 2048;

pub struct KeyMaterial {
    pub kk: u8,
    pub cipher: u8,
    pub salt: Vec<u8>,
    pub key_len: usize,
    pub wrapped: Vec<u8>,
}

pub fn parse_km(d: &[u8]) -> Option<KeyMaterial> {
    if d.len() < 16 {
        return None;
    }
    let w0 = u32::from_be_bytes([d[0], d[1], d[2], d[3]]);
    let version = (w0 >> 28) & 0x7;
    let kind = (w0 >> 24) & 0xf;
    let sign = (w0 >> 8) & 0xffff;
    let kk = (w0 & 3) as u8;
    let salt_len = d[14] as usize * 4;
    let key_len = d[15] as usize * 4;
    if version != 1 || kind != KM_TYPE || sign != KM_SIGN || kk == 0 {
        return None;
    }
    if ![16, 24, 32].contains(&key_len) || !(8..=16).contains(&salt_len) {
        return None;
    }
    let keys = if kk == KK_BOTH { 2 } else { 1 };
    let wrapped_len = 8 + keys * key_len;
    if d.len() < 16 + salt_len + wrapped_len {
        return None;
    }
    Some(KeyMaterial {
        kk,
        cipher: d[8],
        salt: d[16..16 + salt_len].to_vec(),
        key_len,
        wrapped: d[16 + salt_len..16 + salt_len + wrapped_len].to_vec(),
    })
}

/// The key-encrypting key: PBKDF2-HMAC-SHA1 over the last 8 bytes of the salt.
pub fn derive_kek(passphrase: &str, salt: &[u8], key_len: usize) -> Vec<u8> {
    let mut kek = vec![0u8; key_len];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(passphrase.as_bytes(), &salt[salt.len() - 8..], PBKDF2_ITERATIONS, &mut kek);
    kek
}

/// RFC 3394 key unwrap. None if the integrity check fails (wrong passphrase).
pub fn unwrap_key(kek: &[u8], wrapped: &[u8]) -> Option<Vec<u8>> {
    match kek.len() {
        16 => aes_kw::KekAes128::from(<[u8; 16]>::try_from(kek).ok()?).unwrap_vec(wrapped).ok(),
        24 => aes_kw::KekAes192::from(<[u8; 24]>::try_from(kek).ok()?).unwrap_vec(wrapped).ok(),
        32 => aes_kw::KekAes256::from(<[u8; 32]>::try_from(kek).ok()?).unwrap_vec(wrapped).ok(),
        _ => None,
    }
}

pub fn wrap_key(kek: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    match kek.len() {
        16 => aes_kw::KekAes128::from(<[u8; 16]>::try_from(kek).ok()?).wrap_vec(key).ok(),
        24 => aes_kw::KekAes192::from(<[u8; 24]>::try_from(kek).ok()?).wrap_vec(key).ok(),
        32 => aes_kw::KekAes256::from(<[u8; 32]>::try_from(kek).ok()?).wrap_vec(key).ok(),
        _ => None,
    }
}

pub struct Crypt {
    pub key: Vec<u8>,
    pub kk: u8,
    pub salt: Vec<u8>,
}

pub enum KmError {
    UnsupportedCipher,
    BadSecret,
}

pub fn accept_km(km: &KeyMaterial, passphrase: &str) -> Result<Crypt, KmError> {
    if km.cipher != CIPHER_AES_CTR {
        return Err(KmError::UnsupportedCipher);
    }
    let kek = derive_kek(passphrase, &km.salt, km.key_len);
    let keys = unwrap_key(&kek, &km.wrapped).ok_or(KmError::BadSecret)?;
    let kk = if km.kk == KK_ODD { KK_ODD } else { KK_EVEN };
    let key = if km.kk == KK_BOTH && kk == KK_ODD { &keys[km.key_len..] } else { &keys[..km.key_len] };
    Ok(Crypt { key: key.to_vec(), kk, salt: km.salt.clone() })
}

/// Encrypt (or decrypt) a payload in place: AES-CTR with the IV made from the
/// salt and the packet's sequence number.
pub fn crypt_payload(c: &Crypt, seq: u32, payload: &mut [u8]) {
    let mut iv = [0u8; 16];
    iv[10..14].copy_from_slice(&seq.to_be_bytes());
    for (i, b) in iv.iter_mut().take(14).enumerate() {
        *b ^= c.salt.get(i).copied().unwrap_or(0);
    }
    match c.key.len() {
        16 => ctr::Ctr128BE::<aes::Aes128>::new(c.key.as_slice().into(), &iv.into()).apply_keystream(payload),
        24 => ctr::Ctr128BE::<aes::Aes192>::new(c.key.as_slice().into(), &iv.into()).apply_keystream(payload),
        32 => ctr::Ctr128BE::<aes::Aes256>::new(c.key.as_slice().into(), &iv.into()).apply_keystream(payload),
        _ => {}
    }
}

/// Key material as a caller sends it (for tests).
pub fn build_km(kk: u8, key_len: usize, salt: &[u8], wrapped: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 16];
    b[..4].copy_from_slice(&((1u32 << 28) | (KM_TYPE << 24) | (KM_SIGN << 8) | kk as u32).to_be_bytes());
    b[8] = CIPHER_AES_CTR;
    b[10] = 2; // SE: MPEG-TS/SRT
    b[14] = (salt.len() / 4) as u8;
    b[15] = (key_len / 4) as u8;
    b.extend_from_slice(salt);
    b.extend_from_slice(wrapped);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn rfc3394_test_vector() {
        let kek = hex("000102030405060708090A0B0C0D0E0F");
        let key = hex("00112233445566778899AABBCCDDEEFF");
        let wrapped = hex("1FA68B0A8112B447AEF34BD8FB5A7B829D3E862371D2CFE5");
        assert_eq!(wrap_key(&kek, &key).unwrap(), wrapped);
        assert_eq!(unwrap_key(&kek, &wrapped).unwrap(), key);
        let mut bad = wrapped.clone();
        bad[3] ^= 1;
        assert!(unwrap_key(&kek, &bad).is_none());
    }

    #[test]
    fn key_material_round_trip_and_ctr() {
        let salt = hex("00112233445566778899aabbccddeeff");
        let sek = hex("0f0e0d0c0b0a09080706050403020100");
        let kek = derive_kek("correct horse", &salt, 16);
        let km = build_km(KK_EVEN, 16, &salt, &wrap_key(&kek, &sek).unwrap());
        let parsed = parse_km(&km).unwrap();
        let c = accept_km(&parsed, "correct horse").ok().unwrap();
        assert_eq!(c.key, sek);
        assert!(matches!(accept_km(&parsed, "wrong horse"), Err(KmError::BadSecret)));
        let mut data = b"hello srt".to_vec();
        crypt_payload(&c, 77, &mut data);
        assert_ne!(&data, b"hello srt");
        crypt_payload(&c, 77, &mut data);
        assert_eq!(&data, b"hello srt");
    }
}
