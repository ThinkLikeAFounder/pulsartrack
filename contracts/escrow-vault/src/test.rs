#![cfg(test)]
use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    token::{Client as TokenClient, StellarAssetClient},
    vec, Address, Env,
};

// ─── helpers ────────────────────────────────────────────────────────────────

fn deploy_token(env: &Env, admin: &Address) -> Address {
    env.register_stellar_asset_contract_v2(admin.clone())
        .address()
}

fn setup(env: &Env) -> (EscrowVaultContractClient<'_>, Address, Address, Address) {
    let admin = Address::generate(env);
    let token_admin = Address::generate(env);
    let oracle = Address::generate(env);

    let token_addr = deploy_token(env, &token_admin);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    (client, admin, token_addr, oracle)
}

fn mint(env: &Env, _token_admin: &Address, token_addr: &Address, to: &Address, amount: i128) {
    let sac = StellarAssetClient::new(env, token_addr);
    sac.mint(to, &amount);
}

/// Minimum valid `time_lock_duration` (contract rejects 0).
const MIN_TIME_LOCK_SECS: u64 = 1;

fn advance_ledger(env: &Env, seconds: u64) {
    env.ledger().with_mut(|li| {
        li.timestamp += seconds;
    });
}

// ─── initialize ──────────────────────────────────────────────────────────────

#[test]
fn test_initialize() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let token = deploy_token(&env, &admin);
    let oracle = Address::generate(&env);

    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token, &oracle);
    let stored_admin = env.as_contract(&client.address, || {
        env.storage().instance().get(&DataKey::Admin)
    });
    assert_eq!(stored_admin, Some(admin));
}

#[test]
#[should_panic(expected = "already initialized")]
fn test_initialize_twice() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let token = deploy_token(&env, &admin);
    let oracle = Address::generate(&env);

    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token, &oracle);
    client.initialize(&admin, &token, &oracle);
}

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_initialize_non_admin_fails() {
    let env = Env::default();
    // deliberately no mock_all_auths so require_auth panics
    let admin = Address::generate(&env);
    let token = deploy_token(&env, &admin);
    let oracle = Address::generate(&env);

    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token, &oracle);
}

// ─── create_escrow ───────────────────────────────────────────────────────────

#[test]
fn test_create_escrow() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);

    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 86_400u64,
        required_approvers: vec![&env, approver.clone()],
    });

    assert_eq!(escrow_id, 1);

    let escrow = client.get_escrow(&escrow_id).unwrap();
    assert_eq!(escrow.amount, 100_000);
    assert_eq!(escrow.locked_amount, 100_000);
    assert_eq!(escrow.released_amount, 0);
    assert_eq!(escrow.depositor, depositor);
    assert_eq!(escrow.beneficiary, beneficiary);

    // tokens moved from depositor to vault
    let tc = TokenClient::new(&env, &token_addr);
    assert_eq!(tc.balance(&depositor), 900_000);
    assert_eq!(tc.balance(&contract_id), 100_000);
}

#[test]
#[should_panic(expected = "invalid amount")]
fn test_create_escrow_zero_amount() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _, _, _) = setup(&env);
    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);

    client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 0i128,
        time_lock_duration: 0u64,
        performance_threshold: 0u32,
        expires_in: 86_400u64,
        required_approvers: vec![&env],
    });
}

#[test]
#[should_panic(expected = "invalid performance threshold")]
fn test_create_escrow_invalid_performance_threshold() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);

    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 101u32,
        expires_in: 86_400u64,
        required_approvers: vec![&env],
    });
}

#[test]
#[should_panic(expected = "time_lock_duration must be at least 1 second")]
fn test_create_escrow_zero_time_lock_duration() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: 0u64,
        performance_threshold: 0u32,
        expires_in: 86_400u64,
        required_approvers: vec![&env],
    });
}

#[test]
#[should_panic(expected = "time_lock_until overflow")]
fn test_create_escrow_time_lock_overflow() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    env.ledger().with_mut(|li| {
        li.timestamp = 1_000;
    });

    // now + time_lock_duration wraps past u64::MAX
    client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: u64::MAX - 500,
        performance_threshold: 0u32,
        expires_in: u64::MAX,
        required_approvers: vec![&env, approver],
    }); // should panic
}

