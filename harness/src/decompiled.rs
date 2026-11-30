use crate::report::{DecompiledFunction, ProbeResult, Verdict};

pub fn flagged(wasm: &[u8], probes: &[ProbeResult]) -> Vec<DecompiledFunction> {
    let mut names: Vec<String> = probes
        .iter()
        .filter(|probe| probe.outcome == Verdict::Flagged)
        .filter_map(|probe| probe.function.clone())
        .flat_map(|function| function.split(", ").map(str::to_string).collect::<Vec<_>>())
        .collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        return Vec::new();
    }
    // soroban-ret may panic on unusual contracts, and the probes must still report
    let source = match std::panic::catch_unwind(|| soroban_ret::decompile(wasm)) {
        Ok(Ok(source)) => source,
        _ => return Vec::new(),
    };
    names
        .into_iter()
        .filter_map(|name| {
            extract(&source, &name).map(|source| DecompiledFunction {
                function: name,
                source,
            })
        })
        .collect()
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
