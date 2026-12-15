//! rustls set-ups for both ends, with the aws-lc-rs provider the rest of vizier uses.

use std::path::Path;
use std::sync::Arc;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

fn read(path: &Path, what: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("could not read the {what} ({})", e.kind()))
}

fn certs(pem: &[u8], what: &str) -> Result<Vec<CertificateDer<'static>>, String> {
    let certs = CertificateDer::pem_slice_iter(pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| format!("the {what} is not a PEM certificate file"))?;
    if certs.is_empty() {
        return Err(format!("the {what} holds no certificate"));
    }
    Ok(certs)
}

/// What the bus presents: a certificate chain and its key, both PEM files.
#[cfg_attr(not(feature = "server"), allow(dead_code))]
pub(crate) fn server_config(cert_file: &Path, key_file: &Path) -> Result<rustls::ServerConfig, String> {
    let chain = certs(&read(cert_file, "certificate file")?, "certificate file")?;
    let key = PrivateKeyDer::from_pem_slice(&read(key_file, "key file")?)
        .map_err(|_| "the key file is not a PEM private key".to_string())?;
    rustls::ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS setup failed: {e}"))?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|e| format!("the certificate and key do not make a TLS identity: {e}"))
}

/// What a node trusts: `ca_file` when given, else the platform's roots.
#[cfg_attr(not(feature = "client"), allow(dead_code))]
pub(crate) fn client_config(ca_file: Option<&Path>) -> Result<rustls::ClientConfig, String> {
    let builder = rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .map_err(|e| format!("TLS setup failed: {e}"))?;
    Ok(match ca_file {
        None => {
            use rustls_platform_verifier::BuilderVerifierExt;
            builder.with_platform_verifier().map_err(|e| format!("TLS setup failed: {e}"))?.with_no_client_auth()
        }
        Some(path) => {
            let mut roots = rustls::RootCertStore::empty();
            for cert in certs(&read(path, "CA file")?, "CA file")? {
                roots.add(cert).map_err(|e| format!("invalid certificate in the CA file: {e}"))?;
            }
            builder.with_root_certificates(roots).with_no_client_auth()
        }
    })
}
