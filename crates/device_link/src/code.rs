// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! The two codes a session is opened with, and the keys they become.
//!
//! - The QR code carries a [`Secret`] of 256 random bits, seen only optically.
//!   The pre-shared key is `blake3::derive_key(QR_KEY_CONTEXT, secret)`.
//! - The typed code ([`TypedCode`]) is twenty characters of Crockford's base 32,
//!   100 random bits, for two computers where neither has a camera. It is
//!   stretched to the pre-shared key with Argon2id ([`TypedCode::key`]; memory
//!   19 MiB, 2 passes, 1 lane, the parameters OWASP recommends): a pre-shared-key
//!   handshake can be attacked offline from what a device that pretends to be the
//!   host receives, and 100 random bits, each guess made that slow, are out of
//!   reach of such an attack, where a short code would need a password-authenticated
//!   exchange instead.
//!
//! Both are single use: a session has its own, and it ends after one exchange.

use crate::LinkError;
use zeroize::Zeroizing;

/// The context the QR code's secret is turned into the pre-shared key with.
pub const QR_KEY_CONTEXT: &str = "skribisto-link 1 qr-code pre-shared key";

/// The salt the typed code is stretched with. Fixed: the code itself is random and
/// single use, so there is nothing to precompute against.
pub const TYPED_KEY_SALT: &[u8] = b"skribisto-link 1 typed-code pre-shared key";

/// How many characters a typed code has.
pub const TYPED_CODE_CHARS: usize = 20;

/// Crockford's base 32: no I, L, O, U, so nothing reads as another character.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// RFC 4648 base 32, in the QR code's payload.
const RFC4648: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// A pre-shared key, wiped when dropped.
pub type Psk = Zeroizing<[u8; 32]>;

/// The 256-bit secret the QR code carries. Wiped when dropped; its debug text
/// does not show it.
#[derive(Clone)]
pub struct Secret(Zeroizing<[u8; 32]>);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Secret {
    /// A new secret from the system's random source.
    pub fn generate() -> Result<Self, LinkError> {
        Ok(Secret(Zeroizing::new(crate::random_bytes::<32>()?)))
    }

    /// As the payload writes it: 52 characters of RFC 4648 base 32, no padding.
    pub(crate) fn to_text(&self) -> Zeroizing<String> {
        Zeroizing::new(base32_encode(&self.0[..]))
    }

    /// The secret written by [`Secret::to_text`].
    pub(crate) fn from_text(text: &str) -> Result<Self, LinkError> {
        let bytes = Zeroizing::new(base32_decode(text).ok_or(LinkError::NotACode {
            why: "the secret is not base 32",
        })?);
        let array: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| LinkError::NotACode {
                why: "the secret is not 256 bits",
            })?;
        Ok(Secret(Zeroizing::new(array)))
    }

    /// A value derived from the secret under `context`: one-way, so it says nothing
    /// of the secret.
    pub(crate) fn derived(&self, context: &str) -> [u8; 32] {
        blake3::derive_key(context, &self.0[..])
    }

    /// The pre-shared key of a session opened with the QR code.
    pub fn key(&self) -> Psk {
        Zeroizing::new(blake3::derive_key(QR_KEY_CONTEXT, &self.0[..]))
    }
}

/// The code typed on a computer with no camera: twenty characters of Crockford's
/// base 32, 100 random bits. Held in its canonical form (upper case, no
/// separators), wiped when dropped; its debug text does not show it.
#[derive(Clone)]
pub struct TypedCode(Zeroizing<String>);

impl std::fmt::Debug for TypedCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TypedCode(..)")
    }
}

impl TypedCode {
    /// A new code from the system's random source.
    pub fn generate() -> Result<Self, LinkError> {
        // Each byte's five low bits: 256 is a multiple of 32, so each character is
        // drawn uniformly.
        let bytes = Zeroizing::new(crate::random_bytes::<TYPED_CODE_CHARS>()?);
        let code: String = bytes
            .iter()
            .map(|b| CROCKFORD[usize::from(b & 31)] as char)
            .collect();
        Ok(TypedCode(Zeroizing::new(code)))
    }

    /// The code as a writer typed it: case, spaces and hyphens do not matter, and
    /// `O` reads as `0`, `I` and `L` as `1`, as Crockford's base 32 reads them.
    pub fn parse(typed: &str) -> Result<Self, LinkError> {
        let mut code = Zeroizing::new(String::with_capacity(TYPED_CODE_CHARS));
        for c in typed.chars() {
            let c = match c.to_ascii_uppercase() {
                ' ' | '-' | '\t' => continue,
                'O' => '0',
                'I' | 'L' => '1',
                c => c,
            };
            if !c.is_ascii() || !CROCKFORD.contains(&(c as u8)) {
                return Err(LinkError::NotACode {
                    why: "a character of the code is not one a code holds",
                });
            }
            code.push(c);
        }
        if code.len() != TYPED_CODE_CHARS {
            return Err(LinkError::NotACode {
                why: "a code is twenty characters",
            });
        }
        Ok(TypedCode(code))
    }

