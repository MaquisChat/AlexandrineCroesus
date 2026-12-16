//! Sub-keys of the data key, key B from the recovery key, and the two wrapped copies of the
//! data key. Each wrap is bound to the header values it depends on, so a changed header
//! fails to unwrap (docs/design.md section 9.2).
// The header (task 1.3b) and the vault functions (task 1.6b) are the first users outside tests;
// once every item here is used, this expectation is unfulfilled and must be removed.
#![cfg_attr(
    not(test),
    expect(dead_code, reason = "first used outside tests by tasks 1.3b and 1.6b")
)]

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use super::kdf::KdfParams;
use super::secret::{SecretBytes, random_array};
use super::{VaultId, VaultKind};
use crate::error::Result;

/// The first field of both wraps' associated data.
const WRAP_LABEL: &[u8] = b"croesus/v1/wrap";
/// The HKDF info that turns the recovery key into key B.
const RECOVERY_WRAP_LABEL: &[u8] = b"croesus/v1/recovery-wrap";
/// Which of the two wraps: the passphrase's (key A) or the recovery key's (key B).
const BY_PASSPHRASE: u8 = 0x01;
const BY_RECOVERY_KEY: u8 = 0x02;
/// The hashing that turns the passphrase into key A, as the header and the associated data name it.
pub(crate) const KDF_ALGORITHM: &str = "argon2id";
/// Argon2 version 0x13, the only one used.
pub(crate) const ARGON2_VERSION: u32 = 19;
/// How the recovery key becomes key B, as the header and the associated data name it.
pub(crate) const RECOVERY_ALGORITHM: &str = "hkdf-sha256";

/// Appends `field` to `out` with its length in front, as 4 big-endian bytes.
pub(crate) fn lp(out: &mut Vec<u8>, field: &[u8]) {
    let len = u32::try_from(field.len()).expect("every bound field is far shorter than 4 GiB");
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(field);
}

/// What a sub-key of the data key is for. Each purpose has its own label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    Database,
    HeaderCheck,
    Backup,
}

impl Purpose {
    fn label(self) -> &'static [u8] {
        match self {
            Purpose::Database => b"croesus/v1/database",
            Purpose::HeaderCheck => b"croesus/v1/header-check",
            Purpose::Backup => b"croesus/v1/backup",
        }
    }
}

/// The sub-key for `purpose`: HKDF-SHA256 of the data key, salted with the vault id.
pub(crate) fn subkey(
    data_key: &SecretBytes<32>,
    id: &VaultId,
    purpose: Purpose,
) -> SecretBytes<32> {
    hkdf_sha256(&id.0, data_key.expose(), purpose.label())
}

/// Key B: HKDF-SHA256 of the recovery key with the recovery salt.
pub(crate) fn derive_key_b(recovery_key: &[u8; 32], salt: &[u8; 16]) -> SecretBytes<32> {
    hkdf_sha256(salt, recovery_key, RECOVERY_WRAP_LABEL)
}

fn hkdf_sha256(salt: &[u8], key: &[u8], info: &[u8]) -> SecretBytes<32> {
    let mut out = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(Some(salt), key)
        .expand(info, &mut out[..])
        .expect("32 bytes is within HKDF-SHA256's limit of 8,160");
    SecretBytes::from_array(*out)
}

/// The associated data of the passphrase wrap: the format, the vault, its kind and every
/// hashing setting that turns the passphrase into key A. 121 bytes.
pub(crate) fn aad_passphrase(
    format: u32,
    id: &VaultId,
    kind: VaultKind,
    kdf: &KdfParams,
    salt: &[u8; 16],
) -> Vec<u8> {
    let mut out = aad_start(format, id, kind, BY_PASSPHRASE);
    lp(&mut out, KDF_ALGORITHM.as_bytes());
    lp(&mut out, &ARGON2_VERSION.to_be_bytes());
    lp(&mut out, &kdf.memory_kib.to_be_bytes());
    lp(&mut out, &kdf.passes.to_be_bytes());
    lp(&mut out, &kdf.lanes.to_be_bytes());
    lp(&mut out, salt);
    out
}

/// The associated data of the recovery wrap: the format, the vault, its kind and how the
/// recovery key becomes key B. 120 bytes.
pub(crate) fn aad_recovery(format: u32, id: &VaultId, kind: VaultKind, salt: &[u8; 16]) -> Vec<u8> {
    let mut out = aad_start(format, id, kind, BY_RECOVERY_KEY);
    lp(&mut out, RECOVERY_ALGORITHM.as_bytes());
    lp(&mut out, RECOVERY_WRAP_LABEL);
    lp(&mut out, salt);
    out
}

