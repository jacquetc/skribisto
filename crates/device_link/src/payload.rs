// SPDX-License-Identifier: GPL-3.0-only
// SPDX-FileCopyrightText: 2026 Cyril Jacquet

//! What the QR code holds:
//!
//! ```text
//! skribisto-link:1?a=192.168.1.20,fd12::5&p=41234&k=<52 characters>&n=the%20desk
//! ```
//!
//! - `a`: the host's addresses, comma-separated, IPv6 without brackets;
//! - `p`: the port;
//! - `k`: the session's [`Secret`], RFC 4648 base 32 without padding;
//! - `n`: the host's label, percent-encoded UTF-8 (may be empty).
//!
//! The four keys appear once each; a key this version does not know is skipped, so a
//! later version may add one. All the text but the secret, unknown fields included,
//! is bound into the handshake's prologue (`Payload::binding`), with a value derived
//! from the secret; the secret is also the pre-shared key. A QR code altered on the
//! way opens nothing, and a device that does not hold the secret cannot answer the
//! guest's first message even when the rest of the text could be guessed from the
//! connection alone (one address and no label).

use crate::LinkError;
use crate::code::Secret;
use std::net::IpAddr;
use zeroize::Zeroizing;

/// What the payload starts with: the scheme and the version.
pub const PREFIX: &str = "skribisto-link:1?";

/// The scheme of every version.
const SCHEME: &str = "skribisto-link:";

/// The longest payload read. What [`Payload::new`] writes is always shorter: at
/// most [`MAX_ADDRESSES`] addresses of 39 characters, a 52-character secret, a port,
/// and a label of [`crate::MAX_LABEL_CHARS`] characters of at most 4 bytes each,
/// each byte at most 3 characters once percent-encoded: under 1 200 characters, well
/// inside what one QR code holds at level M (2 331 bytes).
pub const MAX_PAYLOAD_CHARS: usize = 2048;

/// The most addresses a payload names. The host names its likeliest first, and
/// no more than this.
pub const MAX_ADDRESSES: usize = 8;

/// A session's QR code. Its debug text does not show the secret.
#[derive(Clone)]
pub struct Payload {
    pub addresses: Vec<IpAddr>,
    pub port: u16,
    pub secret: Secret,
    pub label: String,
    /// Its text without the secret, as written or as read.
    text_without_secret: Vec<u8>,
}

impl std::fmt::Debug for Payload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Payload")
            .field("addresses", &self.addresses)
            .field("port", &self.port)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

impl Payload {
    /// The payload of a session: at most [`MAX_ADDRESSES`] of `addresses`, the
    /// first ones, and `label` cleaned ([`crate::clean_label`]). Whatever it is
    /// given, its text reads back with [`Payload::parse`].
    pub fn new(
        mut addresses: Vec<IpAddr>,
        port: u16,
        secret: Secret,
        label: &str,
    ) -> Result<Self, LinkError> {
        addresses.truncate(MAX_ADDRESSES);
        if addresses.is_empty() || port == 0 {
            return Err(LinkError::NoPrivateAddress);
        }
        let mut payload = Payload {
            addresses,
            port,
            secret,
            label: crate::clean_label(label),
            text_without_secret: Vec::new(),
        };
        payload.text_without_secret = without_secret(&payload.to_text());
        Ok(payload)
    }

    /// The text of the QR code. Wiped when dropped: it holds the secret. Written
    /// into a buffer made large enough at once, so no copy of it is left behind by
    /// a buffer that grew.
    pub fn to_text(&self) -> Zeroizing<String> {
        let mut text = Zeroizing::new(String::with_capacity(MAX_PAYLOAD_CHARS));
        text.push_str(PREFIX);
        text.push_str("a=");
        for (i, a) in self.addresses.iter().enumerate() {
            if i > 0 {
                text.push(',');
            }
            text.push_str(&a.to_string());
        }
        text.push_str("&p=");
        text.push_str(&self.port.to_string());
        text.push_str("&k=");
        text.push_str(&self.secret.to_text());
        text.push_str("&n=");
        text.push_str(&percent_encode(&self.label));
        text
    }

