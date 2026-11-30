use std::panic::{catch_unwind, AssertUnwindSafe};

use soroban_sdk::{
    testutils::Snapshot,
    xdr::{LedgerEntryData, LedgerKey, ScErrorType, ScSpecEntry, ScSpecFunctionV0},
    Address, Env, Symbol, Val, Vec as SorobanVec,
};

use crate::values::{Generator, Shape};

const SETUP_FUNCTIONS: [&str; 5] = ["initialize", "initialise", "init", "__init", "setup"];

pub struct Fixture {
    pub entries: Vec<ScSpecEntry>,
    pub snapshot: Snapshot,
    pub address: String,
    pub setup: Vec<(String, Outcome)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Succeeded,
    ContractError(u32),
    AuthRefused,
    OutOfBudget,
    Trapped,
    Other(String),
}

impl Outcome {
    pub fn label(&self) -> String {
        match self {
            Outcome::Succeeded => "ok".into(),
            Outcome::ContractError(code) => format!("contract error {code}"),
            Outcome::AuthRefused => "auth refused".into(),
            Outcome::OutOfBudget => "out of budget".into(),
            Outcome::Trapped => "trap".into(),
            Outcome::Other(text) => text.clone(),
        }
    }
}

pub struct Call {
    pub function: String,
    pub arguments: Vec<(String, String)>,
    pub outcome: Outcome,
    pub changed_state: bool,
    pub names_the_address: bool,
}

pub fn functions(entries: &[ScSpecEntry]) -> Vec<&ScSpecFunctionV0> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            ScSpecEntry::FunctionV0(function) => Some(function),
            _ => None,
        })
        .collect()
}

fn state(snapshot: &Snapshot) -> Vec<(LedgerKey, LedgerEntryData)> {
    snapshot
        .ledger
        .ledger_entries
        .iter()
        .map(|(key, (entry, _))| ((**key).clone(), entry.data.clone()))
        .collect()
}

fn classify(
    result: Result<
        Result<Val, soroban_sdk::ConversionError>,
        Result<soroban_sdk::Error, soroban_sdk::InvokeError>,
    >,
) -> Outcome {
    match result {
        Ok(_) => Outcome::Succeeded,
        Err(Ok(error)) if error.is_type(ScErrorType::Contract) => {
            Outcome::ContractError(error.get_code())
        }
        Err(Ok(error)) if error.is_type(ScErrorType::Auth) => Outcome::AuthRefused,
        Err(Ok(error)) if error.is_type(ScErrorType::Budget) => Outcome::OutOfBudget,
        Err(Ok(error)) if error.is_type(ScErrorType::WasmVm) => Outcome::Trapped,
        Err(Ok(error)) => Outcome::Other(format!("{error:?}")),
        Err(Err(_)) => Outcome::Trapped,
    }
}

fn invoke(env: &Env, address: &Address, function: &ScSpecFunctionV0, values: &[Val]) -> Outcome {
    let name = Symbol::new(env, &function.name.to_utf8_string_lossy());
    let arguments = SorobanVec::<Val>::from_slice(env, values);
    let result = catch_unwind(AssertUnwindSafe(|| {
        env.try_invoke_contract::<Val, soroban_sdk::Error>(address, &name, arguments)
    }));
    match result {
        Ok(result) => classify(result),
        Err(_) => Outcome::Trapped,
    }
}

pub fn prepare(wasm: &[u8], entries: Vec<ScSpecEntry>) -> Result<Fixture, String> {
    let env = Env::default();
    env.mock_all_auths();
    env.cost_estimate().budget().reset_default();
    let generator = Generator::new(&env, &entries);
    let constructor = functions(&entries)
        .into_iter()
        .find(|f| f.name.to_utf8_string_lossy() == "__constructor");
    let constructor_values: Vec<Val> = match constructor {
        Some(function) => generator
            .arguments(function, None)
            .ok_or("a constructor argument has a type the harness cannot build")?
            .into_iter()
            .map(|argument| argument.value)
            .collect(),
        None => Vec::new(),
    };
    let constructor_arguments = SorobanVec::<Val>::from_slice(&env, &constructor_values);
    let address = catch_unwind(AssertUnwindSafe(|| {
        env.register(wasm, constructor_arguments)
    }))
    .map_err(|_| {
        "the contract could not be deployed with plain constructor arguments".to_string()
    })?;

    let mut setup = Vec::new();
    for function in functions(&entries) {
        let name = function.name.to_utf8_string_lossy();
        if !SETUP_FUNCTIONS.contains(&name.as_str()) {
            continue;
        }
        let Some(arguments) = generator.arguments(function, None) else {
            continue;
        };
        let values: Vec<Val> = arguments.iter().map(|argument| argument.value).collect();
        setup.push((name, invoke(&env, &address, function, &values)));
    }

    let text = address.to_string();
    let mut buffer = [0u8; 56];
    text.copy_into_slice(&mut buffer);
    Ok(Fixture {
        entries,
        snapshot: env.to_snapshot(),
        address: String::from_utf8_lossy(&buffer).into_owned(),
        setup,
    })
}

pub fn call(
    fixture: &Fixture,
    function: &ScSpecFunctionV0,
    authorised: bool,
    changed: Option<(usize, Shape)>,
) -> Option<Call> {
    let env = Env::from_snapshot(fixture.snapshot.clone());
    if authorised {
        env.mock_all_auths();
    }
    env.cost_estimate().budget().reset_default();
    let address = Address::from_str(&env, &fixture.address);
    let generator = Generator::new(&env, &fixture.entries);
    let arguments = generator.arguments(function, changed)?;
    let values: Vec<Val> = arguments.iter().map(|argument| argument.value).collect();
    let before = state(&env.to_snapshot());
    let outcome = invoke(&env, &address, function, &values);
    let after = state(&env.to_snapshot());
    let changed_state = after != before;
    let needles = generator.addresses();
    let names_the_address =
        after
            .iter()
            .filter(|entry| !before.contains(entry))
            .any(|(key, data)| {
                let text = format!("{key:?}{data:?}");
                needles.iter().any(|needle| text.contains(needle))
            });
    Some(Call {
        function: function.name.to_utf8_string_lossy(),
        arguments: arguments
            .into_iter()
            .map(|argument| (argument.name, argument.shown))
            .collect(),
        outcome,
        changed_state,
        names_the_address,
    })
}