#[test]
#[should_panic(expected = "expires_at overflow")]
fn test_create_escrow_expires_at_overflow() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    env.ledger().with_mut(|li| {
        li.timestamp = 1_000;
    });

    // now + expires_in wraps past u64::MAX while time lock stays valid
    client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: u64::MAX - 500,
        required_approvers: vec![&env, approver],
    }); // should panic
}

// ─── approve_release ─────────────────────────────────────────────────────────

#[test]
fn test_approve_release() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 86_400u64,
        required_approvers: vec![&env, approver.clone()],
    });

    assert_eq!(client.get_approval_count(&escrow_id), 0);
    client.approve_release(&approver, &escrow_id);
    assert_eq!(client.get_approval_count(&escrow_id), 1);
}

#[test]
#[should_panic(expected = "already approved")]
fn test_approve_release_duplicate_fails() {
    let env = Env::default();
    env.mock_all_auths();
    let (client, _admin, token_addr, _oracle) = setup(&env);
    let _token_admin = Address::generate(&env); // Setup uses Address::generate but we need a way to mint or just use the setup's token

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);

    // Use setup directly to avoid redundant boilerplate
    let sac = StellarAssetClient::new(&env, &token_addr);
    sac.mint(&depositor, &1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 86_400u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.approve_release(&approver, &escrow_id);
    assert_eq!(client.get_approval_count(&escrow_id), 1);

    // Attempt second approval from same address
    client.approve_release(&approver, &escrow_id); // should panic
}

#[test]
#[should_panic(expected = "not a required approver")]
fn test_approve_release_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    let stranger = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 86_400u64,
        required_approvers: vec![&env, approver],
    });

    client.approve_release(&stranger, &escrow_id); // should panic
}

#[test]
#[should_panic(expected = "escrow is not in an approvable state")]
fn test_approve_release_refunded_fails() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 100u64,
        required_approvers: vec![&env, approver.clone()],
    });

    // Expire and refund the escrow
    env.ledger().with_mut(|li| {
        li.timestamp = 200;
    });
    client.refund_escrow(&depositor, &escrow_id);

    client.approve_release(&approver, &escrow_id); // should panic
}

#[test]
#[should_panic(expected = "escrow is not in an approvable state")]
fn test_approve_release_disputed_fails() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let fraud_contract = Address::generate(&env);
    client.set_fraud_contract(&admin, &fraud_contract);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.hold_for_fraud(&fraud_contract, &escrow_id);
    client.approve_release(&approver, &escrow_id); // should panic
}

// ─── release_escrow ──────────────────────────────────────────────────────────

#[test]
fn test_release_escrow() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.approve_release(&approver, &escrow_id);
    advance_ledger(&env, MIN_TIME_LOCK_SECS);
    client.release_escrow(&depositor, &escrow_id);

    let escrow = client.get_escrow(&escrow_id).unwrap();
    assert_eq!(escrow.released_amount, 100_000);
    assert_eq!(escrow.locked_amount, 0);

    let tc = TokenClient::new(&env, &token_addr);
    assert_eq!(tc.balance(&beneficiary), 100_000);
    assert_eq!(tc.balance(&contract_id), 0);
}

#[test]
#[should_panic(expected = "time lock active")]
fn test_release_escrow_time_lock_active() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: 3600u64,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.approve_release(&approver, &escrow_id);
    client.release_escrow(&depositor, &escrow_id); // panics: time lock active
}

#[test]
#[should_panic(expected = "approval required")]
fn test_release_escrow_no_approval() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver],
    });

    // min_threshold = 1, approvals = 0 → panic
    advance_ledger(&env, MIN_TIME_LOCK_SECS);
    client.release_escrow(&depositor, &escrow_id);
}

#[test]
#[should_panic(expected = "unauthorized")]
fn test_release_escrow_unauthorized_caller() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    let stranger = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.approve_release(&approver, &escrow_id);
    client.release_escrow(&stranger, &escrow_id); // not depositor or admin
}

// ─── release_partial ─────────────────────────────────────────────────────────

#[test]
fn test_release_partial() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.approve_release(&approver, &escrow_id);
    advance_ledger(&env, MIN_TIME_LOCK_SECS);
    client.release_partial(&depositor, &escrow_id, &40_000i128);

    let escrow = client.get_escrow(&escrow_id).unwrap();
    assert_eq!(escrow.released_amount, 40_000);
    assert_eq!(escrow.locked_amount, 60_000);

    let tc = TokenClient::new(&env, &token_addr);
    assert_eq!(tc.balance(&beneficiary), 40_000);
}