fn aad_start(format: u32, id: &VaultId, kind: VaultKind, by: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(121);
    lp(&mut out, WRAP_LABEL);
    lp(&mut out, &format.to_be_bytes());
    lp(&mut out, &id.0);
    lp(&mut out, &[kind.byte()]);
    lp(&mut out, &[by]);
    out
}

/// A wrapped copy of the data key: XChaCha20-Poly1305, 32 bytes of key and 16 of tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wrapped {
    pub nonce: [u8; 24],
    pub ciphertext: [u8; 48],
}

/// Wraps the data key under `key`, bound to `aad`, with a fresh random nonce.
pub(crate) fn wrap(
    key: &SecretBytes<32>,
    data_key: &SecretBytes<32>,
    aad: &[u8],
) -> Result<Wrapped> {
    Ok(wrap_with_nonce(key, data_key, aad, random_array::<24>()?))
}

/// Wraps the data key under `key`, bound to `aad`, with the nonce given.
pub(crate) fn wrap_with_nonce(
    key: &SecretBytes<32>,
    data_key: &SecretBytes<32>,
    aad: &[u8],
    nonce: [u8; 24],
) -> Wrapped {
    let sealed = XChaCha20Poly1305::new(key.expose().into())
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: data_key.expose(),
                aad,
            },
        )
        .expect("XChaCha20-Poly1305 seals 32 bytes without error");
    let mut ciphertext = [0; 48];
    ciphertext.copy_from_slice(&sealed);
    Wrapped { nonce, ciphertext }
}

