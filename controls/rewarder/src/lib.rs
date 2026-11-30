#![no_std]
use soroban_sdk::{contract, contractimpl, contracttype, Address, BytesN, Env};

#[contracttype]
enum Key {
    Operator,
}

fn has_operator_role(env: &Env, who: &Address) -> bool {
    env.storage()
        .instance()
        .get::<_, Address>(&Key::Operator)
        .is_some_and(|operator| operator == *who)
}

#[contract]
pub struct Rewarder;

#[contractimpl]
impl Rewarder {
    pub fn initialize(env: Env, operator: Address) {
        operator.require_auth();
        if cfg!(feature = "fixed") {
            assert!(!env.storage().instance().has(&Key::Operator), "already initialised");
        }
        env.storage().instance().set(&Key::Operator, &operator);
    }

    // Finding 305: the role check runs but its answer is thrown away in the vulnerable build
    pub fn upgrade(env: Env, admin: Address, new_wasm_hash: BytesN<32>) {
        admin.require_auth();
        let allowed = has_operator_role(&env, &admin);
        if cfg!(feature = "fixed") {
            assert!(allowed, "not an operator");
        }
        env.deployer().update_current_contract_wasm(new_wasm_hash);
    }
}
