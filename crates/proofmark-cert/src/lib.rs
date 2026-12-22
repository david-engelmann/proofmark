#![forbid(unsafe_code)]

pub mod jcs;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

pub const ALLOWED_AXIOMS: &[&str] = &["propext", "Classical.choice", "Quot.sound"];
pub const SCHEMA_VERSION: &str = "proofmark.cert.v1";

#[derive(Debug, Error)]
pub enum CertError {
    #[error("JSON serialization failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid hex encoding: {0}")]
    Hex(#[from] hex::FromHexError),
    #[error("invalid Ed25519 key length (expected 32 bytes)")]
    BadKeyLength,
    #[error("invalid Ed25519 signature length (expected 64 bytes)")]
    BadSignatureLength,
    #[error("invalid Ed25519 public key bytes")]
    BadPublicKey,
    #[error("Ed25519 signature verification failed")]
    SignatureInvalid,
    #[error("certificate payload digest mismatch: expected {expected}, got {actual}")]
    PayloadDigestMismatch { expected: String, actual: String },
    #[error("PTX SHA-256 mismatch: expected {expected}, got {actual}")]
    PtxHashMismatch { expected: String, actual: String },
    #[error("forbidden axiom in proof certificate: {0}")]
    ForbiddenAxiom(String),
    #[error("missing required obligation {0} in certificate")]
    MissingObligation(String),
    #[error("obligation {0} did not pass")]
    ObligationFailed(String),
    #[error("missing or non-canonical PreconditionWitness (expected B=37, M=129, N=257, K=513)")]
    InvalidPreconditionWitness,
    #[error("precondition witness hash mismatch")]
    WitnessHashMismatch,
    #[error("unsupported schema version: {0}")]
    BadSchema(String),
    #[error("random bytes generation failed: {0}")]
    Rng(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreconditionWitness {
    pub b: u64,
    pub m: u64,
    pub n: u64,
    pub k: u64,
    pub tp_degree: u64,
    pub block_dim_x: u64,
}

impl PreconditionWitness {
    pub fn canonical_non_divisible() -> Self {
        Self {
            b: 37,
            m: 129,
            n: 257,
            k: 513,
            tp_degree: 2,
            block_dim_x: 128,
        }
    }

    pub fn is_valid_non_vacuous(&self) -> bool {
        self.b > 0
            && self.m > 0
            && self.n > 0
            && self.k > 0
            && self.tp_degree > 0
            && self.block_dim_x >= 32
            && self.block_dim_x <= 1024
            && self.block_dim_x.is_multiple_of(32)
            && !self.b.is_multiple_of(4)
            && !self.m.is_multiple_of(16)
            && !self.n.is_multiple_of(16)
            && !self.k.is_multiple_of(16)
    }

    pub fn digest_hex(&self) -> Result<String, CertError> {
        let v = serde_json::to_value(self)?;
        Ok(sha256_hex(jcs::canonicalize_json(&v).as_bytes()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertificatePayload {
    pub schema: String,
    pub kernel_id: String,
    pub source_hash: String,
    pub ptx_sha256: String,
    pub sm_target: String,
    pub lean_theorem_digest: String,
    pub precondition_witness: PreconditionWitness,
    pub precondition_witness_hash: String,
    pub tree_signature: String,
    pub tree_depth: u64,
    pub fp_format: String,
    pub error_bound_formula: String,
    pub obligations_passed: Vec<String>,
    pub axioms_used: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofCertificate {
    pub payload: CertificatePayload,
    pub payload_jcs_sha256: String,
    pub public_key_hex: String,
    pub signature_hex: String,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

pub fn generate_signing_key_hex() -> Result<(String, String), CertError> {
    let mut seed = [0_u8; 32];
    getrandom::getrandom(&mut seed).map_err(|e| CertError::Rng(e.to_string()))?;
    let sk = SigningKey::from_bytes(&seed);
    let vk = sk.verifying_key();
    Ok((hex::encode(sk.to_bytes()), hex::encode(vk.to_bytes())))
}

pub fn deterministic_dev_signing_key(label: &str) -> SigningKey {
    let digest = Sha256::digest(label.as_bytes());
    let mut bytes = [0_u8; 32];
    bytes.copy_from_slice(&digest);
    SigningKey::from_bytes(&bytes)
}

pub fn parse_signing_key_hex(secret_hex: &str) -> Result<SigningKey, CertError> {
    let raw = hex::decode(secret_hex.trim())?;
    let arr: [u8; 32] = raw.try_into().map_err(|_| CertError::BadKeyLength)?;
    Ok(SigningKey::from_bytes(&arr))
}

pub fn audit_axioms(axioms: &[String]) -> Result<(), CertError> {
    for ax in axioms {
        if !ALLOWED_AXIOMS.contains(&ax.as_str()) {
            return Err(CertError::ForbiddenAxiom(ax.clone()));
        }
    }
    Ok(())
}

pub fn sign_certificate(
    payload: CertificatePayload,
    signing_key: &SigningKey,
) -> Result<ProofCertificate, CertError> {
    validate_payload(&payload)?;
    let payload_value = serde_json::to_value(&payload)?;
    let canonical = jcs::canonicalize_json(&payload_value);
    let payload_jcs_sha256 = sha256_hex(canonical.as_bytes());
    let sig = signing_key.sign(canonical.as_bytes());
    let vk = signing_key.verifying_key();

    Ok(ProofCertificate {
        payload,
        payload_jcs_sha256,
        public_key_hex: hex::encode(vk.to_bytes()),
        signature_hex: hex::encode(sig.to_bytes()),
    })
}

pub fn verify_certificate(
    cert: &ProofCertificate,
    expected_ptx_bytes: Option<&[u8]>,
) -> Result<(), CertError> {
    validate_payload(&cert.payload)?;

    if let Some(ptx_bytes) = expected_ptx_bytes {
        let actual = sha256_hex(ptx_bytes);
        if actual != cert.payload.ptx_sha256 {
            return Err(CertError::PtxHashMismatch {
                expected: cert.payload.ptx_sha256.clone(),
                actual,
            });
        }
    }

    let payload_value = serde_json::to_value(&cert.payload)?;
    let canonical = jcs::canonicalize_json(&payload_value);
    let actual_digest = sha256_hex(canonical.as_bytes());
    if actual_digest != cert.payload_jcs_sha256 {
        return Err(CertError::PayloadDigestMismatch {
            expected: cert.payload_jcs_sha256.clone(),
            actual: actual_digest,
        });
    }

    let pk_raw = hex::decode(cert.public_key_hex.trim())?;
    let pk_arr: [u8; 32] = pk_raw.try_into().map_err(|_| CertError::BadKeyLength)?;
    let vk = VerifyingKey::from_bytes(&pk_arr).map_err(|_| CertError::BadPublicKey)?;

    let sig_raw = hex::decode(cert.signature_hex.trim())?;
    let sig_arr: [u8; 64] = sig_raw
        .try_into()
        .map_err(|_| CertError::BadSignatureLength)?;
    let sig = Signature::from_bytes(&sig_arr);

    vk.verify(canonical.as_bytes(), &sig)
        .map_err(|_| CertError::SignatureInvalid)?;
    Ok(())
}

fn validate_payload(payload: &CertificatePayload) -> Result<(), CertError> {
    if payload.schema != SCHEMA_VERSION {
        return Err(CertError::BadSchema(payload.schema.clone()));
    }
    audit_axioms(&payload.axioms_used)?;
    for req in ["PO-01", "PO-02", "PO-03", "PO-04", "PO-05", "PO-06"] {
        if !payload.obligations_passed.iter().any(|o| o == req) {
            return Err(CertError::MissingObligation(req.to_string()));
        }
    }
    if !payload.precondition_witness.is_valid_non_vacuous() {
        return Err(CertError::InvalidPreconditionWitness);
    }
    let expected_w_hash = payload.precondition_witness.digest_hex()?;
    if expected_w_hash != payload.precondition_witness_hash {
        return Err(CertError::WitnessHashMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_payload() -> CertificatePayload {
        let witness = PreconditionWitness::canonical_non_divisible();
        let w_hash = witness.digest_hex().expect("witness hash");
        CertificatePayload {
            schema: SCHEMA_VERSION.to_string(),
            kernel_id: "rmsnorm_bi".to_string(),
            source_hash: sha256_hex(b"source"),
            ptx_sha256: sha256_hex(b"ptx"),
            sm_target: "sm_90a".to_string(),
            lean_theorem_digest: sha256_hex(b"lean-theorem"),
            precondition_witness: witness,
            precondition_witness_hash: w_hash,
            tree_signature: "bfly_tree_d7_fma".to_string(),
            tree_depth: 7,
            fp_format: "fp32".to_string(),
            error_bound_formula: "(1 + 2^-24)^7".to_string(),
            obligations_passed: vec![
                "PO-01".into(),
                "PO-02".into(),
                "PO-03".into(),
                "PO-04".into(),
                "PO-05".into(),
                "PO-06".into(),
            ],
            axioms_used: vec!["propext".into(), "Classical.choice".into()],
        }
    }

    #[test]
    fn roundtrip_sign_and_verify() {
        let sk = deterministic_dev_signing_key("unit-test");
        let cert = sign_certificate(sample_payload(), &sk).expect("sign");
        verify_certificate(&cert, Some(b"ptx")).expect("verify");
    }

    #[test]
    fn rejects_tampered_payload_or_ptx() {
        let sk = deterministic_dev_signing_key("unit-test");
        let mut cert = sign_certificate(sample_payload(), &sk).expect("sign");
        assert!(verify_certificate(&cert, Some(b"tampered-ptx")).is_err());
        cert.payload.tree_depth = 3;
        assert!(verify_certificate(&cert, Some(b"ptx")).is_err());
    }

    #[test]
    fn rejects_forbidden_axioms_and_vacuous_witness() {
        let sk = deterministic_dev_signing_key("unit-test");
        let mut bad_ax = sample_payload();
        bad_ax.axioms_used.push("sorryAx".to_string());
        assert!(matches!(
            sign_certificate(bad_ax, &sk),
            Err(CertError::ForbiddenAxiom(_))
        ));

        let mut bad_w = sample_payload();
        bad_w.precondition_witness.m = 128; // divisible -> not tail-witnessing
        bad_w.precondition_witness_hash = bad_w.precondition_witness.digest_hex().unwrap();
        assert!(matches!(
            sign_certificate(bad_w, &sk),
            Err(CertError::InvalidPreconditionWitness)
        ));
    }
}