#[test]
#[should_panic(expected = "invalid amount")]
fn test_release_partial_exceeds_locked() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.approve_release(&approver, &escrow_id);
    advance_ledger(&env, MIN_TIME_LOCK_SECS);
    client.release_partial(&depositor, &escrow_id, &200_000i128); // more than locked
}

#[test]
fn test_release_after_partial_released_amount_correct() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.approve_release(&approver, &escrow_id);
    advance_ledger(&env, MIN_TIME_LOCK_SECS);
    client.release_partial(&depositor, &escrow_id, &40_000i128);
    client.release_escrow(&depositor, &escrow_id);

    let escrow = client.get_escrow(&escrow_id).unwrap();
    assert_eq!(escrow.released_amount, 100_000);
    assert_eq!(escrow.locked_amount, 0);

    let tc = TokenClient::new(&env, &token_addr);
    assert_eq!(tc.balance(&beneficiary), 100_000);
}

// ─── refund_escrow ───────────────────────────────────────────────────────────

#[test]
fn test_refund_escrow() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    // expires_in = 100 seconds from now (ledger timestamp = 0 by default)
    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 100u64,
        required_approvers: vec![&env, approver],
    });

    // advance ledger past expiry
    env.ledger().with_mut(|li| {
        li.timestamp = 200;
    });

    client.refund_escrow(&depositor, &escrow_id);

    let escrow = client.get_escrow(&escrow_id).unwrap();
    assert_eq!(escrow.refunded_amount, 100_000);
    assert_eq!(escrow.locked_amount, 0);

    let tc = TokenClient::new(&env, &token_addr);
    assert_eq!(tc.balance(&depositor), 1_000_000); // got funds back
}

#[test]
#[should_panic(expected = "escrow not yet expired")]
fn test_refund_escrow_not_expired() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver],
    });

    client.refund_escrow(&depositor, &escrow_id); // too early
}

// ─── update_performance ──────────────────────────────────────────────────────

#[test]
fn test_update_performance() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 80u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.update_performance(&oracle, &escrow_id, &90u32, &1000u64, &50u64);

    let perf = client.get_performance(&escrow_id).unwrap();
    assert_eq!(perf.current_performance, 90);
    assert_eq!(perf.views_delivered, 1000);
    assert_eq!(perf.clicks_delivered, 50);
}

#[test]
#[should_panic(expected = "unauthorized")]
fn test_update_performance_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver],
    });

    let fake_oracle = Address::generate(&env);
    client.update_performance(&fake_oracle, &escrow_id, &50u32, &100u64, &5u64);
}

#[test]
#[should_panic(expected = "performance threshold not met")]
fn test_release_blocked_by_performance_threshold() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    // performance_threshold = 80, but we'll record only 50
    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 80u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.update_performance(&oracle, &escrow_id, &50u32, &500u64, &10u64); // below threshold
    client.approve_release(&approver, &escrow_id);
    advance_ledger(&env, MIN_TIME_LOCK_SECS);
    client.release_escrow(&depositor, &escrow_id); // should panic
}

// ─── hold_for_fraud ──────────────────────────────────────────────────────────

#[test]
fn test_hold_for_fraud() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let fraud_contract = Address::generate(&env);
    client.set_fraud_contract(&admin, &fraud_contract);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver],
    });

    client.hold_for_fraud(&fraud_contract, &escrow_id);

    let escrow = client.get_escrow(&escrow_id).unwrap();
    assert!(matches!(escrow.state, EscrowState::Disputed));
}

#[test]
#[should_panic(expected = "escrow is disputed due to fraud")]
fn test_release_disputed_escrow_fails() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let fraud_contract = Address::generate(&env);
    client.set_fraud_contract(&admin, &fraud_contract);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    client.approve_release(&approver, &escrow_id);
    client.hold_for_fraud(&fraud_contract, &escrow_id);
    client.release_escrow(&depositor, &escrow_id); // should panic
}

// ─── can_release ─────────────────────────────────────────────────────────────