    /// As it is shown: five groups of four, joined by hyphens.
    pub fn shown(&self) -> Zeroizing<String> {
        let mut shown = Zeroizing::new(String::with_capacity(TYPED_CODE_CHARS + 4));
        for (i, c) in self.0.chars().enumerate() {
            if i > 0 && i % 4 == 0 {
                shown.push('-');
            }
            shown.push(c);
        }
        shown
    }

    /// The pre-shared key of a session opened with the typed code: the code
    /// stretched with Argon2id (see the module note).
    pub fn key(&self) -> Result<Psk, LinkError> {
        let params = argon2::Params::new(
            argon2::Params::DEFAULT_M_COST,
            argon2::Params::DEFAULT_T_COST,
            argon2::Params::DEFAULT_P_COST,
            Some(32),
        )
        .map_err(|e| LinkError::Noise(format!("stretching the code: {e}")))?;
        let argon =
            argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
        let mut key = Zeroizing::new([0u8; 32]);
        argon
            .hash_password_into(self.0.as_bytes(), TYPED_KEY_SALT, &mut key[..])
            .map_err(|e| LinkError::Noise(format!("stretching the code: {e}")))?;
        Ok(key)
    }
}

/// RFC 4648 base 32, upper case, no padding.
pub(crate) fn base32_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(RFC4648[((buffer >> bits) & 31) as usize] as char);
        }
        buffer &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(RFC4648[((buffer << (5 - bits)) & 31) as usize] as char);
    }
    out
}

/// What [`base32_encode`] wrote, `None` for anything else: a character outside the
/// alphabet, lower case included, or bits left over that are not zero.
pub(crate) fn base32_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for c in text.bytes() {
        let value = RFC4648.iter().position(|&a| a == c)? as u32;
        buffer = (buffer << 5) | value;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
        buffer &= (1 << bits) - 1;
    }
    // What is left must be the zero padding of the last character, under a byte.
    (bits < 5 && buffer == 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base32_reads_back_and_refuses_anything_else() {
        for len in 0..40 {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let text = base32_encode(&bytes);
            assert_eq!(base32_decode(&text), Some(bytes), "{text}");
        }
        assert_eq!(base32_encode(b"foobar"), "MZXW6YTBOI");
        assert_eq!(base32_decode("mzxw6ytboi"), None);
        assert_eq!(base32_decode("MZXW6YTBO1"), None);
        // A last character whose unused bits are not zero is no encoding.
        assert_eq!(base32_decode("MZXW6YTBOJ"), None);
    }

    #[test]
    fn a_secret_is_256_bits_and_reads_back_from_its_text() {
        let secret = Secret::generate().unwrap();
        let text = secret.to_text();
        assert_eq!(text.len(), 52);
        let back = Secret::from_text(&text).unwrap();
        assert_eq!(*back.key(), *secret.key());
        assert!(Secret::from_text("MZXW6YTBOI").is_err());
        assert_ne!(*Secret::generate().unwrap().key(), *secret.key());
        assert_eq!(format!("{secret:?}"), "Secret(..)");
    }

    /// The typed code path: what is shown reads back, however it is typed, and
    /// only a code of twenty characters of the alphabet reads.
    #[test]
    fn a_typed_code_reads_back_however_it_is_typed() {
        let code = TypedCode::generate().unwrap();
        let shown = code.shown();
        assert_eq!(shown.len(), 24);
        assert_eq!(shown.matches('-').count(), 4);
        let typed = shown.to_lowercase().replace('-', " ");
        let back = TypedCode::parse(&typed).unwrap();
        assert_eq!(*back.0, *code.0);
        assert_eq!(*back.key().unwrap(), *code.key().unwrap());

        let read = TypedCode::parse("o1il-abcd-efgh-jkmn-pqrs").unwrap();
        assert_eq!(&*read.0, "0111ABCDEFGHJKMNPQRS");
        for wrong in [
            "",
            "ABCD",
            "ABCD-EFGH-JKMN-PQRS-TVWXY",
            "ABCD-EFGH-JKMN-PQRS-TVWU",
            "ABCD-EFGH-JKMN-PQRS-TVW!",
        ] {
            let e = TypedCode::parse(wrong).unwrap_err();
            assert!(matches!(e, LinkError::NotACode { .. }), "{wrong}: {e}");
            // A code that does not read is never quoted.
            if !wrong.is_empty() {
                assert!(!e.to_string().contains(wrong), "{e}");
            }
        }
        assert_eq!(format!("{code:?}"), "TypedCode(..)");
    }

    #[test]
    fn two_typed_codes_one_character_apart_give_two_keys() {
        let a = TypedCode::parse("0000-0000-0000-0000-0000").unwrap();
        let b = TypedCode::parse("0000-0000-0000-0000-0001").unwrap();
        assert_ne!(*a.key().unwrap(), *b.key().unwrap());
    }
}
