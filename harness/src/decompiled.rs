use std::collections::BTreeMap;

use crate::report::{DecompiledFunction, ProbeResult, Verdict};

const AUTH_PROBE: &str = "unauthenticated-write";

pub fn cross_check(wasm: &[u8], probes: &mut [ProbeResult]) -> Vec<DecompiledFunction> {
    let names = flagged_names(probes);
    if names.is_empty() {
        return Vec::new();
    }
    // soroban-ret may panic on unusual contracts, and the probes must still report
    let source = match std::panic::catch_unwind(|| soroban_ret::decompile(wasm)) {
        Ok(Ok(source)) => source,
        _ => return Vec::new(),
    };
    let bodies: BTreeMap<String, String> = names
        .into_iter()
        .filter_map(|name| extract(&source, &name).map(|body| (name, body)))
        .collect();
    for probe in probes
        .iter_mut()
        .filter(|probe| probe.probe == AUTH_PROBE && probe.outcome == Verdict::Flagged)
    {
        let listed = split(probe);
        let kept: Vec<&String> = listed
            .iter()
            .filter(|name| {
                bodies
                    .get(*name)
                    .is_none_or(|body| !body.contains("require_auth"))
            })
            .collect();
        if kept.is_empty() {
            probe.outcome = Verdict::Inconclusive;
            probe.confidence = None;
            probe.reason = "a write went through without authorisation, but Inferara soroban-ret finds an authorisation call in the function, so it is not reported".to_string();
        } else if kept.len() < listed.len() {
            probe.function = Some(
                kept.iter()
                    .map(|name| name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            );
        }
    }
    flagged_names(probes)
        .into_iter()
        .filter_map(|name| {
            bodies.get(&name).map(|source| DecompiledFunction {
                function: name.clone(),
                source: source.clone(),
            })
        })
        .collect()
}

fn split(probe: &ProbeResult) -> Vec<String> {
    probe
        .function
        .iter()
        .flat_map(|function| function.split(", ").map(str::to_string))
        .collect()
}

fn flagged_names(probes: &[ProbeResult]) -> Vec<String> {
    let mut names: Vec<String> = probes
        .iter()
        .filter(|probe| probe.outcome == Verdict::Flagged)
        .flat_map(split)
        .collect();
    names.sort();
    names.dedup();
    names
}

fn extract(source: &str, name: &str) -> Option<String> {
    let start = source.find(&format!("fn {name}("))?;
    let line_start = source[..start].rfind('\n').map_or(0, |index| index + 1);
    let mut depth = 0usize;
    let mut opened = false;
    for (offset, character) in source[start..].char_indices() {
        match character {
            '{' => {
                depth += 1;
                opened = true;
            }
            '}' => {
                depth -= 1;
                if opened && depth == 0 {
                    return Some(source[line_start..start + offset + 1].to_string());
                }
            }
            _ => {}
        }
    }
    None
}
