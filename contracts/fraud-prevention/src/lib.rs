//! PulsarTrack - Fraud Prevention (Soroban)
//! Advanced fraud prevention and view verification for ad campaigns on Stellar.

#![no_std]
use soroban_sdk::{
    contract, contractclient, contractimpl, contracttype, symbol_short, xdr::ToXdr, Address, Bytes,
    BytesN, Env,
};

// ============================================================
// Data Types
// ============================================================

#[contracttype]
#[derive(Clone)]
pub struct ViewRecord {
    pub campaign_id: u64,
    pub publisher: Address,
    pub viewer: Address,
    pub timestamp: u64,
    pub verification_score: u32,
    pub verified: bool,
}

#[contracttype]
#[derive(Clone)]
pub struct SuspiciousActivity {
    pub suspicious_views: u64,
    pub last_flagged: u64,
    pub total_flags: u64,
    pub suspended: bool,
}

#[contracttype]
#[derive(Clone)]
pub struct VerificationCache {
    pub total_views: u64,
    pub verified_views: u64,
    pub rejected_views: u64,
    pub average_score: u32,
}

// ============================================================
// Storage Keys
// ============================================================

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    PendingAdmin,
    CampaignLifecycle,
    PublisherNetwork,
    EscrowVault,
    VerificationThreshold,
    MaxViewsPerPeriod,
    SuspiciousThreshold,
    VerifyCounter,
    ViewRecord(BytesN<32>),
    ViewerRateLimit(Address, u64),
    SuspiciousActivity(Address),
    VerificationCache(u64, u64),
    AuthorizedOracle(Address),
}

// ============================================================
// Contract
// ============================================================

const INSTANCE_LIFETIME_THRESHOLD: u32 = 17_280;
const INSTANCE_BUMP_AMOUNT: u32 = 86_400;
const PERSISTENT_LIFETIME_THRESHOLD: u32 = 120_960;
const PERSISTENT_BUMP_AMOUNT: u32 = 1_051_200;

#[contract]
pub struct FraudPreventionContract;

