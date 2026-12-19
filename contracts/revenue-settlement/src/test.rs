#![cfg(test)]
use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger},
    token::{Client as TokenClient, StellarAssetClient},
    Address, Env, IntoVal,
};

// ─── helpers ─────────────────────────────────────────────────────────────────

fn deploy_token(env: &Env, admin: &Address) -> Address {
    env.register_stellar_asset_contract_v2(admin.clone())
        .address()
}

fn mint(env: &Env, token_addr: &Address, to: &Address, amount: i128) {
    let sac = StellarAssetClient::new(env, token_addr);
    sac.mint(to, &amount);
}

fn setup(
    env: &Env,
) -> (
    RevenueSettlementContractClient<'_>,
    Address,
    Address,
    Address,
    Address,
    Address,
) {
    let admin = Address::generate(env);
    let token_admin = Address::generate(env);
    let token_addr = deploy_token(env, &token_admin);
    let treasury = Address::generate(env);
    let platform = Address::generate(env);

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(env, &contract_id);
    client.initialize(&admin, &token_addr, &treasury, &platform);

    (client, admin, token_admin, token_addr, treasury, platform)
}

// ─── initialize ──────────────────────────────────────────────────────────────

#[test]
fn test_initialize() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    client.initialize(&admin, &token, &treasury, &platform);

    let pool = client.get_revenue_pool();
    assert_eq!(pool.total_revenue, 0);
    assert_eq!(pool.total_burned, 0);
    assert_eq!(pool.platform_pct, 250);
    assert_eq!(pool.publisher_pct, 9_000);
    assert_eq!(pool.treasury_pct, 500);
    assert_eq!(pool.burn_pct, 250);
}

#[test]
#[should_panic(expected = "already initialized")]
fn test_initialize_twice() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    client.initialize(&admin, &token, &treasury, &platform);
    client.initialize(&admin, &token, &treasury, &platform);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_initialize_non_admin_fails() {
    let env = Env::default();

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let token = Address::generate(&env);
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    client.initialize(&admin, &token, &treasury, &platform);
}

// ─── record_revenue ──────────────────────────────────────────────────────────

#[test]
fn test_record_revenue_fee_split() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _, _, _, _) = setup(&env);
    let publisher = Address::generate(&env);

    // Record 100_000 revenue
    let settlement_id = client.record_revenue(&admin, &1u64, &100_000i128, &publisher);
    assert_eq!(settlement_id, 1);

    // Check pool splits:
    // platform: 100_000 * 250 / 10_000 = 2_500
    // treasury: 100_000 * 500 / 10_000 = 5_000
    // burn:     100_000 * 250 / 10_000 = 2_500
    // publisher: 100_000 - 2_500 - 5_000 - 2_500 = 90_000
    let pool = client.get_revenue_pool();
    assert_eq!(pool.total_revenue, 100_000);
    assert_eq!(pool.platform_share, 2_500);
    assert_eq!(pool.treasury_share, 5_000);
    assert_eq!(pool.burn_amount, 2_500);
    assert_eq!(pool.publisher_share, 90_000);

    // Check publisher balance
    assert_eq!(client.get_publisher_balance(&publisher), 90_000);

    // Check settlement record
    let record = client.get_settlement(&settlement_id).unwrap();
    assert_eq!(record.campaign_id, 1);
    assert_eq!(record.total_amount, 100_000);
    assert_eq!(record.platform_fee, 2_500);
    assert_eq!(record.publisher_amount, 90_000);
}

#[test]
#[should_panic(expected = "fee calculation rounds to zero")]
fn test_record_revenue_rejects_amount_below_fee_threshold() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _, _, _, _) = setup(&env);
    let publisher = Address::generate(&env);

    client.record_revenue(&admin, &1u64, &1i128, &publisher);
}

#[test]
fn test_record_revenue_accumulates() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, admin, _, _, _, _) = setup(&env);
    let publisher = Address::generate(&env);

    client.record_revenue(&admin, &1u64, &100_000i128, &publisher);
    client.record_revenue(&admin, &2u64, &50_000i128, &publisher);

    let pool = client.get_revenue_pool();
    assert_eq!(pool.total_revenue, 150_000);

    // publisher balance = 90_000 + 45_000 = 135_000
    assert_eq!(client.get_publisher_balance(&publisher), 135_000);
}

