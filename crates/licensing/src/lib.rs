//! Offline licensing: Ed25519-signed license tokens, edition entitlements and
//! a time-limited evaluation.
//!
//! Only the *public* verification key is ever part of the application. It is
//! injected at build time through `FLOORCONVERT_LICENSE_PUBLIC_KEY`; the
//! private key stays with the vendor and must never enter the repository.
//!
//! A token is `FCL1.<payload>.<signature>` with both parts URL-safe base64.
//! This protects against forged licenses. It does not, and cannot, stop a
//! determined user from patching the binary or resetting the evaluation.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::{Signature, Signer, SigningKey};

pub use ed25519_dalek::VerifyingKey;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const PREFIX: &str = "FCL1";
/// Proposed evaluation length; a commercial decision for the owner.
pub const TRIAL_DAYS: u64 = 30;
const DAY: u64 = 86_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    Trial,
    Professional,
    Studio,
}

/// What an edition may do. Exported geometry is never altered or degraded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Entitlements {
    pub export: bool,
    pub batch: bool,
    pub seats: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct License {
    pub license_id: String,
    pub licensee: String,
    pub edition: Edition,
    #[serde(default = "one")]
    pub seats: u32,
    /// Seconds since the Unix epoch.
    pub issued: u64,
    #[serde(default)]
    pub expires: Option<u64>,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LicenseError {
    #[error("this is not a FloorConvert license")]
    Format,
    #[error("the license signature is not valid")]
    Signature,
    #[error("the license has expired")]
    Expired,
    #[error("this build has no license verification key")]
    NoKey,
}

/// The key compiled into this build, if any.
pub fn build_key() -> Option<VerifyingKey> {
    parse_public_key(option_env!("FLOORCONVERT_LICENSE_PUBLIC_KEY")?)
}

pub fn parse_public_key(text: &str) -> Option<VerifyingKey> {
    let bytes: [u8; 32] = B64.decode(text.trim()).ok()?.try_into().ok()?;
    VerifyingKey::from_bytes(&bytes).ok()
}

/// Sign a license. Used by the vendor's issuing tool and by tests.
pub fn issue(license: &License, key: &SigningKey) -> String {
    let body = format!("{PREFIX}.{}", B64.encode(serde_json::to_vec(license).expect("license serialises")));
    let signature = key.sign(body.as_bytes());
    format!("{body}.{}", B64.encode(signature.to_bytes()))
}

/// Check signature and expiry.
pub fn verify(token: &str, key: Option<&VerifyingKey>, now: u64) -> Result<License, LicenseError> {
    let key = key.ok_or(LicenseError::NoKey)?;
    let token = token.trim();
    if token.len() > 4096 {
        return Err(LicenseError::Format);
    }
    let (body, signature) = token.rsplit_once('.').ok_or(LicenseError::Format)?;
    let payload = body.strip_prefix(PREFIX).and_then(|r| r.strip_prefix('.')).ok_or(LicenseError::Format)?;
    let signature: [u8; 64] =
        B64.decode(signature).map_err(|_| LicenseError::Format)?.try_into().map_err(|_| LicenseError::Format)?;
    key.verify_strict(body.as_bytes(), &Signature::from_bytes(&signature)).map_err(|_| LicenseError::Signature)?;
    let license: License = serde_json::from_slice(&B64.decode(payload).map_err(|_| LicenseError::Format)?)
        .map_err(|_| LicenseError::Format)?;
    if license.expires.is_some_and(|e| now > e) {
        return Err(LicenseError::Expired);
    }
    Ok(license)
}

/// The application's licensing state at a point in time.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    pub edition: Edition,
    pub licensee: Option<String>,
    /// Days left in the evaluation, when unlicensed.
    pub trial_days_left: Option<u64>,
    pub entitlements: Entitlements,
    /// Why an installed license was not accepted.
    pub problem: Option<String>,
}

/// `trial_started` is the first time the application ran on this computer.
/// A clock set before that moment does not extend the evaluation.
pub fn status(token: Option<&str>, key: Option<&VerifyingKey>, trial_started: u64, now: u64) -> Status {
    let mut problem = None;
    if let Some(token) = token {
        match verify(token, key, now) {
            Ok(l) => {
                return Status {
                    edition: l.edition,
                    licensee: Some(l.licensee),
                    trial_days_left: None,
                    entitlements: Entitlements {
                        export: true,
                        batch: l.edition == Edition::Studio,
                        seats: l.seats.max(1),
                    },
                    problem: None,
                };
            }
            Err(e) => problem = Some(e.to_string()),
        }
    }
    let used = now.checked_sub(trial_started).map_or(TRIAL_DAYS, |s| s / DAY);
    let left = TRIAL_DAYS.saturating_sub(used);
    Status {
        edition: Edition::Trial,
        licensee: None,
        trial_days_left: Some(left),
        entitlements: Entitlements { export: left > 0, batch: false, seats: 1 },
        problem,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(seed: u8) -> (SigningKey, VerifyingKey) {
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let verifying = signing.verifying_key();
        (signing, verifying)
    }

    fn license() -> License {
        License {
            license_id: "L-1".into(),
            licensee: "Example Studio".into(),
            edition: Edition::Studio,
            seats: 5,
            issued: 1_000,
            expires: Some(2_000_000),
        }
    }

    #[test]
    fn signed_licenses_verify_offline() {
        let (signing, public) = keys(1);
        let token = issue(&license(), &signing);
        assert_eq!(verify(&token, Some(&public), 5_000), Ok(license()));
        let s = status(Some(&token), Some(&public), 0, 5_000);
        assert_eq!(s.edition, Edition::Studio);
        assert!(s.entitlements.export && s.entitlements.batch);
        assert_eq!(s.entitlements.seats, 5);
    }

    #[test]
    fn forged_altered_and_expired_licenses_are_refused() {
        let (signing, public) = keys(1);
        let (other, _) = keys(2);
        assert_eq!(verify(&issue(&license(), &other), Some(&public), 5_000), Err(LicenseError::Signature));
        let token = issue(&license(), &signing);
        let mut upgraded = license();
        upgraded.seats = 500;
        let forged = format!(
            "{PREFIX}.{}.{}",
            B64.encode(serde_json::to_vec(&upgraded).expect("json")),
            token.rsplit_once('.').expect("signature").1
        );
        assert_eq!(verify(&forged, Some(&public), 5_000), Err(LicenseError::Signature));
        assert_eq!(verify(&token, Some(&public), 3_000_000), Err(LicenseError::Expired));
        for junk in ["", "a.b.c", "FCL1..", "FCL1.!!!.???"] {
            assert!(verify(junk, Some(&public), 0).is_err(), "{junk}");
        }
        assert_eq!(verify(&token, None, 0), Err(LicenseError::NoKey));
    }

    #[test]
    fn evaluation_expires_and_resists_a_turned_back_clock() {
        let start = 100 * DAY;
        assert_eq!(status(None, None, start, start).trial_days_left, Some(TRIAL_DAYS));
        assert!(status(None, None, start, start + 29 * DAY).entitlements.export);
        assert!(!status(None, None, start, start + 30 * DAY).entitlements.export);
        assert!(!status(None, None, start, start - DAY).entitlements.export);
    }
}