    /// What the handshake's prologue binds of the payload: the text as written or
    /// as read, without the secret (`k`), then a zero byte and
    /// `blake3::derive_key(PROLOGUE_CONTEXT, secret)`. Every field is bound as it
    /// came, a field this version does not know included: an address, a port, a
    /// label or anything else altered on the way gives two bindings, and the
    /// handshake fails.
    ///
    /// The derived value is what makes message 2 impossible to form for a device
    /// that does not hold the secret: without it, a payload with one address and no
    /// label would be entirely known to whatever takes the connection. It costs
    /// nothing: the secret is 256 bits, so the value, which message 1's tag lets a
    /// listener test guesses of, cannot be guessed. (The typed code gets no such
    /// value: 100 bits, stretched, would then be open to offline guessing by anyone
    /// who merely listened.)
    pub(crate) fn binding(&self) -> Vec<u8> {
        let mut out = self.text_without_secret.clone();
        out.push(0);
        out.extend_from_slice(&self.secret.derived(PROLOGUE_CONTEXT));
        out
    }

    /// The payload in `text`, as [`Payload::to_text`] writes it. A text that is not
    /// one is [`LinkError::NotACode`]; one of another version of the exchange is
    /// [`LinkError::OtherVersion`]. Spaces around the text are not part of it.
    pub fn parse(text: &str) -> Result<Self, LinkError> {
        let text = text.trim();
        if text.len() > MAX_PAYLOAD_CHARS {
            return Err(LinkError::NotACode {
                why: "the text is too long to be a code",
            });
        }
        let Some(query) = text.strip_prefix(PREFIX) else {
            if text.starts_with(SCHEME) {
                return Err(LinkError::OtherVersion);
            }
            return Err(LinkError::NotACode {
                why: "the text is not a code of this program",
            });
        };
        let mut addresses = None;
        let mut port = None;
        let mut secret = None;
        let mut label = None;
        let not = |why| LinkError::NotACode { why };
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').ok_or(not("a field has no value"))?;
            let twice = || not("a field is given twice");
            match key {
                "a" => {
                    if addresses.is_some() {
                        return Err(twice());
                    }
                    let list = value
                        .split(',')
                        .map(|a| {
                            a.parse::<IpAddr>()
                                .map_err(|_| not("an address does not read"))
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    if list.is_empty() || list.len() > MAX_ADDRESSES {
                        return Err(not("the code names no address, or too many"));
                    }
                    addresses = Some(list);
                }
                "p" => {
                    if port.is_some() {
                        return Err(twice());
                    }
                    let p: u16 = value.parse().map_err(|_| not("the port does not read"))?;
                    if p == 0 {
                        return Err(not("the port does not read"));
                    }
                    port = Some(p);
                }
                "k" => {
                    if secret.is_some() {
                        return Err(twice());
                    }
                    secret = Some(Secret::from_text(value)?);
                }
                "n" => {
                    if label.is_some() {
                        return Err(twice());
                    }
                    let decoded = percent_decode(value).ok_or(not("the label does not read"))?;
                    label = Some(crate::clean_label(&decoded));
                }
                // A field of a later version: not read, but bound into the prologue
                // with the rest (see `binding`).
                _ => {}
            }
        }
        Ok(Payload {
            addresses: addresses.ok_or(not("the code names no address"))?,
            port: port.ok_or(not("the code names no port"))?,
            secret: secret.ok_or(not("the code holds no secret"))?,
            label: label.unwrap_or_default(),
            text_without_secret: without_secret(text),
        })
    }
}

/// The context the value bound into the QR code's prologue is derived with.
pub const PROLOGUE_CONTEXT: &str = "skribisto-link 1 qr-code prologue";

/// `text` without its `k` field.
fn without_secret(text: &str) -> Vec<u8> {
    let (head, query) = text.split_at(text.find('?').map_or(text.len(), |i| i + 1));
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.starts_with("k="))
        .collect();
    let mut out = head.as_bytes().to_vec();
    out.extend_from_slice(kept.join("&").as_bytes());
    out
}

