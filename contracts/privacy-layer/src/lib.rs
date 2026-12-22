//! PulsarTrack - Privacy Layer (Soroban)
//! Zero-knowledge proofs and privacy-preserving ad targeting on Stellar.

#![no_std]
use soroban_sdk::{
    contract, contractimpl, contracttype, symbol_short, xdr::ToXdr, Address, Bytes, BytesN, Env,
    String,
};

#[contracttype]
#[derive(Clone)]
pub struct PrivacyConsent {
    pub user: Address,
    pub data_processing: bool,
    pub targeted_ads: bool,
    pub analytics: bool,
    pub third_party_sharing: bool,
    pub consent_hash: BytesN<32>,
    pub consented_at: u64,
    pub expires_at: Option<u64>,
}

#[contracttype]
#[derive(Clone)]
pub struct AnonymousSegmentProof {
    pub proof_id: BytesN<32>,
    pub segment_ids: String, // comma-separated segment IDs
    pub prover: Address,
    pub zkp_hash: BytesN<32>, // zero-knowledge proof hash
    pub verified: bool,
    pub created_at: u64,
    pub signature: Option<BytesN<64>>, // ed25519 signature by VerifierKey over proof_id
}

#[contracttype]
#[derive(Clone)]
pub struct DataRequest {
    pub request_id: u64,
    pub requester: Address,
    pub data_type: String,
    pub purpose: String,
    pub approved: bool,
    pub rejected: bool,
    pub requested_at: u64,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    PendingAdmin,
    Verifier,    // Trusted ZKP verifier address
    VerifierKey, // ed25519 public key that signs verified proof_ids
    RequestCounter,
    Consent(Address),
    Proof(BytesN<32>),
    DataRequest(u64),
}

const INSTANCE_LIFETIME_THRESHOLD: u32 = 17_280;
const INSTANCE_BUMP_AMOUNT: u32 = 86_400;
const PERSISTENT_LIFETIME_THRESHOLD: u32 = 120_960;
const PERSISTENT_BUMP_AMOUNT: u32 = 1_051_200;

#[contract]
pub struct PrivacyLayerContract;

#[contractimpl]
impl PrivacyLayerContract {
    pub fn initialize(env: Env, admin: Address) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        if env.storage().instance().has(&DataKey::Admin) {
            panic!("already initialized");
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage()
            .instance()
            .set(&DataKey::RequestCounter, &0u64);
        // Initialize with no verifier - must be set separately for security
        env.storage()
            .instance()
            .set(&DataKey::Verifier, &None::<Address>);
    }

    /// Starts a timelocked transfer of contract administration.
    pub fn propose_admin(env: Env, current_admin: Address, new_admin: Address) {
        pulsar_common_admin::propose_admin(
            &env,
            &DataKey::Admin,
            &DataKey::PendingAdmin,
            current_admin,
            new_admin,
        );
    }

    /// Accepts a proposed admin transfer after the shared timelock elapses.
    pub fn accept_admin(env: Env, new_admin: Address) {
        pulsar_common_admin::accept_admin(&env, &DataKey::Admin, &DataKey::PendingAdmin, new_admin);
    }

