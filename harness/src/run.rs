use std::panic::{catch_unwind, AssertUnwindSafe};

use soroban_sdk::{
    testutils::{MockAuth, MockAuthInvoke, Snapshot},
    xdr::{
        ContractEventBody, ContractId, Hash, LedgerEntryData, LedgerKey, ScAddress, ScErrorType,
        ScSpecEntry, ScSpecFunctionV0, ScVal,
    },
    Address, Env, Symbol, TryFromVal, Val, Vec as SorobanVec,
};

use crate::stub::Stub;
use crate::values::{Generator, Shape};

const SETUP_FUNCTIONS: [&str; 5] = ["initialize", "initialise", "init", "__init", "setup"];

pub struct Fixture {
    pub entries: Vec<ScSpecEntry>,
    pub snapshot: Snapshot,
    pub address: String,
    pub setup: Vec<(String, Outcome)>,
    pub stubs: Vec<[u8; 32]>,
    pub roles: Vec<(String, ScAddress)>,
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
    pub executable_changed: bool,
    pub existing_changed: bool,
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
    let outcome = match result {
        Ok(result) => classify(result),
        Err(_) => Outcome::Trapped,
    };
    if std::env::var("PROBE_DIAGNOSE").is_ok() && outcome != Outcome::Succeeded {
        let events = env.host().get_diagnostic_events().unwrap_or_default();
        let last: Vec<String> = events
            .0
            .iter()
            .rev()
            .take(4)
            .map(|e| format!("{:?}", e.event))
            .collect();
        eprintln!(
            "DIAG {} -> {:?}\n  {}",
            function.name.to_utf8_string_lossy(),
            outcome,
            last.join("\n  ").chars().take(900).collect::<String>()
        );
    }
    outcome
}

const MAX_REPAIRS: usize = 8;

fn remember_roles(
    env: &Env,
    function: &ScSpecFunctionV0,
    arguments: &[crate::values::Argument],
    roles: &mut Vec<(String, ScAddress)>,
) {
    for (input, argument) in function.inputs.iter().zip(arguments) {
        if !matches!(input.type_, soroban_sdk::xdr::ScSpecTypeDef::Address) {
            continue;
        }
        let name = input.name.to_utf8_string_lossy();
        if roles.iter().any(|(known, _)| *known == name) {
            continue;
        }
        if let Ok(ScVal::Address(address)) = ScVal::try_from_val(env, &argument.value) {
            roles.push((name, address));
        }
    }
}

fn call_targets(env: &Env) -> Vec<[u8; 32]> {
    let Ok(events) = env.host().get_diagnostic_events() else {
        return Vec::new();
    };
    events
        .0
        .iter()
        .filter_map(|host_event| {
            let ContractEventBody::V0(body) = &host_event.event.body;
            let is_call = matches!(body.topics.first(), Some(ScVal::Symbol(name)) if name.0.to_utf8_string_lossy() == "fn_call");
            match (is_call, body.topics.get(1)) {
                (true, Some(ScVal::Bytes(bytes))) => bytes.0.as_slice().try_into().ok(),
                _ => None,
            }
        })
        .collect()
}

fn missing_callee(env: &Env, known: &[[u8; 32]]) -> Option<[u8; 32]> {
    let targets = call_targets(env);
    let own = *targets.first()?;
    targets
        .into_iter()
        .rev()
        .find(|id| *id != own && !known.contains(id))
}

fn stubbed(env: &Env, stubs: &[[u8; 32]]) {
    for id in stubs {
        let address = Address::try_from_val(env, &ScAddress::Contract(ContractId(Hash(*id))))
            .expect("a contract address");
        let _ = catch_unwind(AssertUnwindSafe(|| env.register_at(&address, Stub, ())));
    }
}

enum Attempt {
    Ready(Fixture),
    Needs([u8; 32]),
    Failed(String),
}

const SETUP_CPU: u64 = 2_000_000_000;
const SETUP_MEMORY: u64 = 400_000_000;