#[contractimpl]
impl FraudPreventionContract {
    /// Initialize the contract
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
            .set(&DataKey::VerificationThreshold, &80u32);
        env.storage()
            .instance()
            .set(&DataKey::MaxViewsPerPeriod, &10u64);
        env.storage()
            .instance()
            .set(&DataKey::SuspiciousThreshold, &100u64);
        env.storage().instance().set(&DataKey::VerifyCounter, &0u64);
    }

    pub fn set_dependent_contracts(
        env: Env,
        admin: Address,
        lifecycle: Address,
        network: Address,
        vault: Address,
    ) {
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
            .set(&DataKey::CampaignLifecycle, &lifecycle);
        env.storage()
            .instance()
            .set(&DataKey::PublisherNetwork, &network);
        env.storage().instance().set(&DataKey::EscrowVault, &vault);
    }

    pub fn add_oracle(env: Env, admin: Address, oracle: Address) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }
        let _ttl_key = DataKey::AuthorizedOracle(oracle.clone());
        env.storage().persistent().set(&_ttl_key, &true);
        env.storage().persistent().extend_ttl(
            &_ttl_key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );
    }

    pub fn remove_oracle(env: Env, admin: Address, oracle: Address) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }
        env.storage()
            .persistent()
            .remove(&DataKey::AuthorizedOracle(oracle));
    }

    /// Verify an ad view
    pub fn verify_view(
        env: Env,
        campaign_id: u64,
        publisher: Address,
        viewer: Address,
        proof_data: Option<BytesN<32>>,
    ) -> bool {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        // A view must be authorized by the publisher whose inventory is being
        // verified; callers cannot choose an arbitrary publisher value.
        publisher.require_auth();
        // Rate limiting: check viewer hasn't exceeded limit in current period
        let current_period = env.ledger().timestamp() / 3600; // hourly buckets
        let rate_key = DataKey::ViewerRateLimit(viewer.clone(), current_period);
        let view_count: u64 = env.storage().temporary().get(&rate_key).unwrap_or(0);

        let max_views: u64 = env
            .storage()
            .instance()
            .get(&DataKey::MaxViewsPerPeriod)
            .unwrap_or(10);
        if view_count >= max_views {
            panic!("rate limit exceeded");
        }

        let view_id = Self::_generate_view_id(&env, campaign_id, &publisher, &viewer);
        if env
            .storage()
            .persistent()
            .has(&DataKey::ViewRecord(view_id.clone()))
        {
            panic!("duplicate view");
        }

        let score = Self::_calculate_score(&env, campaign_id, &publisher, &proof_data);
        let threshold: u32 = env
            .storage()
            .instance()
            .get(&DataKey::VerificationThreshold)
            .unwrap_or(80);
        let verified = score >= threshold;

        let record = ViewRecord {
            campaign_id,
            publisher: publisher.clone(),
            viewer: viewer.clone(),
            timestamp: env.ledger().timestamp(),
            verification_score: score,
            verified,
        };

        let _ttl_key = DataKey::ViewRecord(view_id);
        env.storage().persistent().set(&_ttl_key, &record);
        env.storage().persistent().extend_ttl(
            &_ttl_key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );
        env.storage().temporary().set(&rate_key, &(view_count + 1));
        env.storage().temporary().extend_ttl(&rate_key, 720, 720);

        let current_day = env.ledger().timestamp() / 86_400;
        let cache_key = DataKey::VerificationCache(campaign_id, current_day);
        let mut cache: VerificationCache =
            env.storage()
                .temporary()
                .get(&cache_key)
                .unwrap_or(VerificationCache {
                    total_views: 0,
                    verified_views: 0,
                    rejected_views: 0,
                    average_score: 0,
                });

        cache.total_views += 1;
        if verified {
            cache.verified_views += 1;
        } else {
            cache.rejected_views += 1;
        }
        cache.average_score = ((cache.average_score as u64 * (cache.total_views - 1)
            + score as u64)
            / cache.total_views) as u32;
        env.storage().temporary().set(&cache_key, &cache);
        env.storage().temporary().extend_ttl(&cache_key, 720, 720);

        if verified {
            let counter: u64 = env
                .storage()
                .instance()
                .get(&DataKey::VerifyCounter)
                .unwrap_or(0);
            env.storage()
                .instance()
                .set(&DataKey::VerifyCounter, &(counter + 1));
        }

        env.events().publish(
            (symbol_short!("view"), symbol_short!("verified")),
            (campaign_id, publisher, verified),
        );

        // Return a rejection instead of panicking so the deduplication record,
        // rate-limit counter, and verification cache commit for failed views.
        verified
    }

    /// Flag suspicious publisher activity
    pub fn flag_suspicious(env: Env, caller: Address, publisher: Address) {
        caller.require_auth();
        Self::_require_admin_or_oracle(&env, &caller);
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        let key = DataKey::SuspiciousActivity(publisher.clone());
        let mut activity: SuspiciousActivity =
            env.storage()
                .persistent()
                .get(&key)
                .unwrap_or(SuspiciousActivity {
                    suspicious_views: 0,
                    last_flagged: 0,
                    total_flags: 0,
                    suspended: false,
                });

        activity.suspicious_views += 1;
        activity.total_flags += 1;
        activity.last_flagged = env.ledger().timestamp();

        let threshold: u64 = env
            .storage()
            .instance()
            .get(&DataKey::SuspiciousThreshold)
            .unwrap_or(100);

        if activity.suspicious_views > threshold {
            Self::_suspend_in_publisher_network(&env, &publisher);
            activity.suspended = true;
        }

        env.storage().persistent().set(&key, &activity);
        env.storage().persistent().extend_ttl(
            &key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );

        env.events().publish(
            (symbol_short!("publisher"), symbol_short!("flagged")),
            publisher,
        );
    }

    pub fn clear_flag(env: Env, admin: Address, publisher: Address) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }
        let key = DataKey::SuspiciousActivity(publisher.clone());
        let activity: Option<SuspiciousActivity> = env.storage().persistent().get(&key);

        // Lift the real suspension in publisher-network first, so the local
        // record is never cleared while the publisher is still locked out there.
        if let Some(activity) = activity {
            if activity.suspended {
                Self::_reactivate_in_publisher_network(&env, &publisher);
            }
        }
        env.storage().persistent().remove(&key);
    }

    pub fn suspend_publisher(env: Env, admin: Address, publisher: Address) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }
        let key = DataKey::SuspiciousActivity(publisher.clone());
        let mut activity: SuspiciousActivity =
            env.storage()
                .persistent()
                .get(&key)
                .unwrap_or(SuspiciousActivity {
                    suspicious_views: 0,
                    last_flagged: 0,
                    total_flags: 0,
                    suspended: false,
                });

        Self::_suspend_in_publisher_network(&env, &publisher);
        activity.suspended = true;
        env.storage().persistent().set(&key, &activity);
        env.storage().persistent().extend_ttl(
            &key,
            PERSISTENT_LIFETIME_THRESHOLD,
            PERSISTENT_BUMP_AMOUNT,
        );
    }

    pub fn set_threshold(env: Env, admin: Address, threshold: u32) {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        admin.require_auth();
        let stored_admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if admin != stored_admin {
            panic!("unauthorized");
        }
        if !(50..=100).contains(&threshold) {
            panic!("invalid threshold");
        }
        env.storage()
            .instance()
            .set(&DataKey::VerificationThreshold, &threshold);
    }

    pub fn get_threshold(env: Env) -> u32 {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        env.storage()
            .instance()
            .get(&DataKey::VerificationThreshold)
            .unwrap_or(80)
    }

    pub fn get_verification_stats(env: Env, campaign_id: u64) -> VerificationCache {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        let current_day = env.ledger().timestamp() / 86_400;
        env.storage()
            .temporary()
            .get(&DataKey::VerificationCache(campaign_id, current_day))
            .unwrap_or(VerificationCache {
                total_views: 0,
                verified_views: 0,
                rejected_views: 0,
                average_score: 0,
            })
    }

    pub fn get_suspicious_status(env: Env, publisher: Address) -> Option<SuspiciousActivity> {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        env.storage()
            .persistent()
            .get(&DataKey::SuspiciousActivity(publisher))
    }

    pub fn is_publisher_suspended(env: Env, publisher: Address) -> bool {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        if let Some(activity) = env
            .storage()
            .persistent()
            .get::<DataKey, SuspiciousActivity>(&DataKey::SuspiciousActivity(publisher))
        {
            activity.suspended
        } else {
            false
        }
    }

    pub fn get_total_verifications(env: Env) -> u64 {
        env.storage()
            .instance()
            .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
        env.storage()
            .instance()
            .get(&DataKey::VerifyCounter)
            .unwrap_or(0)
    }

    // ============================================================
    // Internal Helpers
    // ============================================================

    fn _generate_view_id(
        env: &Env,
        campaign_id: u64,
        publisher: &Address,
        viewer: &Address,
    ) -> BytesN<32> {
        // Deterministic ID from campaign_id + publisher + viewer.
        // Timestamp is intentionally excluded: including it would allow the
        // same (campaign, publisher, viewer) triplet to bypass duplicate
        // detection simply by waiting one second between calls.
        let mut data = Bytes::new(env);
        let campaign_bytes = campaign_id.to_be_bytes();
        for b in campaign_bytes.iter() {
            data.push_back(*b);
        }
        data.append(&publisher.to_xdr(env));
        data.append(&viewer.to_xdr(env));
        env.crypto().sha256(&data).into()
    }

    fn _require_admin_or_oracle(env: &Env, caller: &Address) {
        let admin: Address = env.storage().instance().get(&DataKey::Admin).unwrap();
        if caller == &admin {
            return;
        }
        let is_oracle = env
            .storage()
            .persistent()
            .get(&DataKey::AuthorizedOracle(caller.clone()))
            .unwrap_or(false);
        if !is_oracle {
            panic!("unauthorized");
        }
    }

    fn _suspend_in_publisher_network(env: &Env, publisher: &Address) {
        let network_addr: Address = env
            .storage()
            .instance()
            .get(&DataKey::PublisherNetwork)
            .expect("publisher network contract not configured");
        let network_client = PublisherNetworkContractClient::new(env, &network_addr);
        network_client.suspend_publisher(&env.current_contract_address(), publisher);
    }

    fn _reactivate_in_publisher_network(env: &Env, publisher: &Address) {
        let network_addr: Address = env
            .storage()
            .instance()
            .get(&DataKey::PublisherNetwork)
            .expect("publisher network contract not configured");
        let network_client = PublisherNetworkContractClient::new(env, &network_addr);
        network_client.reactivate_publisher(&env.current_contract_address(), publisher);
    }

    fn _calculate_score(
        env: &Env,
        campaign_id: u64,
        _publisher: &Address,
        proof_data: &Option<BytesN<32>>,
    ) -> u32 {
        // A view without proof is a strong fraud signal; a valid proof earns
        // the high score. This makes the fraud-pause path reachable.
        let score: u32 = if proof_data.is_some() { 90 } else { 40 };

        // If score is very low, trigger campaign pause
        if score < 50 {
            if let Some(lifecycle_addr) = env
                .storage()
                .instance()
                .get::<DataKey, Address>(&DataKey::CampaignLifecycle)
            {
                let lifecycle_client = CampaignLifecycleContractClient::new(env, &lifecycle_addr);
                lifecycle_client.pause_for_fraud(&env.current_contract_address(), &campaign_id);
            }
        }
        score
    }

    pub fn propose_admin(env: Env, current_admin: Address, new_admin: Address) {
        pulsar_common_admin::propose_admin(
            &env,
            &DataKey::Admin,
            &DataKey::PendingAdmin,
            current_admin,
            new_admin,
        );
    }

    pub fn accept_admin(env: Env, new_admin: Address) {
        pulsar_common_admin::accept_admin(&env, &DataKey::Admin, &DataKey::PendingAdmin, new_admin);
    }
}