/// `text` with every byte other than `A–Z a–z 0–9 - _ . ~` written `%XX`.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What [`percent_encode`] wrote; `None` for a broken escape or bytes that are not
/// UTF-8.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                let hex = text.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'&' | b'=' => return None,
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn a_payload(label: &str) -> Payload {
        Payload::new(
            vec!["192.168.1.20".parse().unwrap(), "fd12::5".parse().unwrap()],
            41234,
            Secret::generate().unwrap(),
            label,
        )
        .unwrap()
    }

    #[test]
    fn a_payload_reads_back_whatever_its_label_holds() {
        for label in [
            "",
            "the desk",
            "Tavi's laptop & co = 100%",
            "écritoire 書斎",
        ] {
            let payload = a_payload(label);
            let text = payload.to_text();
            assert!(text.starts_with(PREFIX));
            let back = Payload::parse(&text).unwrap();
            assert_eq!(back.addresses, payload.addresses);
            assert_eq!(back.port, 41234);
            assert_eq!(back.label, label);
            assert_eq!(*back.secret.key(), *payload.secret.key());
            assert_eq!(back.binding(), payload.binding());
        }
        // About the 120 characters the design counts on, for one address.
        let one = Payload::new(
            vec!["192.168.1.20".parse().unwrap()],
            41234,
            Secret::generate().unwrap(),
            "the desk",
        )
        .unwrap();
        assert!(one.to_text().len() < 130, "{}", one.to_text().as_str());
    }

    #[test]
    fn anything_else_is_not_a_code_and_never_quoted() {
        let good = a_payload("x").to_text();
        let key_part = good
            .split("k=")
            .nth(1)
            .unwrap()
            .split('&')
            .next()
            .unwrap()
            .to_string();
        let cases = [
            "".to_string(),
            "https://example.org".to_string(),
            good.replace("p=41234", "p=0"),
            good.replace("p=41234", "p=99999"),
            good.replace("a=192.168.1.20", "a=192.168.1"),
            good.replace(&key_part, "AAAA"),
            format!("{}&k={key_part}", good.as_str()),
            good.replace("&n=x", "&n=%E9"),
            good.replace("&n=x", "&n=%G1"),
            "x".repeat(3000),
        ];
        for text in cases {
            let e = Payload::parse(&text).unwrap_err();
            assert!(matches!(e, LinkError::NotACode { .. }), "{text}: {e}");
            assert!(!e.to_string().contains(&key_part), "{e}");
        }
        assert!(matches!(
            Payload::parse("skribisto-link:2?a=1"),
            Err(LinkError::OtherVersion)
        ));
        assert!(!format!("{:?}", a_payload("x")).contains(&key_part));
    }

    /// A field a later version adds is read past, and bound: the payload with it is
    /// not the payload without it.
    #[test]
    fn a_field_of_a_later_version_is_skipped_and_bound() {
        let good = a_payload("x");
        let later = Payload::parse(&format!("{}&z=later", good.to_text().as_str())).unwrap();
        assert_eq!(later.addresses, good.addresses);
        assert_ne!(later.binding(), good.binding());
        let text_of = |p: &Payload| p.binding().split(|b| *b == 0).next().unwrap().to_vec();
        assert!(!text_of(&good).windows(2).any(|w| w == b"k="));
        // The secret's derived value follows the text, after a zero byte.
        assert_eq!(good.binding().len(), text_of(&good).len() + 1 + 32);
        let text_part = later.binding().split(|b| *b == 0).next().unwrap().to_vec();
        assert!(text_part.ends_with(b"&z=later"));
    }

    fn an_address() -> impl Strategy<Value = IpAddr> {
        prop_oneof![
            any::<[u8; 4]>().prop_map(IpAddr::from),
            any::<[u16; 8]>().prop_map(IpAddr::from),
        ]
    }

    proptest! {
        /// Whatever a host has (any number of addresses, of either kind, any label),
        /// the payload it writes reads back, as the same payload, and fits one QR code.
        #[test]
        fn every_payload_a_host_writes_reads_back(
            addresses in proptest::collection::vec(an_address(), 1..20),
            port in 1u16..,
            label in "\\PC{0,200}",
        ) {
            let payload = Payload::new(addresses.clone(), port, Secret::generate().unwrap(), &label).unwrap();
            let text = payload.to_text();
            prop_assert!(text.len() <= MAX_PAYLOAD_CHARS);
            let back = Payload::parse(&text).unwrap();
            prop_assert_eq!(&back.addresses, &addresses[..addresses.len().min(MAX_ADDRESSES)].to_vec());
            prop_assert_eq!(back.port, port);
            prop_assert_eq!(&back.label, &crate::clean_label(&label));
            prop_assert_eq!(back.binding(), payload.binding());
            prop_assert!(crate::QrMatrix::of(&text).is_ok());
        }
    }
}
