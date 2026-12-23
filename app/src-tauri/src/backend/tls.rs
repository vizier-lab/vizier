//! TLS for server accounts: the system's trust first, then a certificate the person chose to
//! trust (FR-025). One config per account serves both its HTTP client and its sockets, so a
//! trusted certificate can't be honoured by one and refused by the other.
//!
//! A pinned certificate is trusted as an exact match on its SHA-256, the way SSH trusts a host
//! key: it is pinned per account, so it only ever vouches for the address it was trusted on.

use std::sync::{Arc, Mutex};

use rustls::{
    DigitallySignedStruct, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// What the trust dialog shows about a certificate the system does not trust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Certificate {
    /// Upper-case hex pairs joined by `:`, as browsers show it.
    pub sha256: String,
    pub subject: String,
    pub issuer: String,
    pub self_signed: bool,
    /// `YYYY-MM-DD`, or empty when it can't be read.
    pub not_after: String,
}

/// Why a connection's certificate was refused, as far as the app's own trust goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Not trusted by the system and not pinned: ask the person.
    Untrusted(Certificate),
    /// Pinned earlier, and now a different untrusted certificate: refuse until re-trusted.
    Changed { old: String, new: Certificate },
}

pub fn fingerprint(der: &[u8]) -> String {
    Sha256::digest(der).iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

/// Whether a pin written by hand or by an older version names `sha256` (separators and case ignored).
fn same_fingerprint(a: &str, b: &str) -> bool {
    let plain = |s: &str| s.chars().filter(char::is_ascii_hexdigit).collect::<String>().to_ascii_uppercase();
    plain(a) == plain(b)
}

#[derive(Debug)]
struct Verifier {
    system: rustls_platform_verifier::Verifier,
    pinned: Option<String>,
    refused: Arc<Mutex<Option<Refusal>>>,
}

/// Only an unknown issuer may be overridden by a pin: an expired, revoked or misnamed
/// certificate the system knows is refused as the system says.
fn unknown_issuer(e: &rustls::Error) -> bool {
    use rustls::CertificateError::*;
    matches!(e, rustls::Error::InvalidCertificate(UnknownIssuer | BadSignature | Other(_)))
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let e = match self.system.verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now) {
            Ok(ok) => return Ok(ok),
            Err(e) if unknown_issuer(&e) => e,
            Err(e) => return Err(e),
        };
        let seen = describe(end_entity);
        let refusal = match &self.pinned {
            Some(pin) if same_fingerprint(pin, &seen.sha256) => return Ok(ServerCertVerified::assertion()),
            Some(pin) => Refusal::Changed { old: pin.clone(), new: seen },
            None => Refusal::Untrusted(seen),
        };
        if let Ok(mut slot) = self.refused.lock() {
            *slot = Some(refusal);
        }
        Err(e)
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.system.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.system.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.system.supported_verify_schemes()
    }
}

/// One account's TLS: the config to connect with, and what its last refused certificate was.
#[derive(Clone)]
pub struct Trust {
    pub config: Arc<rustls::ClientConfig>,
    refused: Arc<Mutex<Option<Refusal>>>,
}

impl Trust {
    /// The system's trust, plus `pinned` (an account's trusted certificate) when there is one.
    pub fn new(pinned: Option<String>) -> Result<Self, String> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let system = rustls_platform_verifier::Verifier::new(provider.clone()).map_err(|e| e.to_string())?;
        let refused = Arc::new(Mutex::new(None));
        let verifier = Verifier { system, pinned, refused: refused.clone() };
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        Ok(Self { config: Arc::new(config), refused })
    }

    /// The refusal behind the last failed connection, taken once.
    pub fn take_refusal(&self) -> Option<Refusal> {
        self.refused.lock().ok().and_then(|mut slot| slot.take())
    }
}

/// Reads what the dialog shows from a certificate's DER. Anything unreadable is left empty
/// rather than failing: the fingerprint is what the person decides on.
pub fn describe(der: &[u8]) -> Certificate {
    let sha256 = fingerprint(der);
    let parsed = der::tbs(der);
    let (subject, issuer, not_after, self_signed) = match parsed {
        Some(t) => (
            der::name(t.subject),
            der::name(t.issuer),
            der::date(t.not_after),
            t.subject == t.issuer,
        ),
        None => (String::new(), String::new(), String::new(), false),
    };
    Certificate { sha256, subject, issuer, self_signed, not_after }
}

/// Just enough DER to read a certificate's names and expiry.
mod der {
    pub struct Tbs<'a> {
        pub issuer: &'a [u8],
        pub subject: &'a [u8],
        pub not_after: (u8, &'a [u8]),
    }

