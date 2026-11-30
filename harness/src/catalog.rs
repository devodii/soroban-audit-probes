use serde::{Deserialize, Serialize};

const CATALOG: &str = include_str!("../../catalog/probes.yaml");

#[derive(Deserialize, Serialize)]
pub struct Controls {
    pub vulnerable: String,
    pub fixed: String,
}

#[derive(Deserialize, Serialize)]
pub struct Entry {
    pub id: String,
    pub oracle: String,
    pub enabled: bool,
    pub confidence: String,
    pub cites: Vec<u32>,
    #[serde(default)]
    pub first_step: String,
    #[serde(default)]
    pub change: String,
    #[serde(default)]
    pub controls: Option<Controls>,
}

pub fn entries() -> Vec<Entry> {
    serde_yaml::from_str(CATALOG).expect("catalog/probes.yaml is valid")
}

fn leaked(text: &str) -> &'static str {
    // the catalog lives for the whole run, so its text is leaked once on purpose
    Box::leak(text.to_string().into_boxed_str())
}

impl Entry {
    pub fn id(&self) -> &'static str {
        leaked(&self.id)
    }

    pub fn first_step(&self) -> &'static str {
        leaked(&self.first_step)
    }

    pub fn change(&self) -> &'static str {
        leaked(&self.change)
    }
}
