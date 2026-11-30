use soroban_sdk::{testutils::ContractFunctionSet, Env, IntoVal, Symbol, Val};

pub struct Stub;

impl ContractFunctionSet for Stub {
    fn call(&self, func: &str, env: Env, _args: &[Val]) -> Option<Val> {
        let value: Val = match func {
            "decimals" => 7u32.into_val(&env),
            "balance" | "total_supply" | "supply" | "allowance" | "spendable_balance" => {
                1_000_000_000_000i128.into_val(&env)
            }
            "symbol" | "name" => Symbol::new(&env, "TKN").into_val(&env),
            _ => ().into_val(&env),
        };
        Some(value)
    }
}