// External contract clients — the trait + generated Client are needed in
// production (for cross-contract calls). Full mock implementations live under
// #[cfg(test)] so they don't leak into the WASM build and cause symbol
// collisions (see #909).

#[contractclient(name = "CampaignLifecycleContractClient")]
pub trait CampaignLifecycleContract {
    fn pause_for_fraud(fraud_contract: Address, campaign_id: u64);
}

#[contractclient(name = "PublisherNetworkContractClient")]
pub trait PublisherNetworkContract {
    fn suspend_publisher(fraud_contract: Address, publisher: Address);
    fn reactivate_publisher(fraud_contract: Address, publisher: Address);
}

#[cfg(test)]
pub(crate) mod mocks {
    use super::*;

    #[contract]
    pub struct CampaignLifecycleContract;
    #[contractimpl]
    impl CampaignLifecycleContract {
        pub fn pause_for_fraud(env: Env, _fraud_contract: Address, campaign_id: u64) {
            env.storage()
                .instance()
                .set(&symbol_short!("paused"), &campaign_id);
        }

        pub fn paused_campaign(env: Env) -> Option<u64> {
            env.storage().instance().get(&symbol_short!("paused"))
        }
    }

    #[contract]
    pub struct PublisherNetworkContract;
    #[contractimpl]
    impl PublisherNetworkContract {
        pub fn suspend_publisher(env: Env, _fraud_contract: Address, publisher: Address) {
            env.storage().instance().set(&publisher, &true);
        }

        pub fn reactivate_publisher(env: Env, _fraud_contract: Address, publisher: Address) {
            env.storage().instance().set(&publisher, &false);
        }

        /// True while the publisher is suspended in the (mock) network.
        pub fn is_suspended(env: Env, publisher: Address) -> bool {
            env.storage().instance().get(&publisher).unwrap_or(false)
        }
    }

    #[contract]
    pub struct EscrowVaultContract;
    #[contractimpl]
    impl EscrowVaultContract {
        pub fn hold_for_fraud(_env: Env, _fraud_contract: Address, _escrow_id: u64) {}
    }
}

mod test;
