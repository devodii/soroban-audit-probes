use soroban_sdk::xdr::{ScSpecFunctionV0, ScSpecTypeDef};

use crate::catalog::{entries, Entry};
use crate::report::{CallRecord, FunctionRecord, ProbeResult, Verdict};
use crate::run::{call, call_as_role, call_as_stranger, functions, Call, Fixture, Outcome};
use crate::values::Shape;

const MAX_SAMPLES: usize = 3;

struct Working<'a> {
    function: &'a ScSpecFunctionV0,
    baseline: Call,
}

fn record(call: &Call, step: &'static str) -> CallRecord {
    CallRecord {
        step,
        function: call.function.clone(),
        args: call
            .arguments
            .iter()
            .map(|(name, shown)| (name.clone(), shown.clone().into()))
            .collect(),
        result: call.outcome.label(),
        changed_state: call.changed_state,
    }
}

fn is_initialiser(name: &str) -> bool {
    ["init", "setup"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn acts_for_an_address(function: &ScSpecFunctionV0) -> bool {
    function.inputs.iter().any(|input| {
        matches!(
            input.type_,
            ScSpecTypeDef::Address | ScSpecTypeDef::MuxedAddress
        )
    })
}

fn is_signed(ty: &ScSpecTypeDef) -> bool {
    matches!(
        ty,
        ScSpecTypeDef::I32 | ScSpecTypeDef::I64 | ScSpecTypeDef::I128 | ScSpecTypeDef::I256
    )
}

struct Tally {
    flagged: Vec<(String, Vec<Call>)>,
    samples: Vec<Call>,
    clean: usize,
    tried: usize,
}

impl Tally {
    fn new() -> Self {
        Self {
            flagged: Vec::new(),
            samples: Vec::new(),
            clean: 0,
            tried: 0,
        }
    }

    fn sample(&mut self, call: &Call) {
        if self.samples.len() < MAX_SAMPLES {
            self.samples.push(call_copy(call));
        }
    }
}

fn settle(entry: &Entry, tally: Tally) -> ProbeResult {
    let (probe, citations) = (entry.id(), entry.cites.as_slice());
    let (first, change) = (entry.first_step(), entry.change());
    let Tally {
        flagged,
        samples,
        clean,
        tried,
    } = tally;
    let (outcome, reason, function, calls) = if !flagged.is_empty() {
        let names: Vec<&str> = flagged.iter().map(|(name, _)| name.as_str()).collect();
        (
            Verdict::Flagged,
            format!(
                "accepted the changed input and changed state in {}",
                names.join(", ")
            ),
            Some(flagged[0].0.clone()),
            flagged
                .iter()
                .flat_map(|(_, calls)| {
                    calls
                        .iter()
                        .enumerate()
                        .map(|(index, call)| record(call, if index == 0 { first } else { change }))
                })
                .collect(),
        )
    } else if clean > 0 {
        (
            Verdict::Clean,
            format!("{clean} of {tried} testable calls refused the changed input"),
            None,
            samples
                .iter()
                .map(|call| record(call, "tested call"))
                .collect(),
        )
    } else if tried == 0 {
        (
            Verdict::NotApplicable,
            "no function has an input this probe can change".to_string(),
            None,
            Vec::new(),
        )
    } else {
        (
            Verdict::Inconclusive,
            format!("{tried} testable calls failed for a reason other than the changed input"),
            None,
            samples
                .iter()
                .map(|call| record(call, "tested call"))
                .collect(),
        )
    };
    ProbeResult {
        probe,
        outcome,
        reason,
        function,
        calls,
        citations: citations.to_vec(),
        confidence: None,
    }
}

fn init_twice(entry: &Entry, fixture: &Fixture) -> ProbeResult {
    let mut tally = Tally::new();
    for function in functions(&fixture.entries)
        .into_iter()
        .filter(|function| is_initialiser(&function.name.to_utf8_string_lossy()))
    {
        tally.tried += 1;
        let Some(stranger) = call_as_stranger(fixture, function) else {
            continue;
        };
        tally.sample(&stranger);
        match (&stranger.outcome, stranger.existing_changed) {
            (Outcome::Succeeded, true) => tally
                .flagged
                .push((stranger.function.clone(), vec![stranger])),
            (Outcome::Succeeded, false) => {}
            _ => tally.clean += 1,
        }
    }
    settle(entry, tally)
}

fn wrong_principal(entry: &Entry, working: &[Working], fixture: &Fixture) -> ProbeResult {
    let mut tally = Tally::new();
    for item in working.iter().filter(|item| {
        acts_for_an_address(item.function) && !is_initialiser(&item.baseline.function)
    }) {
        tally.tried += 1;
        let Some(stranger) = call_as_stranger(fixture, item.function) else {
            continue;
        };
        tally.sample(&stranger);
        match (&stranger.outcome, stranger.executable_changed) {
            (Outcome::Succeeded, true) => tally.flagged.push((
                stranger.function.clone(),
                vec![call_copy(&item.baseline), stranger],
            )),
            (Outcome::Succeeded, false) => {}
            _ => tally.clean += 1,
        }
    }
    settle(entry, tally)
}

fn unauthenticated_write(
    entry: &Entry,
    fixture: &Fixture,
    working: &[Working],
    records: &mut [FunctionRecord],
) -> ProbeResult {
    let mut tally = Tally::new();
    for item in working.iter().filter(|item| {
        item.baseline.changed_state
            && acts_for_an_address(item.function)
            && !is_initialiser(&item.baseline.function)
    }) {
        tally.tried += 1;
        let Some(open) = call(fixture, item.function, false, None) else {
            continue;
        };
        tally.sample(&open);
        note(records, &open.function, |record| {
            record.without_authorisation = Some(match (&open.outcome, open.names_the_address) {
                (Outcome::Succeeded, false) if open.changed_state => {
                    "ok, but only state unrelated to its address changed".to_string()
                }
                _ => open.outcome.label(),
            })
        });
        match (&open.outcome, open.changed_state) {
            (Outcome::Succeeded, true) if open.names_the_address => tally
                .flagged
                .push((open.function.clone(), vec![call_copy(&item.baseline), open])),
            (Outcome::Succeeded, _) => {}
            _ => tally.clean += 1,
        }
    }
    settle(entry, tally)
}

fn boundary(
    entry: &Entry,
    fixture: &Fixture,
    records: &mut [FunctionRecord],
    working: &[Working],
    shape: Shape,
    wanted: fn(&ScSpecTypeDef) -> bool,
) -> ProbeResult {
    let mut tally = Tally::new();
    for item in working {
        for index in item
            .function
            .inputs
            .iter()
            .enumerate()
            .filter(|(_, input)| wanted(&input.type_))
            .map(|(index, _)| index)
        {
            tally.tried += 1;
            let Some(changed) = call(fixture, item.function, true, Some((index, shape))) else {
                continue;
            };
            tally.sample(&changed);
            note(records, &changed.function, |record| {
                record.with_minus_one = Some(changed.outcome.label())
            });
            match (&changed.outcome, changed.changed_state) {
                (Outcome::Succeeded, true) if item.baseline.changed_state => tally.flagged.push((
                    changed.function.clone(),
                    vec![call_copy(&item.baseline), changed],
                )),
                (Outcome::Succeeded, _)
                | (Outcome::ContractError(_), _)
                | (Outcome::Trapped, _) => tally.clean += 1,
                _ => {}
            }
        }
    }
    settle(entry, tally)
}

fn note(records: &mut [FunctionRecord], name: &str, change: impl FnOnce(&mut FunctionRecord)) {
    if let Some(record) = records.iter_mut().find(|record| record.name == name) {
        change(record);
    }
}

fn call_copy(call: &Call) -> Call {
    Call {
        function: call.function.clone(),
        arguments: call.arguments.clone(),
        outcome: call.outcome.clone(),
        changed_state: call.changed_state,
        names_the_address: call.names_the_address,
        executable_changed: call.executable_changed,
        existing_changed: call.existing_changed,
    }
}

pub fn run_all(
    fixture: &Fixture,
    calls_auth_function: bool,
) -> (Vec<ProbeResult>, Vec<FunctionRecord>) {
    let mut records = Vec::new();
    let mut working = Vec::new();
    for function in functions(&fixture.entries)
        .into_iter()
        .filter(|function| !function.name.to_utf8_string_lossy().starts_with("__"))
    {
        let mut baseline = call(fixture, function, true, None);
        if baseline
            .as_ref()
            .is_none_or(|call| call.outcome != Outcome::Succeeded)
        {
            let mut distinct = Vec::new();
            for (_, role) in &fixture.roles {
                if !distinct.contains(role) {
                    distinct.push(role.clone());
                }
            }
            for role in &distinct {
                if let Some(retry) = call_as_role(fixture, function, role) {
                    if retry.outcome == Outcome::Succeeded {
                        baseline = Some(retry);
                        break;
                    }
                }
            }
        }
        records.push(FunctionRecord {
            name: function.name.to_utf8_string_lossy(),
            exercised: baseline
                .as_ref()
                .is_some_and(|call| call.outcome == Outcome::Succeeded),
            baseline: baseline
                .as_ref()
                .map_or("arguments the harness cannot build".to_string(), |call| {
                    call.outcome.label()
                }),
            changed_state: baseline.as_ref().is_some_and(|call| call.changed_state),
            acts_for_an_address: acts_for_an_address(function),
            without_authorisation: None,
            with_minus_one: None,
        });
        if let Some(baseline) = baseline.filter(|call| call.outcome == Outcome::Succeeded) {
            working.push(Working { function, baseline });
        }
    }
    let catalog = entries();
    let silent = |entry: &Entry| ProbeResult {
        probe: entry.id(),
        outcome: if working.is_empty() {
            Verdict::Inconclusive
        } else {
            Verdict::NotApplicable
        },
        reason: if working.is_empty() {
            "no function ran with plain valid input and mocked authorisation".into()
        } else {
            "this probe is not enabled yet".into()
        },
        function: None,
        calls: Vec::new(),
        citations: entry.cites.clone(),
        confidence: None,
    };
    if working.is_empty() {
        return (catalog.iter().map(silent).collect(), records);
    }
    let mut probes = Vec::new();
    for entry in &catalog {
        let mut result = match (entry.enabled, entry.oracle.as_str()) {
            (true, "unauthenticated_write") => {
                unauthenticated_write(entry, fixture, &working, &mut records)
            }
            (true, "wrong_principal") => wrong_principal(entry, &working, fixture),
            (true, "init_twice") => init_twice(entry, fixture),
            (true, "boundary_negative") => boundary(
                entry,
                fixture,
                &mut records,
                &working,
                Shape::Negative,
                is_signed,
            ),
            _ => silent(entry),
        };
        if result.outcome == Verdict::Flagged {
            let certain = entry.confidence == "certain"
                || (entry.confidence == "certain_without_auth" && !calls_auth_function);
            result.confidence = Some(if certain { "certain" } else { "candidate" });
        }
        probes.push(result);
    }
    (probes, records)
}