#[test]
#[should_panic(expected = "unauthorized")]
fn test_record_revenue_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _, _, _, _, _) = setup(&env);
    let stranger = Address::generate(&env);
    let publisher = Address::generate(&env);

    client.record_revenue(&stranger, &1u64, &100_000i128, &publisher);
}

// ─── distribute_platform_revenue ─────────────────────────────────────────────

#[test]
fn test_distribute_platform_revenue() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &treasury, &platform);

    // Fund the contract
    mint(&env, &token_addr, &contract_id, 10_000_000);

    let publisher = Address::generate(&env);
    client.record_revenue(&admin, &1u64, &100_000i128, &publisher);

    env.ledger().with_mut(|li| {
        li.timestamp = 1000;
    });

    client.distribute_platform_revenue(&admin);

    let tc = TokenClient::new(&env, &token_addr);
    assert_eq!(tc.balance(&platform), 2_500); // platform share
    assert_eq!(tc.balance(&treasury), 5_000); // treasury share
    assert_eq!(tc.balance(&contract_id), 9_990_000); // includes 2_500 burn from 10_000_000 funding

    // Pool should be reset for platform, treasury, and burn; total_burned accumulates
    let pool = client.get_revenue_pool();
    assert_eq!(pool.platform_share, 0);
    assert_eq!(pool.treasury_share, 0);
    assert_eq!(pool.burn_amount, 0);
    assert_eq!(pool.total_burned, 2_500); // 2.5% of 100_000 burned on-chain
    assert_eq!(pool.last_settlement, 1000);
}

#[test]
fn test_total_burned_accumulates_across_distributions() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &treasury, &platform);
    mint(&env, &token_addr, &contract_id, 10_000_000);

    let publisher = Address::generate(&env);

    // First distribution — burn 2_500 (2.5% of 100_000)
    client.record_revenue(&admin, &1u64, &100_000i128, &publisher);
    client.distribute_platform_revenue(&admin);

    let pool_after_first = client.get_revenue_pool();
    assert_eq!(pool_after_first.burn_amount, 0); // cleared after burn
    assert_eq!(pool_after_first.total_burned, 2_500); // recorded cumulatively

    // Second distribution — burn another 2_500
    client.record_revenue(&admin, &2u64, &100_000i128, &publisher);
    client.distribute_platform_revenue(&admin);

    let pool_after_second = client.get_revenue_pool();
    assert_eq!(pool_after_second.burn_amount, 0);
    assert_eq!(pool_after_second.total_burned, 5_000); // 2_500 + 2_500
}

#[test]
#[should_panic(expected = "unauthorized")]
fn test_distribute_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _, _, _, _, _) = setup(&env);
    let stranger = Address::generate(&env);

    client.distribute_platform_revenue(&stranger);
}

// ─── claim_publisher_balance ─────────────────────────────────────────────────

#[test]
fn test_claim_publisher_balance() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &treasury, &platform);

    mint(&env, &token_addr, &contract_id, 10_000_000);

    let publisher = Address::generate(&env);
    client.record_revenue(&admin, &1u64, &100_000i128, &publisher);

    client.claim_publisher_balance(&publisher);

    let tc = TokenClient::new(&env, &token_addr);
    assert_eq!(tc.balance(&publisher), 90_000);
    assert_eq!(client.get_publisher_balance(&publisher), 0);
}

#[test]
#[should_panic(expected = "no balance to claim")]
fn test_claim_zero_balance() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _, _, _, _, _) = setup(&env);
    let publisher = Address::generate(&env);

    client.claim_publisher_balance(&publisher);
}

#[contracttype]
#[derive(Clone)]
enum ReentrantTokenKey {
    RevenueContract,
    Publisher,
    Armed,
    EventMode,
}

#[contract]
pub struct ReentrantToken;

#[contractimpl]
impl ReentrantToken {
    pub fn configure(env: Env, revenue: Address, publisher: Address) {
        env.storage()
            .instance()
            .set(&ReentrantTokenKey::RevenueContract, &revenue);
        env.storage()
            .instance()
            .set(&ReentrantTokenKey::Publisher, &publisher);
        env.storage()
            .instance()
            .set(&ReentrantTokenKey::Armed, &true);
        env.storage()
            .instance()
            .set(&ReentrantTokenKey::EventMode, &false);
    }

    pub fn configure_events(env: Env) {
        env.storage()
            .instance()
            .set(&ReentrantTokenKey::EventMode, &true);
    }

