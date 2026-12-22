
#![no_std]

//! PulsarTrack - Treasury Manager (Soroban)
//!
//! Single-admin treasury for platform fund management on Stellar.
//!
//! Events:
//! - ("treasury", "deposit"): [token: Address, amount: i128]
//! - ("treasury", "withdraw"): [token: Address, recipient: Address, amount: i128]
//! - ("pause", "set"): paused: bool

use soroban_sdk::{
    contract,
    contractimpl,
    contracttype,
    symbol_short,
    token,
    Address,
    Env,
};

// ============================================================
// Configuration
// ============================================================

const INSTANCE_LIFETIME_THRESHOLD: u32 = 17_280;
const INSTANCE_BUMP_AMOUNT: u32 = 86_400;

// ============================================================
// Treasury Storage
// ============================================================

/// Treasury accounting state.
#[contracttype]
#[derive(Clone)]
pub struct TreasuryState {
    /// Internally tracked treasury balance.
    pub balance: i128,

    /// Cumulative deposited amount.
    pub total_deposited: i128,

    /// Cumulative withdrawn amount.
    pub total_withdrawn: i128,
}

/// Persistent instance storage keys.
///
/// Existing variants are retained for storage compatibility.
#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    PendingAdmin,
    State,
    TokenAddress,
    Paused,
}

// ============================================================
// Contract Definition
// ============================================================

#[contract]
pub struct TreasuryManagerContract;

// ============================================================
// Contract Implementation
// ============================================================

#[contractimpl]
impl TreasuryManagerContract {

    // --------------------------------------------------------
    // Initialization
    // --------------------------------------------------------

    /// Initializes the treasury contract.
    ///
    /// Can only be executed once.
    ///
    /// The admin must authorize the initialization transaction.
    pub fn initialize(
        env: Env,
        admin: Address,
        token: Address,
    ) {
        let storage = env.storage().instance();

        Self::bump_instance(&env);

        if storage.has(&DataKey::Admin) {
            panic!("already initialized");
        }

        admin.require_auth();

        storage.set(&DataKey::Admin, &admin);
        storage.set(&DataKey::Paused, &false);
        storage.set(&DataKey::TokenAddress, &token);

        let state = TreasuryState {
            balance: 0,
            total_deposited: 0,
            total_withdrawn: 0,
        };

        storage.set(&DataKey::State, &state);
    }

    // --------------------------------------------------------
    // Deposits
    // --------------------------------------------------------

    /// Deposits tokens into the treasury.
    ///
    /// The sender must authorize the transfer.
    ///
    /// CEI pattern:
    /// 1. Validate the operation.
    /// 2. Update internal accounting.
    /// 3. Execute the token transfer.
    ///
    /// Soroban transaction rollback protects storage changes
    /// if the token transfer fails.
    pub fn deposit(
        env: Env,
        sender: Address,
        amount: i128,
    ) {
        Self::require_not_paused(&env);
        Self::bump_instance(&env);

        sender.require_auth();

        Self::require_positive_amount(amount);

        let token_address = Self::get_token_address(&env);

        let mut state = Self::get_treasury_state(&env);

        state.balance = state
            .balance
            .checked_add(amount)
            .expect("balance overflow");

        state.total_deposited = state
            .total_deposited
            .checked_add(amount)
            .expect("total_deposited overflow");

        Self::save_treasury_state(&env, &state);

        // External token interaction.
        let token_client = token::Client::new(
            &env,
            &token_address,
        );

        token_client.transfer(
            &sender,
            &env.current_contract_address(),
            &amount,
        );

        // Deposit event.
        env.events().publish(
            (
                symbol_short!("treasury"),
                symbol_short!("deposit"),
            ),
            (token_address, amount),
        );
    }

    // --------------------------------------------------------
    // Withdrawals
    // --------------------------------------------------------

    /// Withdraws tokens from the treasury.
    ///
    /// Only the current admin can authorize withdrawals.
    ///
    /// Uses the actual on-chain token balance as the authoritative
    /// source for available withdrawal funds.
    pub fn withdraw(
        env: Env,
        admin: Address,
        recipient: Address,
        amount: i128,
    ) {
        Self::require_not_paused(&env);
        Self::bump_instance(&env);

        Self::require_admin(&env, &admin);

        Self::require_positive_amount(amount);

        let token_address = Self::get_token_address(&env);

        let token_client = token::Client::new(
            &env,
            &token_address,
        );

        let contract_address = env.current_contract_address();

        // Read actual on-chain balance.
        let actual_balance = token_client.balance(
            &contract_address,
        );

        if amount > actual_balance {
            panic!("insufficient on-chain token balance");
        }

        let mut state = Self::get_treasury_state(&env);

        state.balance = actual_balance
            .checked_sub(amount)
            .expect("balance underflow");

        state.total_withdrawn = state
            .total_withdrawn
            .checked_add(amount)
            .expect("total_withdrawn overflow");

        Self::save_treasury_state(&env, &state);

        // Execute token transfer.
        token_client.transfer(
            &contract_address,
            &recipient,
            &amount,
        );

        // Withdrawal event.
        env.events().publish(
            (
                symbol_short!("treasury"),
                symbol_short!("withdraw"),
            ),
            (token_address, recipient, amount),
        );
    }

