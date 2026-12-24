#![no_std]

//! Upto settlement kernel.
//!
//! Settles an "up to" payment: the payer authorizes a maximum amount once,
//! and the facilitator later settles any actual amount within that maximum.
//! Settlement is atomic: the kernel approves itself on the payer's behalf,
//! pulls the actual amount to the payee and clears the allowance in the same
//! invocation.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error,
    token::Client as TokenClient, Address, BytesN, Env, IntoVal,
};

/// Terms the payer signs. The actual settled amount is not part of the terms;
/// it is supplied (and signed) by the facilitator at settlement time.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettlementTerms {
    /// Account whose funds are debited.
    pub payer: Address,
    /// Token contract (SEP-41) used for the payment.
    pub asset: Address,
    /// Account that receives the settled amount.
    pub pay_to: Address,
    /// Account allowed to choose the actual amount and submit settlement.
    pub facilitator: Address,
    /// Upper bound on the settled amount, in the token's atomic units.
    pub max_amount: i128,
    /// First ledger (inclusive) at which settlement is allowed.
    pub valid_after_ledger: u32,
    /// Last ledger (inclusive) at which settlement is allowed; also used as
    /// the expiration ledger of the inline token approval.
    pub deadline_ledger: u32,
    /// Identifies the payment, chosen by the payer's client and kept across its
    /// retries. The kernel neither stores nor checks it: refusing a second
    /// settlement of the same payment is the facilitator's job.
    pub payment_id: BytesN<32>,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    InvalidMaximum = 1,
    InvalidActualAmount = 2,
    ExceedsMaximum = 3,
    Expired = 4,
    NotYetValid = 5,
    InvalidValidityWindow = 6,
    DeadlineTooFar = 7,
    InvalidPayee = 8,
}

/// Emitted once per successful settlement, so off-chain reconciliation can tie
/// the token transfer to the payment, the facilitator and the signed maximum.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Settled {
    #[topic]
    pub payer: Address,
    #[topic]
    pub facilitator: Address,
    #[topic]
    pub payment_id: BytesN<32>,
    pub asset: Address,
    pub pay_to: Address,
    pub actual_amount: i128,
    pub max_amount: i128,
}

#[contract]
pub struct UptoSettlementKernel;

/// Rejects terms or amounts that must never settle, before any authorization
/// or token call is made.
fn validate_settlement(env: &Env, kernel: &Address, terms: &SettlementTerms, actual_amount: i128) {
    if terms.max_amount <= 0 {
        panic_with_error!(env, Error::InvalidMaximum);
    }
    if actual_amount <= 0 {
        panic_with_error!(env, Error::InvalidActualAmount);
    }
    if actual_amount > terms.max_amount {
        panic_with_error!(env, Error::ExceedsMaximum);
    }
    if terms.valid_after_ledger > terms.deadline_ledger {
        panic_with_error!(env, Error::InvalidValidityWindow);
    }
    // The kernel has no way to move tokens out, so paying it locks them.
    if terms.pay_to == *kernel {
        panic_with_error!(env, Error::InvalidPayee);
    }
    let ledger = env.ledger();
    let sequence = ledger.sequence();
    if sequence < terms.valid_after_ledger {
        panic_with_error!(env, Error::NotYetValid);
    }
    if sequence > terms.deadline_ledger {
        panic_with_error!(env, Error::Expired);
    }
    // The deadline is also the allowance expiry, which the token refuses past
    // this ledger; failing here names the cause instead of a token error.
    if terms.deadline_ledger > ledger.max_live_until_ledger() {
        panic_with_error!(env, Error::DeadlineTooFar);
    }
}

#[contractimpl]
impl UptoSettlementKernel {
    /// Settles `actual_amount` (at most `terms.max_amount`) from the payer to
    /// `terms.pay_to` in a single atomic invocation.
    ///
    /// Authorization:
    /// - The payer signs `settle(terms)` only, so one signature covers any
    ///   amount up to `max_amount`. The payer's authorization tree must also
    ///   include both nested `approve` calls on the token made below.
    /// - The facilitator signs `settle(terms, actual_amount)`, binding the
    ///   exact amount being settled.
    ///
    /// Any failure (validation, auth, or token transfer) reverts the whole
    /// invocation, including the inline approval.
    pub fn settle(env: Env, terms: SettlementTerms, actual_amount: i128) {
        let kernel = env.current_contract_address();
        validate_settlement(&env, &kernel, &terms, actual_amount);

        // The payer authorizes the terms but not the actual amount, which is
        // decided later by the facilitator. Hence explicit args here.
        terms
            .payer
            .require_auth_for_args((terms.clone(),).into_val(&env));
        // The facilitator authorizes the full invocation args
        // `(terms, actual_amount)`; plain `require_auth` binds exactly those.
        terms.facilitator.require_auth();

        let token = TokenClient::new(&env, &terms.asset);
        // Grant the kernel an allowance of `max_amount` until the deadline.
        // This overwrites any existing allowance, so a pre-existing approval
        // cannot be used to settle without this nested payer authorization.
        token.approve(
            &terms.payer,
            &kernel,
            &terms.max_amount,
            &terms.deadline_ledger,
        );
        // Pull only the actual amount; the facilitator's signature binds it.
        token.transfer_from(&kernel, &terms.payer, &terms.pay_to, &actual_amount);
        // Clear what the payment did not use. This runs even when nothing is
        // left: the payer signs the call before the actual amount is known.
        token.approve(&terms.payer, &kernel, &0, &terms.deadline_ledger);

        Settled {
            payer: terms.payer,
            facilitator: terms.facilitator,
            payment_id: terms.payment_id,
            asset: terms.asset,
            pay_to: terms.pay_to,
            actual_amount,
            max_amount: terms.max_amount,
        }
        .publish(&env);
    }
}

#[cfg(test)]
mod test;