    pub fn transfer(env: Env, _from: Address, _to: Address, _amount: i128) {
        let event_mode: bool = env
            .storage()
            .instance()
            .get(&ReentrantTokenKey::EventMode)
            .unwrap_or(false);
        if event_mode {
            env.events()
                .publish((symbol_short!("token"), symbol_short!("transfer")), ());
            return;
        }

        let armed: bool = env
            .storage()
            .instance()
            .get(&ReentrantTokenKey::Armed)
            .unwrap_or(false);
        if !armed {
            return;
        }
        env.storage()
            .instance()
            .set(&ReentrantTokenKey::Armed, &false);

        let revenue: Address = env
            .storage()
            .instance()
            .get(&ReentrantTokenKey::RevenueContract)
            .unwrap();
        let publisher: Address = env
            .storage()
            .instance()
            .get(&ReentrantTokenKey::Publisher)
            .unwrap();
        RevenueSettlementContractClient::new(&env, &revenue).claim_publisher_balance(&publisher);
    }

    pub fn burn(env: Env, _from: Address, _amount: i128) {
        let event_mode: bool = env
            .storage()
            .instance()
            .get(&ReentrantTokenKey::EventMode)
            .unwrap_or(false);
        if event_mode {
            env.events()
                .publish((symbol_short!("token"), symbol_short!("burn")), ());
        }
    }
}

#[test]
fn test_distribute_persists_state_before_token_calls() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let token_id = env.register(ReentrantToken, ());
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_id, &treasury, &platform);

    let publisher = Address::generate(&env);
    client.record_revenue(&admin, &1u64, &100_000i128, &publisher);

    ReentrantTokenClient::new(&env, &token_id).configure_events();

    client.distribute_platform_revenue(&admin);

    let events = env.events().all();
    let revenue_idx = events
        .iter()
        .position(|(_, topics, _)| {
            topics == (symbol_short!("revenue"), symbol_short!("distrib")).into_val(&env)
        })
        .expect("revenue distribution event is missing");
    let token_idx = events
        .iter()
        .position(|(contract, topics, _)| {
            contract == token_id
                && topics == (symbol_short!("token"), symbol_short!("transfer")).into_val(&env)
        })
        .expect("token transfer event is missing");
    assert!(revenue_idx < token_idx);
}

// The Soroban host forbids contract re-entry (including a token callback back
// into this contract mid-transfer), so a malicious token cannot re-trigger the
// claim while the balance is being paid out. This asserts the attempt aborts.
#[test]
#[should_panic(expected = "HostError: Error(Context, InvalidAction)")]
fn test_claim_reentrancy_cannot_double_spend() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let token_id = env.register(ReentrantToken, ());
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_id, &treasury, &platform);

    let publisher = Address::generate(&env);
    client.record_revenue(&admin, &1u64, &100_000i128, &publisher);

    ReentrantTokenClient::new(&env, &token_id).configure(&contract_id, &publisher);

    client.claim_publisher_balance(&publisher);
}

#[test]
#[should_panic(expected = "no balance to claim")]
fn test_claim_same_balance_twice_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let treasury = Address::generate(&env);
    let platform = Address::generate(&env);

    let contract_id = env.register(RevenueSettlementContract, ());
    let client = RevenueSettlementContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &treasury, &platform);
    mint(&env, &token_addr, &contract_id, 10_000_000);

    let publisher = Address::generate(&env);
    client.record_revenue(&admin, &1u64, &100_000i128, &publisher);

    client.claim_publisher_balance(&publisher);
    client.claim_publisher_balance(&publisher);
}

// ─── read-only ───────────────────────────────────────────────────────────────

#[test]
fn test_get_publisher_balance_unknown() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _, _, _, _, _) = setup(&env);
    let unknown = Address::generate(&env);

    assert_eq!(client.get_publisher_balance(&unknown), 0);
}

#[test]
fn test_get_settlement_nonexistent() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _, _, _, _, _) = setup(&env);

    assert!(client.get_settlement(&999u64).is_none());
}

#[test]
#[should_panic(expected = "contract is paused")]
fn test_claim_publisher_balance_blocked_when_paused() {
    let env = Env::default();
    env.mock_all_auths();
    let (c, admin, ..) = setup(&env);
    c.set_paused(&admin, &true);
    let publisher = Address::generate(&env);
    c.claim_publisher_balance(&publisher);
}