    // --------------------------------------------------------
    // Balance Synchronization
    // --------------------------------------------------------

    /// Synchronizes internal accounting with the actual token balance.
    ///
    /// Anyone can call this function because it does not transfer
    /// funds or change administrative permissions.
    pub fn sync_balance(env: Env) {
        Self::bump_instance(&env);

        let token_address = Self::get_token_address(&env);

        let actual_balance = token::Client::new(
            &env,
            &token_address,
        )
        .balance(&env.current_contract_address());

        let mut state = Self::get_treasury_state(&env);

        state.balance = actual_balance;

        Self::save_treasury_state(&env, &state);
    }

    // --------------------------------------------------------
    // Treasury Queries
    // --------------------------------------------------------

    /// Returns the current treasury accounting state.
    pub fn get_state(env: Env) -> TreasuryState {
        Self::bump_instance(&env);

        Self::get_treasury_state(&env)
    }

    /// Returns the configured treasury token address.
    pub fn get_token(env: Env) -> Address {
        Self::bump_instance(&env);

        Self::get_token_address(&env)
    }

    // --------------------------------------------------------
    // Pause Management
    // --------------------------------------------------------

    /// Pauses or unpauses the treasury.
    ///
    /// Only the current admin can change the pause state.
    ///
    /// Fund-moving operations remain unavailable while paused.
    pub fn set_paused(
        env: Env,
        admin: Address,
        paused: bool,
    ) {
        Self::bump_instance(&env);

        Self::require_admin(&env, &admin);

        env.storage()
            .instance()
            .set(&DataKey::Paused, &paused);

        env.events().publish(
            (
                symbol_short!("pause"),
                symbol_short!("set"),
            ),
            paused,
        );
    }

    /// Returns whether the treasury is currently paused.
    pub fn is_paused(env: Env) -> bool {
        Self::bump_instance(&env);

        Self::is_contract_paused(&env)
    }

    // --------------------------------------------------------
    // Admin Management
    // --------------------------------------------------------

    /// Proposes a new treasury administrator.
    ///
    /// The current admin must authorize the proposal.
    pub fn propose_admin(
        env: Env,
        current_admin: Address,
        new_admin: Address,
    ) {
        Self::bump_instance(&env);

        pulsar_common_admin::propose_admin(
            &env,
            &DataKey::Admin,
            &DataKey::PendingAdmin,
            current_admin,
            new_admin,
        );
    }

    /// Accepts a pending administrator transfer.
    ///
    /// The proposed administrator must authorize acceptance.
    pub fn accept_admin(
        env: Env,
        new_admin: Address,
    ) {
        Self::bump_instance(&env);

        pulsar_common_admin::accept_admin(
            &env,
            &DataKey::Admin,
            &DataKey::PendingAdmin,
            new_admin,
        );
    }

    // ========================================================
    // Internal Helpers
    // ========================================================

    /// Extends the contract instance storage lifetime.
    fn bump_instance(env: &Env) {
        env.storage()
            .instance()
            .extend_ttl(
                INSTANCE_LIFETIME_THRESHOLD,
                INSTANCE_BUMP_AMOUNT,
            );
    }

    /// Validates that the supplied amount is positive.
    fn require_positive_amount(amount: i128) {
        if amount <= 0 {
            panic!("amount must be positive");
        }
    }

    /// Returns the configured treasury token address.
    fn get_token_address(env: &Env) -> Address {
        env.storage()
            .instance()
            .get(&DataKey::TokenAddress)
            .expect("treasury token not initialized")
    }

    /// Returns the current treasury accounting state.
    fn get_treasury_state(env: &Env) -> TreasuryState {
        env.storage()
            .instance()
            .get(&DataKey::State)
            .expect("treasury state not initialized")
    }

    /// Persists treasury accounting state.
    fn save_treasury_state(
        env: &Env,
        state: &TreasuryState,
    ) {
        env.storage()
            .instance()
            .set(&DataKey::State, state);
    }

    /// Checks whether the treasury is paused.
    fn is_contract_paused(env: &Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    /// Prevents fund-moving operations while paused.
    fn require_not_paused(env: &Env) {
        if Self::is_contract_paused(env) {
            panic!("contract is paused");
        }
    }

    /// Validates the current administrator and authorization.
    fn require_admin(
        env: &Env,
        admin: &Address,
    ) {
        admin.require_auth();

        let stored_admin: Address = env.storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("treasury admin not initialized");

        if *admin != stored_admin {
            panic!("unauthorized");
        }
    }
}

// ============================================================
// Tests
// ============================================================

mod test;