    /// One TLV at the start of `input`: (tag, value, rest).
    fn tlv(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
        let (&tag, rest) = input.split_first()?;
        let (&first, rest) = rest.split_first()?;
        let (len, rest) = if first < 0x80 {
            (first as usize, rest)
        } else {
            let n = (first & 0x7f) as usize;
            if n == 0 || n > 4 || rest.len() < n {
                return None;
            }
            let len = rest[..n].iter().fold(0usize, |acc, b| (acc << 8) | *b as usize);
            (len, &rest[n..])
        };
        (rest.len() >= len).then(|| (tag, &rest[..len], &rest[len..]))
    }

    pub fn tbs(cert: &[u8]) -> Option<Tbs<'_>> {
        let (_, cert, _) = tlv(cert)?; // Certificate
        let (_, tbs, _) = tlv(cert)?; // TBSCertificate
        let mut rest = tbs;
        let (tag, _, r) = tlv(rest)?;
        if tag == 0xa0 {
            rest = r; // [0] version
        }
        let (_, _, rest) = tlv(rest)?; // serial
        let (_, _, rest) = tlv(rest)?; // signature algorithm
        let (_, issuer, rest) = tlv(rest)?;
        let (_, validity, rest) = tlv(rest)?;
        let (_, subject, _) = tlv(rest)?;
        let (_, _, after) = tlv(validity)?; // notBefore
        let (time_tag, not_after, _) = tlv(after)?;
        Some(Tbs { issuer, subject, not_after: (time_tag, not_after) })
    }

    /// The common name, else the organisation, else empty.
    pub fn name(name: &[u8]) -> String {
        const CN: &[u8] = &[0x55, 0x04, 0x03];
        const O: &[u8] = &[0x55, 0x04, 0x0a];
        let mut found = (None, None);
        let mut sets = name;
        while let Some((_, set, rest)) = tlv(sets) {
            sets = rest;
            let Some((_, pair, _)) = tlv(set) else { continue };
            let Some((_, oid, value)) = tlv(pair) else { continue };
            let Some((_, text, _)) = tlv(value) else { continue };
            let text = String::from_utf8_lossy(text).into_owned();
            if oid == CN {
                found.0 = Some(text);
            } else if oid == O {
                found.1 = Some(text);
            }
        }
        found.0.or(found.1).unwrap_or_default()
    }

    /// UTCTime (`YYMMDD…`) or GeneralizedTime (`YYYYMMDD…`) as `YYYY-MM-DD`.
    pub fn date((tag, value): (u8, &[u8])) -> String {
        let s = String::from_utf8_lossy(value);
        let digits = |r: std::ops::Range<usize>| s.get(r).filter(|d| d.chars().all(|c| c.is_ascii_digit()));
        let parts = || -> Option<(String, &str, &str)> {
            match tag {
                0x17 => {
                    let year = digits(0..2)?.parse::<u32>().ok()?;
                    let year = if year >= 50 { 1900 + year } else { 2000 + year };
                    Some((year.to_string(), digits(2..4)?, digits(4..6)?))
                }
                0x18 => Some((digits(0..4)?.to_owned(), digits(4..6)?, digits(6..8)?)),
                _ => None,
            }
        };
        let parts = parts();
        parts.map(|(y, m, d)| format!("{y}-{m}-{d}")).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pem_der(pem: &str) -> Vec<u8> {
        use base64::Engine as _;
        let body: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
        base64::engine::general_purpose::STANDARD.decode(body).unwrap()
    }

    #[test]
    fn a_test_certificate_is_described() {
        let der = pem_der(include_str!("../../tests/certs/a.crt"));
        let cert = describe(&der);
        assert_eq!(cert.subject, "localhost");
        assert_eq!(cert.issuer, "localhost");
        assert!(cert.self_signed);
        assert_eq!(cert.not_after, "2046-12-17");
        assert_eq!(cert.sha256.len(), 32 * 3 - 1);
        assert_ne!(cert.sha256, describe(&pem_der(include_str!("../../tests/certs/b.crt"))).sha256);
    }

    #[test]
    fn fingerprints_compare_without_separators_or_case() {
        assert!(same_fingerprint("ab:cd:01", "ABCD01"));
        assert!(!same_fingerprint("ab:cd:01", "ABCD02"));
    }

    #[test]
    fn garbage_is_described_by_its_fingerprint_alone() {
        let cert = describe(b"not a certificate");
        assert_eq!(cert.subject, "");
        assert_eq!(cert.not_after, "");
        assert!(!cert.sha256.is_empty());
    }
}
