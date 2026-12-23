//! The part of a SEP-41 token the kernel and its tests use, written without
//! the Stellar asset contract. For tests only: `mint` is open to anyone.

use soroban_sdk::{contract, contractimpl, contracttype, Address, Env};

#[contracttype]
enum Key {
    Balance(Address),
    Allowance(Address, Address),
}

#[contract]
pub struct PlainToken;

#[contractimpl]
impl PlainToken {
    pub fn mint(env: Env, to: Address, amount: i128) {
        let balance = Self::balance(env.clone(), to.clone());
        set_balance(&env, to, balance + amount);
    }

    pub fn balance(env: Env, id: Address) -> i128 {
        let key = Key::Balance(id);
        env.storage().persistent().get(&key).unwrap_or(0)
    }

    pub fn allowance(env: Env, from: Address, spender: Address) -> i128 {
        let stored: Option<(i128, u32)> = env
            .storage()
            .persistent()
            .get(&Key::Allowance(from, spender));
        match stored {
            Some((amount, expiration)) if env.ledger().sequence() <= expiration => amount,
            _ => 0,
        }
    }

    pub fn approve(env: Env, from: Address, spender: Address, amount: i128, expiration: u32) {
        from.require_auth();
        let key = Key::Allowance(from, spender);
        env.storage().persistent().set(&key, &(amount, expiration));
    }

    pub fn transfer_from(env: Env, spender: Address, from: Address, to: Address, amount: i128) {
        spender.require_auth();
        let key = Key::Allowance(from.clone(), spender);
        let (allowed, expiration): (i128, u32) = env.storage().persistent().get(&key).unwrap();
        assert!(amount <= allowed && env.ledger().sequence() <= expiration);
        env.storage()
            .persistent()
            .set(&key, &(allowed - amount, expiration));

        let balance = Self::balance(env.clone(), from.clone());
        assert!(amount <= balance);
        set_balance(&env, from, balance - amount);
        let balance = Self::balance(env.clone(), to.clone());
        set_balance(&env, to, balance + amount);
    }
}

fn set_balance(env: &Env, id: Address, amount: i128) {
    env.storage().persistent().set(&Key::Balance(id), &amount);
}
