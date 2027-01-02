//! Meep's side of the start-up check (SEC-08; FR-052, FOUND-11): the proof that whoever answers at
//! the launch address is the Meep that wrote the launch file.
//!
//! The launch file sends a fresh random number. The answer is an HMAC-SHA-256 (RFC 2104) over a
//! fixed label, this launch's address and port, and that number, under a key that only this Meep and
//! its launch file have. The key is never sent and does nothing else. How long it lives is decided in
//! `launch.rs`, together with the launch token.
//!
//! The check of an open page (`page_check.rs`) uses the same proof, with a key and a label of its own.

use crate::random::{RandomError, Secret};
use crate::session::{SecretText, hex, value_of};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// The name of the only field of the check's form.
const NUMBER_FIELD: &str = "number";

/// The number's length: 128 bits as lowercase hex digits (SEC-08).
const NUMBER_DIGITS: usize = 32;

/// What a proof is for, as the first part of what is signed. Each purpose has its own label, so that
/// neither proof can pass for the other.
pub(crate) const LAUNCH_LABEL: &str = "meep-launch-proof-v1";
pub(crate) const PAGE_LABEL: &str = "meep-page-proof-v1";

/// The key of the proofs for one purpose: 256 bits from the operating system's random source. No
/// `Clone`, and its `Debug` shows nothing of it (SEC-07).
#[derive(Debug)]
pub(crate) struct ProofKey {
    secret: Secret,
    label: &'static str,
}

impl ProofKey {
    pub(crate) fn generate(label: &'static str) -> Result<Self, RandomError> {
        Secret::generate().map(|secret| Self { secret, label })
    }

    /// The key as the launch file or a page carries it.
    pub(crate) fn as_text(&self) -> SecretText {
        SecretText::of(&self.secret)
    }

    /// The proof for `number`, as 64 lowercase hex digits. `host` is this launch's `<ip>:<port>`.
    /// `None` cannot come up, because HMAC takes a key of any length; it would be a refusal.
    pub(crate) fn proof(&self, host: &str, number: &str) -> Option<String> {
        let message = message(self.label, host, number);
        hmac_sha256(self.secret.as_bytes(), message.as_bytes()).map(|proof| hex(&proof))
    }
}

/// What is signed: the label, the address with its port, and the number, with one space between them.
/// None of the three can hold a space, so no two launches or numbers give the same text.
fn message(label: &str, host: &str, number: &str) -> String {
    [label, host, number].join(" ")
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> Option<[u8; 32]> {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).ok()?;
    mac.update(message);
    Some(mac.finalize().into_bytes().into())
}

/// The number in a form that is exactly `number=<32 lowercase hex digits>`, and `None` for any other.
pub(crate) fn number_in(form: &[u8]) -> Option<&str> {
    let number = value_of(form, NUMBER_FIELD)?;
    let is_digit = |byte: &u8| b"0123456789abcdef".contains(byte);
    if number.len() != NUMBER_DIGITS || !number.iter().all(is_digit) {
        return None;
    }
    std::str::from_utf8(number).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Source;

    const NUMBER: &str = "000102030405060708090a0b0c0d0e0f";

    /// Gives one byte value, over and over.
    struct Constant(u8);

    impl Source for Constant {
        fn fill(&mut self, dst: &mut [u8]) -> Result<(), RandomError> {
            dst.fill(self.0);
            Ok(())
        }
    }

    /// The published examples of HMAC-SHA-256: RFC 4231, sections 4.2 and 4.3.
    #[test]
    fn the_keyed_hash_is_hmac_sha_256() {
        for (key, data, expected) in [
            (
                &[0x0b_u8; 20][..],
                &b"Hi There"[..],
                "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
            ),
            (
                &b"Jefe"[..],
                &b"what do ya want for nothing?"[..],
                "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
            ),
        ] {
            assert_eq!(hex(&hmac_sha256(key, data).unwrap()), expected);
        }
    }

    /// The text that is signed, written out from the contract (`local-access.md`, "Start-up check").
    #[test]
    fn the_label_the_address_the_port_and_the_number_are_signed() {
        for (label, expected) in [
            (
                LAUNCH_LABEL,
                "meep-launch-proof-v1 127.1.2.3:4567 000102030405060708090a0b0c0d0e0f",
            ),
            (
                PAGE_LABEL,
                "meep-page-proof-v1 127.1.2.3:4567 000102030405060708090a0b0c0d0e0f",
            ),
        ] {
            assert_eq!(message(label, "127.1.2.3:4567", NUMBER), expected);
        }
    }

    /// The whole proof for a made-up key of 32 bytes 0xab. The expected value was calculated outside
    /// Meep, with Python's `hmac` module, over the text the test above writes out.
    #[test]
    fn a_proof_is_the_keyed_hash_in_lowercase_hex() {
        let key = ProofKey {
            secret: Secret::generate_from(&mut Constant(0xab)).unwrap(),
            label: LAUNCH_LABEL,
        };
        assert_eq!(
            key.proof("127.1.2.3:4567", NUMBER).unwrap(),
            "dd89e03ff690fba869de916ff91177f87f19cc7907cfd0ff986ac8399bcc5ebb"
        );
    }

    #[test]
    fn only_32_lowercase_hex_digits_are_a_number() {
        let right = format!("number={NUMBER}");
        assert_eq!(number_in(right.as_bytes()), Some(NUMBER));
        for wrong in [
            String::new(),
            "number=".to_string(),
            NUMBER.to_string(),
            format!("number={}", &NUMBER[1..]),
            format!("{right}0"),
            format!("{right}\n"),
            format!("{right}&a=1"),
            format!("a=1&{right}"),
            format!("Number={NUMBER}"),
            format!("number={}", NUMBER.to_uppercase()),
            format!("number={}g", &NUMBER[1..]),
            format!("number= {}", &NUMBER[1..]),
        ] {
            assert_eq!(number_in(wrong.as_bytes()), None, "{wrong:?}");
        }
        let not_text = [&b"number="[..], &[0xff; 32]].concat();
        assert_eq!(number_in(&not_text), None, "bytes that are not text");
    }
}
