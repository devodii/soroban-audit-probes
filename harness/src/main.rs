mod catalog;
mod decompiled;
mod probes;
mod report;
mod run;
mod stub;
mod values;

use std::{env, fs, process::ExitCode};

use sha2::{Digest, Sha256};
use soroban_spec::read::from_wasm;
use wasmparser::{Parser, Payload};

use report::{ContractInfo, Origin, Report, SetupRecord};

fn option(name: &str) -> Option<String> {
    let arguments: Vec<String> = env::args().collect();
    arguments
        .iter()
        .position(|argument| argument == name)
        .and_then(|at| arguments.get(at + 1).cloned())
}

fn calls_auth_function(wasm: &[u8]) -> bool {
    Parser::new(0)
        .parse_all(wasm)
        .filter_map(Result::ok)
        .any(|payload| match payload {
            Payload::ImportSection(imports) => imports
                .into_iter()
                .filter_map(Result::ok)
                .any(|import| import.module == "a" && matches!(import.name, "0" | "_")),
            _ => false,
        })
}

fn main() -> ExitCode {
    if env::args().nth(1).as_deref() == Some("--catalog") {
        println!(
            "{}",
            serde_json::to_string(&catalog::entries()).expect("the catalog serialises")
        );
        return ExitCode::SUCCESS;
    }
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: probe-runner <contract.wasm> [--origin <json>] [--out <file>]");
        return ExitCode::from(2);
    };
    let wasm = fs::read(&path).expect("the wasm file can be read");
    let origin: Origin = option("--origin")
        .map(|text| serde_json::from_str(&text).expect("--origin is valid json"))
        .unwrap_or(Origin {
            kind: "repo-build".into(),
            ..Origin::default()
        });
    let mut info = ContractInfo {
        wasm_sha256: hex::encode(Sha256::digest(&wasm)),
        origin,
        wasm_bytes: wasm.len(),
        exported_functions: 0,
        calls_auth_function: calls_auth_function(&wasm),
        setup: Vec::new(),
        loaded: false,
        load_error: None,
    };

    let (probes, functions) = match from_wasm(&wasm) {
        Err(error) => {
            info.load_error = Some(format!("no readable contract spec: {error}"));
            (Vec::new(), Vec::new())
        }
        Ok(entries) => {
            info.exported_functions = run::functions(&entries).len();
            match run::prepare(&wasm, entries) {
                Err(error) => {
                    info.load_error = Some(error);
                    (Vec::new(), Vec::new())
                }
                Ok(fixture) => {
                    info.loaded = true;
                    info.setup = fixture
                        .setup
                        .iter()
                        .map(|(function, outcome)| SetupRecord {
                            function: function.clone(),
                            result: outcome.label(),
                        })
                        .collect();
                    probes::run_all(&fixture, info.calls_auth_function)
                }
            }
        }
    };
    let mut probes = probes;
    let decompiled = decompiled::cross_check(&wasm, &mut probes);
    let text = serde_json::to_string_pretty(&Report {
        contract: info,
        functions,
        probes,
        decompiled,
    })
    .expect("the report serialises");
    match option("--out") {
        Some(out) => fs::write(out, text).expect("the report can be written"),
        None => println!("{text}"),
    }
    ExitCode::SUCCESS
}