    pub fn set_verifier(env: Env, admin: Address, verifier: Option<Address>) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }
        env.storage().instance().set(&DataKey::Verifier, &verifier);
    }

    /// Sets the ed25519 public key whose signature over `proof_id` is required
    /// by `verify_zkp`. Kept separate from the verifier `Address` because an
    /// account's master key is not guaranteed to be one of its signers.
    pub fn set_verifier_key(env: Env, admin: Address, public_key: BytesN<32>) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }
        env.storage()
            .instance()
            .set(&DataKey::VerifierKey, &public_key);
    }

    pub fn set_consent(
        env: Env,
        user: Address,
        data_processing: bool,
        targeted_ads: bool,
        analytics: bool,
        third_party_sharing: bool,
        expires_in: Option<u64>,
    ) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        user.require_auth();

        let mut consent_data = Bytes::new(&env);
        consent_data.append(&user.clone().to_xdr(&env));
        consent_data.push_back(data_processing as u8);
        consent_data.push_back(targeted_ads as u8);
        consent_data.push_back(analytics as u8);
        consent_data.push_back(third_party_sharing as u8);
        let consent_hash = env.crypto().sha256(&consent_data);

        let consent = PrivacyConsent {
            user: user.clone(),
            data_processing,
            targeted_ads,
            analytics,
            third_party_sharing,
            consent_hash: consent_hash.into(),
            consented_at: env.ledger().timestamp(),
            expires_at: expires_in.map(|d| {
                env.ledger()
                    .timestamp()
                    .checked_add(d)
                    .expect("consent expiry timestamp overflows u64")
            }),
        };

        let _ttl_key = DataKey::Consent(user.clone());
        env.storage().persistent().set(&_ttl_key, &consent);
        env.storage().persistent().extend_ttl(
            &_ttl_key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );

        env.events()
            .publish((symbol_short!("privacy"), symbol_short!("consent")), user);
    }

    pub fn revoke_consent(env: Env, user: Address) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        user.require_auth();
        env.storage()
            .persistent()
            .remove(&DataKey::Consent(user.clone()));

        env.events()
            .publish((symbol_short!("privacy"), symbol_short!("revoked")), user);
    }

    pub fn submit_zkp(
        env: Env,
        prover: Address,
        segment_ids: String,
        zkp_hash: BytesN<32>,
    ) -> BytesN<32> {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        prover.require_auth();

        let mut proof_data = Bytes::new(&env);
        proof_data.append(&prover.clone().to_xdr(&env));
        proof_data.append(&segment_ids.clone().to_xdr(&env));
        proof_data.append(&Bytes::from_slice(&env, &zkp_hash.to_array()));
        let ts = env.ledger().timestamp().to_be_bytes();
        proof_data.append(&Bytes::from_slice(&env, &ts));
        let proof_id = env.crypto().sha256(&proof_data);

        let proof = AnonymousSegmentProof {
            proof_id: proof_id.clone().into(),
            segment_ids,
            prover: prover.clone(),
            zkp_hash,
            verified: false,
            created_at: env.ledger().timestamp(),
            signature: None,
        };

        let _ttl_key = DataKey::Proof(proof_id.clone().into());
        env.storage().persistent().set(&_ttl_key, &proof);
        env.storage().persistent().extend_ttl(
            &_ttl_key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );

        env.events()
            .publish((symbol_short!("zkp"), symbol_short!("submitted")), prover);

        proof_id.into()
    }

    pub fn verify_zkp(env: Env, admin: Address, proof_id: BytesN<32>, signature: BytesN<64>) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();

        // Check if a verifier is configured - if so, only verifier can verify
        let verifier: Option<Address> = env
            .storage()
            .instance()
            .get(&DataKey::Verifier)
            .unwrap_or(None);
        if let Some(v) = verifier {
            // If verifier is set, only the verifier can verify proofs
            if admin != v {
                panic!("unauthorized: only designated verifier can verify proofs");
            }
        } else {
            // Fallback to admin if no verifier is set (for backwards compatibility)
            let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
            if admin != stored_admin {
                panic!("unauthorized");
            }
        }

        let mut proof: AnonymousSegmentProof = env
            .storage()
            .persistent()
            .get(&DataKey::Proof(proof_id.clone()))
            .expect("proof not found");

        let verifier_key: BytesN<32> = env
            .storage()
            .instance()
            .get(&DataKey::VerifierKey)
            .expect("verifier key not set");
        // Panics (aborting the call) if the signature is invalid.
        env.crypto()
            .ed25519_verify(&verifier_key, &proof_id.clone().into(), &signature);

        proof.verified = true;
        proof.signature = Some(signature);
        let _ttl_key = DataKey::Proof(proof_id);
        env.storage().persistent().set(&_ttl_key, &proof);
        env.storage().persistent().extend_ttl(
            &_ttl_key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );
    }

    pub fn has_consent(env: Env, user: Address, consent_type: String) -> bool {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        let consent_key = DataKey::Consent(user.clone());
        if let Some(consent) = env
            .storage()
            .persistent()
            .get::<DataKey, PrivacyConsent>(&consent_key)
        {
            // Bump TTL on persistent consent entry
            env.storage().persistent().extend_ttl(
                &consent_key,
                PERSISTENT_LIFETIME_THRESHOLD,
                PERSISTENT_BUMP_AMOUNT,
            );

            // Check if consent has expired
            if let Some(expires) = consent.expires_at {
                if expires <= env.ledger().timestamp() {
                    return false;
                }
            }

            // Check consent type
            if consent_type == String::from_str(&env, "targeted_ads") {
                consent.targeted_ads
            } else if consent_type == String::from_str(&env, "analytics") {
                consent.analytics
            } else if consent_type == String::from_str(&env, "data_processing") {
                consent.data_processing
            } else if consent_type == String::from_str(&env, "third_party_sharing") {
                consent.third_party_sharing
            } else {
                false
            }
        } else {
            false
        }
    }

    /// Get the verifier address (for transparency)
    pub fn get_verifier(env: Env) -> Option<Address> {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        env.storage().instance().get(&DataKey::Verifier)
    }

    pub fn get_verifier_key(env: Env) -> Option<BytesN<32>> {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        env.storage().instance().get(&DataKey::VerifierKey)
    }

    pub fn get_consent(env: Env, user: Address) -> Option<PrivacyConsent> {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        let consent_key = DataKey::Consent(user.clone());
        if let Some(consent) = env
            .storage()
            .persistent()
            .get::<DataKey, PrivacyConsent>(&consent_key)
        {
            // Bump TTL on persistent consent entry
            env.storage().persistent().extend_ttl(
                &consent_key,
                PERSISTENT_LIFETIME_THRESHOLD,
                PERSISTENT_BUMP_AMOUNT,
            );
            Some(consent)
        } else {
            None
        }
    }

    pub fn get_proof(env: Env, proof_id: BytesN<32>) -> Option<AnonymousSegmentProof> {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        env.storage().persistent().get(&DataKey::Proof(proof_id))
    }

    pub fn request_data_access(
        env: Env,
        requester: Address,
        data_type: String,
        purpose: String,
    ) -> u64 {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        requester.require_auth();

        let counter: u64 = env
            .storage()
            .instance()
            .get(&DataKey::RequestCounter)
            .unwrap_or(0);
        let request_id = counter.checked_add(1).expect("request counter overflow");

        env.storage()
            .instance()
            .set(&DataKey::RequestCounter, &request_id);

        let request = DataRequest {
            request_id,
            requester: requester.clone(),
            data_type,
            purpose,
            approved: false,
            rejected: false,
            requested_at: env.ledger().timestamp(),
        };

        let key = DataKey::DataRequest(request_id);
        env.storage().persistent().set(&key, &request);
        env.storage().persistent().extend_ttl(
            &key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );

        env.events().publish(
            (symbol_short!("data_req"), symbol_short!("created")),
            (request_id, requester),
        );

        request_id
    }

    pub fn approve_data_request(env: Env, admin: Address, request_id: u64) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();

        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }

        let key = DataKey::DataRequest(request_id);
        let mut req: DataRequest = env
            .storage()
            .persistent()
            .get(&key)
            .expect("request not found");

        req.approved = true;
        req.rejected = false;

        env.storage().persistent().set(&key, &req);
        env.storage().persistent().extend_ttl(
            &key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );

        env.events().publish(
            (symbol_short!("data_req"), symbol_short!("approved")),
            request_id,
        );
    }

    pub fn reject_data_request(env: Env, admin: Address, request_id: u64) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();

        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }

        let key = DataKey::DataRequest(request_id);
        let mut req: DataRequest = env
            .storage()
            .persistent()
            .get(&key)
            .expect("request not found");

        req.approved = false;
        req.rejected = true;

        env.storage().persistent().set(&key, &req);
        env.storage().persistent().extend_ttl(
            &key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );

        env.events().publish(
            (symbol_short!("data_req"), symbol_short!("rejected")),
            request_id,
        );
    }

    pub fn get_data_request(env: Env, request_id: u64) -> Option<DataRequest> {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);

        let key = DataKey::DataRequest(request_id);
        if let Some(req) = env.storage().persistent().get::<DataKey, DataRequest>(&key) {
            env.storage().persistent().extend_ttl(
                &key,
                PERSISTENT_LIFETIME_THRESHOLD,
                PERSISTENT_BUMP_AMOUNT,
            );
            Some(req)
        } else {
            None
        }
    }

    pub fn get_request_counter(env: Env) -> u64 {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        env.storage()
            .instance()
            .get(&DataKey::RequestCounter)
            .unwrap_or(0)
    }
}

mod test;