fn attempt(wasm: &[u8], entries: &[ScSpecEntry], stubs: &[[u8; 32]]) -> Attempt {
    let env = Env::default();
    env.mock_all_auths();
    env.cost_estimate()
        .budget()
        .reset_limits(SETUP_CPU, SETUP_MEMORY);
    stubbed(&env, stubs);
    let generator = Generator::new(&env, entries);
    let constructor = functions(entries)
        .into_iter()
        .find(|f| f.name.to_utf8_string_lossy() == "__constructor");
    let mut roles: Vec<(String, ScAddress)> = Vec::new();
    let constructor_values: Vec<Val> = match constructor {
        Some(function) => match generator.arguments(function, None) {
            Some(arguments) => {
                remember_roles(&env, function, &arguments, &mut roles);
                arguments
                    .into_iter()
                    .map(|argument| argument.value)
                    .collect()
            }
            None => {
                return Attempt::Failed(
                    "a constructor argument has a type the harness cannot build".into(),
                )
            }
        },
        None => Vec::new(),
    };
    let constructor_arguments = SorobanVec::<Val>::from_slice(&env, &constructor_values);
    let address = match catch_unwind(AssertUnwindSafe(|| {
        env.register(wasm, constructor_arguments)
    })) {
        Ok(address) => address,
        Err(_) => {
            return match missing_callee(&env, stubs) {
                Some(id) => Attempt::Needs(id),
                None => Attempt::Failed(
                    "the contract could not be deployed with plain constructor arguments".into(),
                ),
            }
        }
    };

    let mut setup = Vec::new();
    for function in functions(entries) {
        let name = function.name.to_utf8_string_lossy();
        if !SETUP_FUNCTIONS.contains(&name.as_str()) {
            continue;
        }
        let Some(arguments) = generator.arguments(function, None) else {
            continue;
        };
        remember_roles(&env, function, &arguments, &mut roles);
        let values: Vec<Val> = arguments.iter().map(|argument| argument.value).collect();
        let outcome = invoke(&env, &address, function, &values);
        if outcome != Outcome::Succeeded {
            if let Some(id) = missing_callee(&env, stubs) {
                return Attempt::Needs(id);
            }
        }
        setup.push((name, outcome));
    }

    let text = address.to_string();
    let mut buffer = [0u8; 56];
    text.copy_into_slice(&mut buffer);
    Attempt::Ready(Fixture {
        entries: entries.to_vec(),
        snapshot: env.to_snapshot(),
        address: String::from_utf8_lossy(&buffer).into_owned(),
        setup,
        stubs: stubs.to_vec(),
        roles,
    })
}

pub fn prepare(wasm: &[u8], entries: Vec<ScSpecEntry>) -> Result<Fixture, String> {
    let mut stubs: Vec<[u8; 32]> = Vec::new();
    for _ in 0..=MAX_REPAIRS {
        match attempt(wasm, &entries, &stubs) {
            Attempt::Ready(fixture) => return Ok(fixture),
            Attempt::Failed(reason) => return Err(reason),
            Attempt::Needs(id) => stubs.push(id),
        }
    }
    Err("the contract needs more than a few other contracts to set up".into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Actor {
    Everyone,
    Nobody,
    Stranger,
}

fn executable(state: &[(LedgerKey, LedgerEntryData)], target: &ScAddress) -> Option<String> {
    state.iter().find_map(|(_, data)| match data {
        LedgerEntryData::ContractData(entry) if entry.contract == *target => match &entry.val {
            ScVal::ContractInstance(instance) => Some(format!("{:?}", instance.executable)),
            _ => None,
        },
        _ => None,
    })
}

pub fn call(
    fixture: &Fixture,
    function: &ScSpecFunctionV0,
    authorised: bool,
    changed: Option<(usize, Shape)>,
) -> Option<Call> {
    let actor = if authorised {
        Actor::Everyone
    } else {
        Actor::Nobody
    };
    call_with(fixture, function, actor, changed, None)
}

pub fn call_as_stranger(fixture: &Fixture, function: &ScSpecFunctionV0) -> Option<Call> {
    call_with(fixture, function, Actor::Stranger, None, None)
}

pub fn call_as_role(
    fixture: &Fixture,
    function: &ScSpecFunctionV0,
    role: &ScAddress,
) -> Option<Call> {
    call_with(fixture, function, Actor::Everyone, None, Some(role))
}

fn call_with(
    fixture: &Fixture,
    function: &ScSpecFunctionV0,
    actor: Actor,
    changed: Option<(usize, Shape)>,
    forced: Option<&ScAddress>,
) -> Option<Call> {
    let env = Env::from_snapshot(fixture.snapshot.clone());
    stubbed(&env, &fixture.stubs);
    if actor == Actor::Everyone {
        env.mock_all_auths();
    }
    env.cost_estimate().budget().reset_default();
    let address = Address::from_str(&env, &fixture.address);
    let stranger = (actor == Actor::Stranger).then(|| {
        Address::try_from_val(&env, &ScAddress::Contract(ContractId(Hash([0xAA; 32]))))
            .expect("a contract address")
    });
    let mut generator = Generator::new(&env, &fixture.entries).with_roles(fixture.roles.clone());
    if let Some(stranger) = &stranger {
        generator = generator.with_stranger(stranger.clone());
    } else if let Some(role) = forced {
        generator =
            generator.with_stranger(Address::try_from_val(&env, role).expect("a role address"));
    }
    let arguments = generator.arguments(function, changed)?;
    let values: Vec<Val> = arguments.iter().map(|argument| argument.value).collect();
    if let Some(stranger) = &stranger {
        let name = function.name.to_utf8_string_lossy();
        env.mock_auths(&[MockAuth {
            address: stranger,
            invoke: &MockAuthInvoke {
                contract: &address,
                fn_name: &name,
                args: SorobanVec::<Val>::from_slice(&env, &values),
                sub_invokes: &[],
            },
        }]);
    }
    let target: ScAddress = (&address).try_into().ok()?;
    let before = state(&env.to_snapshot());
    let outcome = invoke(&env, &address, function, &values);
    let after = state(&env.to_snapshot());
    let changed_state = after != before;
    let existing_changed = before.iter().any(|(key, value)| {
        after
            .iter()
            .find(|(other, _)| other == key)
            .is_some_and(|(_, now)| now != value)
    });
    let executable_changed = executable(&before, &target) != executable(&after, &target);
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
        executable_changed,
        existing_changed,
    })
}
