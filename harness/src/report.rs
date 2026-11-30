use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct Report {
    pub contract: ContractInfo,
    pub functions: Vec<FunctionRecord>,
    pub probes: Vec<ProbeResult>,
    pub decompiled: Vec<DecompiledFunction>,
}

#[derive(Serialize)]
pub struct DecompiledFunction {
    pub function: String,
    pub source: String,
}

#[derive(Serialize)]
pub struct FunctionRecord {
    pub name: String,
    pub exercised: bool,
    pub baseline: String,
    pub changed_state: bool,
    pub acts_for_an_address: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_authorisation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with_minus_one: Option<String>,
}

#[derive(Serialize)]
pub struct ContractInfo {
    pub wasm_sha256: String,
    pub origin: Origin,
    pub wasm_bytes: usize,
    pub exported_functions: usize,
    pub calls_auth_function: bool,
    pub setup: Vec<SetupRecord>,
    pub loaded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_error: Option<String>,
}

#[derive(Serialize)]
pub struct SetupRecord {
    pub function: String,
    pub result: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Origin {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ledger: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit_finding_id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    Flagged,
    Clean,
    Inconclusive,
    NotApplicable,
}

#[derive(Serialize)]
pub struct ProbeResult {
    pub probe: &'static str,
    pub outcome: Verdict,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    pub calls: Vec<CallRecord>,
    pub citations: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confidence: Option<&'static str>,
}

#[derive(Serialize)]
pub struct CallRecord {
    pub step: &'static str,
    pub function: String,
    pub args: serde_json::Map<String, serde_json::Value>,
    pub result: String,
    pub changed_state: bool,
}