/// The data key, or `None` if `key` is wrong or anything bound in `aad`, the nonce or the
/// ciphertext differs from what was wrapped.
pub(crate) fn unwrap(
    key: &SecretBytes<32>,
    wrapped: &Wrapped,
    aad: &[u8],
) -> Option<SecretBytes<32>> {
    let opened = Zeroizing::new(
        XChaCha20Poly1305::new(key.expose().into())
            .decrypt(
                &XNonce::from(wrapped.nonce),
                Payload {
                    msg: &wrapped.ciphertext,
                    aad,
                },
            )
            .ok()?,
    );
    let mut out = Zeroizing::new([0; 32]);
    if opened.len() != out.len() {
        return None;
    }
    out.copy_from_slice(&opened);
    Some(SecretBytes::from_array(*out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::secret::{from_hex, to_hex};
    use crate::vault::testkit::seq;

    fn id() -> VaultId {
        VaultId(seq(0x00))
    }
    fn dk() -> SecretBytes<32> {
        SecretBytes::from_array(seq(0x40))
    }
    fn sha(b: &[u8]) -> String {
        to_hex(&<sha2::Sha256 as sha2::Digest>::digest(b))
    }

    #[test]
    fn associated_data_known_answers() {
        let p = aad_passphrase(1, &id(), VaultKind::Invented, &KdfParams::FLOOR, &seq(0x10));
        assert_eq!(p.len(), 121);
        assert_eq!(
            sha(&p),
            "0d436a1871b0b6f461c67348d0ee548749e11b8230378ba91fa352fc67395ba4"
        );
        assert!(p.starts_with(&[
            0, 0, 0, 15, b'c', b'r', b'o', b'e', b's', b'u', b's', b'/', b'v', b'1', b'/', b'w',
            b'r', b'a', b'p', 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 16
        ]));
        let r = aad_recovery(1, &id(), VaultKind::Invented, &seq(0x20));
        assert_eq!(r.len(), 120);
        assert_eq!(
            sha(&r),
            "0170c9b7a96aed8b92794ce0d9c62fb9c8e0214b4a3291e818bf25cd07569667"
        );
    }

    #[test]
    fn sub_keys_known_answers() {
        assert_eq!(
            to_hex(subkey(&dk(), &id(), Purpose::Database).expose()),
            "caa95dbf7be3522c2948ab09cf712c732684eb2fdd910e1f68268c983a68447e"
        );
        assert_eq!(
            to_hex(subkey(&dk(), &id(), Purpose::HeaderCheck).expose()),
            "fb6f1fcff7d8b96747091f985686e280bb690bc1fca85770e59507cb6631794d"
        );
        assert_eq!(
            to_hex(subkey(&dk(), &id(), Purpose::Backup).expose()),
            "5264288515a28498b2d0eace301c5580f5d1434931879ea0e96990b80227582f"
        );
        assert_eq!(
            to_hex(derive_key_b(&seq(0x60), &seq(0x20)).expose()),
            "932fa549c1e5159d892e8cc6823941fa4dca9d6d0cc42237dad00de9e4c1f784"
        );
    }

    #[test]
    fn wraps_known_answers() {
        // Key A for K is the known answer of task 1.2.
        let a = SecretBytes::from_array(
            from_hex("342d29cfd10c3e96f53760475b325fac1e179a6253deff9fec5f514d4be0bcf0")
                .unwrap()
                .try_into()
                .unwrap(),
        );
        let w = wrap_with_nonce(
            &a,
            &dk(),
            &aad_passphrase(1, &id(), VaultKind::Invented, &KdfParams::FLOOR, &seq(0x10)),
            seq(0x80),
        );
        assert_eq!(
            to_hex(&w.ciphertext),
            "3d7fd4b86f3fb4726161ebd55be725bae185ad5ad07c6364fd0d09732623a62bfa44b39427a9f4697830a9995a279edb"
        );
        let w = wrap_with_nonce(
            &derive_key_b(&seq(0x60), &seq(0x20)),
            &dk(),
            &aad_recovery(1, &id(), VaultKind::Invented, &seq(0x20)),
            seq(0xa0),
        );
        assert_eq!(
            to_hex(&w.ciphertext),
            "9af724de873629c2f9f6549e64a3ec8bd1efb7caccca14942a56d9a473e87078ea4eb277cee16bb77c82613554818f6a"
        );
    }

    #[test]
    fn unwrap_fails_when_any_bound_value_changes() {
        let f = KdfParams::FLOOR;
        let k = aad_passphrase(1, &id(), VaultKind::Invented, &f, &seq(0x10));
        let key = SecretBytes::from_array(seq(0xc0));
        let w = wrap(&key, &dk(), &k).unwrap();
        for changed in [
            aad_passphrase(2, &id(), VaultKind::Invented, &f, &seq(0x10)),
            aad_passphrase(1, &VaultId(seq(0x01)), VaultKind::Invented, &f, &seq(0x10)),
            aad_passphrase(1, &id(), VaultKind::Real, &f, &seq(0x10)),
            aad_passphrase(
                1,
                &id(),
                VaultKind::Invented,
                &KdfParams {
                    memory_kib: 65_537,
                    ..f
                },
                &seq(0x10),
            ),
            aad_passphrase(
                1,
                &id(),
                VaultKind::Invented,
                &KdfParams { passes: 4, ..f },
                &seq(0x10),
            ),
            aad_passphrase(
                1,
                &id(),
                VaultKind::Invented,
                &KdfParams { lanes: 5, ..f },
                &seq(0x10),
            ),
            aad_passphrase(1, &id(), VaultKind::Invented, &f, &seq(0x11)),
            aad_recovery(1, &id(), VaultKind::Invented, &seq(0x20)),
        ] {
            assert!(unwrap(&key, &w, &changed).is_none());
        }
        assert!(unwrap(&SecretBytes::from_array(seq(0xc1)), &w, &k).is_none());
        for byte in 0..24 {
            let mut flipped = w.clone();
            flipped.nonce[byte] ^= 0x01;
            assert!(unwrap(&key, &flipped, &k).is_none());
        }
        for byte in 0..48 {
            let mut flipped = w.clone();
            flipped.ciphertext[byte] ^= 0x01;
            assert!(unwrap(&key, &flipped, &k).is_none());
        }
        assert_eq!(unwrap(&key, &w, &k).unwrap().expose(), &seq::<32>(0x40));
    }

    #[test]
    fn vault_id_shows_as_32_lower_case_hex_digits() {
        assert_eq!(id().to_string(), "000102030405060708090a0b0c0d0e0f");
        assert_eq!(VaultId([0xab; 16]).to_string(), "ab".repeat(16));
    }

    #[test]
    fn two_wraps_of_the_same_key_use_different_nonces() {
        let key = SecretBytes::from_array(seq(0xc0));
        let aad = aad_passphrase(1, &id(), VaultKind::Invented, &KdfParams::FLOOR, &seq(0x10));
        let (first, second) = (
            wrap(&key, &dk(), &aad).unwrap(),
            wrap(&key, &dk(), &aad).unwrap(),
        );
        assert_ne!(first.nonce, second.nonce);
    }
}