#[test]
fn test_can_release_returns_true_when_conditions_met() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    let approver = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env, approver.clone()],
    });

    assert!(!client.can_release(&escrow_id)); // no approval yet
    client.approve_release(&approver, &escrow_id);
    assert!(!client.can_release(&escrow_id)); // time lock still active
    advance_ledger(&env, MIN_TIME_LOCK_SECS);
    assert!(client.can_release(&escrow_id)); // now it can
}
#[test]
fn test_admin_transfer_flow() {
    let env = Env::default();
    env.mock_all_auths();
    let (c, admin, _, _) = setup(&env);
    let new_admin = Address::generate(&env);

    c.propose_admin(&admin, &new_admin);
    // common-admin enforces a minimum delay (17280 ledgers) before accept_admin
    env.ledger().with_mut(|li| {
        li.sequence_number += 17_280;
    });
    c.accept_admin(&new_admin);

    // Verify new admin can perform admin actions
    let fraud = Address::generate(&env);
    c.set_fraud_contract(&new_admin, &fraud);
}

#[test]
#[should_panic(expected = "unauthorized")]
fn test_propose_admin_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();
    let (c, _, _, _) = setup(&env);
    let stranger = Address::generate(&env);
    let new_admin = Address::generate(&env);

    c.propose_admin(&stranger, &new_admin);
}

#[test]
#[should_panic(expected = "not pending admin")]
fn test_accept_admin_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();
    let (c, admin, _, _) = setup(&env);
    let new_admin = Address::generate(&env);
    let stranger = Address::generate(&env);

    c.propose_admin(&admin, &new_admin);
    c.accept_admin(&stranger);
}

// ─── set_dispute_contract ────────────────────────────────────────────────────

#[test]
fn test_set_dispute_contract() {
    let env = Env::default();
    env.mock_all_auths();
    let (c, admin, _, _) = setup(&env);
    let dispute_addr = Address::generate(&env);

    c.set_dispute_contract(&admin, &dispute_addr);
}

#[test]
#[should_panic(expected = "unauthorized")]
fn test_set_dispute_contract_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();
    let (c, _, _, _) = setup(&env);
    let stranger = Address::generate(&env);
    let dispute_addr = Address::generate(&env);

    c.set_dispute_contract(&stranger, &dispute_addr);
}

// ─── upgrade ─────────────────────────────────────────────────────────────────

#[test]
#[should_panic(expected = "HostError: Error(Auth, InvalidAction)")]
fn test_upgrade_requires_admin_auth() {
    let env = Env::default();
    let (c, _admin, _, _) = setup(&env);
    // deliberately no mock_all_auths so admin.require_auth panics
    let new_wasm_hash = BytesN::from_array(&env, &[1u8; 32]);
    c.upgrade(&new_wasm_hash);
}

#[test]
#[should_panic(expected = "Wasm does not exist")]
fn test_upgrade_admin_delegates_to_host() {
    let env = Env::default();
    env.mock_all_auths();
    let (c, _admin, _, _) = setup(&env);
    let new_wasm_hash = BytesN::from_array(&env, &[1u8; 32]);
    c.upgrade(&new_wasm_hash);
}

#[test]
#[should_panic(expected = "escrow already finalized")]
fn test_hold_for_fraud_on_released_escrow_fails() {
    let env = Env::default();
    env.mock_all_auths();
    let token_admin = Address::generate(&env);
    let token_addr = deploy_token(&env, &token_admin);
    let admin = Address::generate(&env);
    let oracle = Address::generate(&env);
    let contract_id = env.register(EscrowVaultContract, ());
    let client = EscrowVaultContractClient::new(&env, &contract_id);
    client.initialize(&admin, &token_addr, &oracle);

    let fraud_contract = Address::generate(&env);
    client.set_fraud_contract(&admin, &fraud_contract);

    let depositor = Address::generate(&env);
    let beneficiary = Address::generate(&env);
    mint(&env, &token_admin, &token_addr, &depositor, 1_000_000);

    let escrow_id = client.create_escrow(&EscrowCreateArgs {
        depositor: depositor.clone(),
        campaign_id: 1u64,
        beneficiary: beneficiary.clone(),
        amount: 100_000i128,
        time_lock_duration: MIN_TIME_LOCK_SECS,
        performance_threshold: 0u32,
        expires_in: 999_999u64,
        required_approvers: vec![&env],
    });

    env.ledger().set_timestamp(MIN_TIME_LOCK_SECS + 1);
    client.release_escrow(&depositor, &escrow_id);

    let escrow = client.get_escrow(&escrow_id).unwrap();
    assert!(matches!(escrow.state, EscrowState::Released));

    client.hold_for_fraud(&fraud_contract, &escrow_id);
}
