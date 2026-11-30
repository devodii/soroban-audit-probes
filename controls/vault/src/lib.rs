#![no_std]
//! Control contract for the probes. Without the `fixed` feature it carries three
//! bugs found in real audits: a write with no authorisation, a signed amount that
//! is never checked, and an admin change that anyone can make. It never calls an
//! auth function at all. With `fixed` it has the matching fixes.

use soroban_sdk::{contract, contractimpl, contracttype, panic_with_error, Address, Env};

#[contracttype]
enum Key {
    Admin,
    Balance(Address),
}

#[soroban_sdk::contracterror]
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Error {
    NotPositive = 1,
}

#[contract]
pub struct Vault;

#[contractimpl]
impl Vault {
    pub fn initialize(env: Env, admin: Address) {
        #[cfg(feature = "fixed")]
        admin.require_auth();
        if cfg!(feature = "fixed") {
            assert!(!env.storage().instance().has(&Key::Admin), "already initialised");
        }
        env.storage().instance().set(&Key::Admin, &admin);
    }

    pub fn deposit(env: Env, user: Address, amount: i128) {
        #[cfg(feature = "fixed")]
        {
            user.require_auth();
            if amount <= 0 {
                panic_with_error!(&env, Error::NotPositive);
            }
        }
        let key = Key::Balance(user);
        let balance: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        env.storage().persistent().set(&key, &(balance + amount));
    }

    pub fn set_admin(env: Env, new_admin: Address) {
        #[cfg(feature = "fixed")]
        {
            let admin: Address = env.storage().instance().get(&Key::Admin).unwrap();
            admin.require_auth();
        }
        env.storage().instance().set(&Key::Admin, &new_admin);
    }

    pub fn balance(env: Env, user: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&Key::Balance(user))
            .unwrap_or(0)
    }
}
