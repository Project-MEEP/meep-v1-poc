//! The operating system's random source: the only one the web part can use for the address, the
//! path, the token and the secrets (spec 002 L2, I6; SHELL work order N7, F5).
//!
//! `rand::rngs::SysRng` asks the operating system on every call and can return an error. An error
//! is a start error: nothing here substitutes zeros, a generator inside the program, or an older
//! value. This is the only file in the crate that names `rand` (test `production_uses_the_system_source`).

use rand::TryRng;
use rand::rngs::{SysError, SysRng};
use std::fmt;

/// How many bytes a secret has: 32 bytes are the 256 bits the local-access document promises for
/// the session secret (more than the 128 bits F5 requires).
pub const SECRET_BYTES: usize = 32;

/// The operating system could not give random bytes. A start that gets this stops with a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomError(SysError);

impl fmt::Display for RandomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the operating system gave no random bytes: {}", self.0)
    }
}

impl std::error::Error for RandomError {}

/// Where random bytes come from. Production has one implementor, `System`; tests bring their own
/// (crate-private, so the program cannot be started with a fixed source).
pub(crate) trait Source {
    /// Fills `dst` completely, or fails without a partial result being used.
    fn fill(&mut self, dst: &mut [u8]) -> Result<(), RandomError>;
}

/// The operating system, asked on every call.
pub(crate) struct System;

impl Source for System {
    fn fill(&mut self, dst: &mut [u8]) -> Result<(), RandomError> {
        SysRng.try_fill_bytes(dst).map_err(RandomError)
    }
}

/// A value that must stay unknown to other programs. It has no `Clone`, and its `Debug` shows
/// nothing of the bytes (SEC-07). This crate does not zeroize elsewhere, so this does not either.
pub struct Secret([u8; SECRET_BYTES]);

impl Secret {
    /// A new secret from the operating system.
    pub fn generate() -> Result<Self, RandomError> {
        Self::generate_from(&mut System)
    }

    pub(crate) fn generate_from(source: &mut dyn Source) -> Result<Self, RandomError> {
        let mut bytes = [0_u8; SECRET_BYTES];
        source.fill(&mut bytes)?;
        Ok(Self(bytes))
    }

    /// The bytes, for the code that compares or encodes them.
    pub fn as_bytes(&self) -> &[u8; SECRET_BYTES] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// One random `u32` from `source`.
pub(crate) fn next_u32(source: &mut dyn Source) -> Result<u32, RandomError> {
    let mut bytes = [0_u8; 4];
    source.fill(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fails every time, as a broken operating system source would.
    struct Failing;

    impl Source for Failing {
        fn fill(&mut self, _dst: &mut [u8]) -> Result<(), RandomError> {
            Err(RandomError(SysError::UNSUPPORTED))
        }
    }

    /// Gives one byte value, over and over.
    struct Constant(u8);

    impl Source for Constant {
        fn fill(&mut self, dst: &mut [u8]) -> Result<(), RandomError> {
            dst.fill(self.0);
            Ok(())
        }
    }

    /// The number of bits the local-access document gives for the session secret ("random 256-bit
    /// session secret"), read from the document so the two cannot drift apart.
    fn bits_in_the_document() -> usize {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../specs/002-foundation/contracts/local-access.md"
        );
        let text = std::fs::read_to_string(path).expect("the local-access document");
        let before = text
            .split("-bit session secret")
            .next()
            .expect("the document names the session secret");
        let digits: String = before
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        digits.parse().expect("a number before -bit session secret")
    }

    #[test]
    fn a_secret_has_at_least_128_bits() {
        let secret = Secret::generate().expect("the system source works");
        let other = Secret::generate().expect("the system source works");
        let bits = secret.as_bytes().len() * 8;
        assert!(bits >= 128, "F5: 128 bits or more");
        assert_eq!(bits, bits_in_the_document());
        // No values in a failure's output: the secrets stay unprinted.
        assert!(secret.as_bytes() != other.as_bytes(), "two secrets differ");
    }

    #[test]
    fn a_secret_does_not_show_in_debug() {
        let secret = Secret::generate_from(&mut Constant(0xAB)).expect("constant source");
        let shown = format!("{secret:?}");
        assert_eq!(shown, "Secret(..)");
        assert!(!shown.contains("171") && !shown.to_lowercase().contains("ab"));
    }

    #[tokio::test]
    async fn a_failing_source_stops_the_start() {
        assert!(Secret::generate_from(&mut Failing).is_err());
        assert!(next_u32(&mut Failing).is_err());
        #[cfg(not(target_os = "macos"))]
        {
            use crate::address::{BindError, bind_fresh_from};
            let mut used = std::collections::HashSet::new();
            let result = bind_fresh_from(&mut Failing, &mut used).await;
            assert!(matches!(result, Err(BindError::RandomSource(_))));
            assert!(used.is_empty(), "no address was tried and none was bound");
        }
    }
}
