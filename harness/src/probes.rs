use soroban_sdk::xdr::{ScSpecFunctionV0, ScSpecTypeDef};

use crate::report::{CallRecord, ProbeResult, Verdict};
use crate::run::{call, functions, Call, Fixture, Outcome};
use crate::values::Shape;

const MAX_SAMPLES: usize = 3;

struct Working<'a> {
    function: &'a ScSpecFunctionV0,
    baseline: Call,
}

fn record(call: &Call) -> CallRecord {
    CallRecord {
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

fn is_signed(ty: &ScSpecTypeDef) -> bool {
    matches!(
        ty,
        ScSpecTypeDef::I32 | ScSpecTypeDef::I64 | ScSpecTypeDef::I128 | ScSpecTypeDef::I256
    )
}

fn is_countable(ty: &ScSpecTypeDef) -> bool {
    matches!(
        ty,
        ScSpecTypeDef::U32
            | ScSpecTypeDef::U64
            | ScSpecTypeDef::U128
            | ScSpecTypeDef::U256
            | ScSpecTypeDef::I32
            | ScSpecTypeDef::I64
            | ScSpecTypeDef::I128
            | ScSpecTypeDef::I256
            | ScSpecTypeDef::Vec(_)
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

fn settle(probe: &'static str, citations: &[u32], tally: Tally) -> ProbeResult {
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
                .flat_map(|(_, calls)| calls.iter().map(record))
                .collect(),
        )
    } else if clean > 0 {
        (
            Verdict::Clean,
            format!("{clean} of {tried} testable calls refused the changed input"),
            None,
            samples.iter().map(record).collect(),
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
            samples.iter().map(record).collect(),
        )
    };
    ProbeResult {
        probe,
        outcome,
        reason,
        function,
        calls,
        citations: citations.to_vec(),
    }
}

fn unauthenticated_write(fixture: &Fixture, working: &[Working]) -> ProbeResult {
    let mut tally = Tally::new();
    for item in working.iter().filter(|item| item.baseline.changed_state) {
        tally.tried += 1;
        let Some(open) = call(fixture, item.function, false, None) else {
            continue;
        };
        tally.sample(&open);
        match (&open.outcome, open.changed_state) {
            (Outcome::Succeeded, true) => tally
                .flagged
                .push((open.function.clone(), vec![call_copy(&item.baseline), open])),
            (Outcome::Succeeded, false) => {}
            _ => tally.clean += 1,
        }
    }
    settle("unauthenticated-write", &[305, 308, 505, 804, 735], tally)
}

fn boundary(
    fixture: &Fixture,
    working: &[Working],
    probe: &'static str,
    citations: &[u32],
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
    settle(probe, citations, tally)
}

fn call_copy(call: &Call) -> Call {
    Call {
        function: call.function.clone(),
        arguments: call.arguments.clone(),
        outcome: call.outcome.clone(),
        changed_state: call.changed_state,
    }
}

pub fn run_all(fixture: &Fixture) -> Vec<ProbeResult> {
    let working: Vec<Working> = functions(&fixture.entries)
        .into_iter()
        .filter(|function| !function.name.to_utf8_string_lossy().starts_with("__"))
        .filter_map(|function| {
            call(fixture, function, true, None).map(|baseline| Working { function, baseline })
        })
        .filter(|item| item.baseline.outcome == Outcome::Succeeded)
        .collect();
    let silent = |probe: &'static str, citations: &[u32]| ProbeResult {
        probe,
        outcome: if working.is_empty() {
            Verdict::Inconclusive
        } else {
            Verdict::NotApplicable
        },
        reason: if working.is_empty() {
            "no function ran with plain valid input and mocked authorisation".into()
        } else {
            "this probe is not built yet".into()
        },
        function: None,
        calls: Vec::new(),
        citations: citations.to_vec(),
    };
    if working.is_empty() {
        return [
            "unauthenticated-write",
            "negative-amount",
            "zero-or-empty-input",
            "ttl-time-warp",
            "self-interaction",
            "budget-and-bloat",
        ]
        .map(|probe| silent(probe, &[]))
        .into();
    }
    vec![
        unauthenticated_write(fixture, &working),
        boundary(
            fixture,
            &working,
            "negative-amount",
            &[159, 634, 749],
            Shape::Negative,
            is_signed,
        ),
        boundary(
            fixture,
            &working,
            "zero-or-empty-input",
            &[207, 511],
            Shape::Zero,
            is_countable,
        ),
        silent("ttl-time-warp", &[1018, 1071, 553, 729]),
        silent("self-interaction", &[620, 1073, 813, 826]),
        silent("budget-and-bloat", &[51, 208, 544, 545]),
    ]
}
