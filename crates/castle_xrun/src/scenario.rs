// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! A scenario file and its steps.

use serde_json::Value;
use std::collections::BTreeMap;

/// The steps the runner knows.
pub const STEPS: &[&str] = &[
    "launch",
    "waitFor",
    "press",
    "hover",
    "key",
    "type",
    "tabTo",
    "expectFocused",
    "expectNotFocused",
    "expectText",
    "expectAbsent",
    "expectPage",
    "expectCount",
    "expectUniqueIds",
    "pause",
    "note",
    "pictures",
    "screenshot",
    "killDockerd",
    "quit",
];

#[derive(Clone, Debug)]
pub struct Step {
    pub kind: String,
    pub arg: Value,
}

#[derive(Clone, Debug)]
pub struct Scenario {
    pub name: String,
    pub tags: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub steps: Vec<Step>,
}

pub fn parse(text: &str) -> Result<Scenario, String> {
    let v: Value =
        serde_json::from_str(text).map_err(|e| format!("The scenario is not JSON: {e}"))?;
    let o = v.as_object().ok_or("A scenario is a JSON object")?;
    let name = o
        .get("name")
        .and_then(|n| n.as_str())
        .filter(|n| !n.is_empty())
        .ok_or("The scenario has no \"name\"")?
        .to_string();
    let list = o
        .get("steps")
        .and_then(|s| s.as_array())
        .ok_or("The scenario has no \"steps\" list")?;
    let mut steps = Vec::new();
    for (i, s) in list.iter().enumerate() {
        let so = s
            .as_object()
            .ok_or_else(|| format!("Step {} is not an object", i + 1))?;
        if so.len() != 1 {
            return Err(format!(
                "Step {}: exactly one key names the step, found {}",
                i + 1,
                so.len()
            ));
        }
        let (kind, arg) = so.iter().next().unwrap();
        if !STEPS.contains(&kind.as_str()) {
            return Err(format!(
                "Step {}: there is no step \"{kind}\"; the steps are {}",
                i + 1,
                STEPS.join(", ")
            ));
        }
        steps.push(Step {
            kind: kind.clone(),
            arg: arg.clone(),
        });
    }
    let strings = |k: &str| -> BTreeMap<String, String> {
        o.get(k)
            .and_then(|v| v.as_object())
            .map(|m| {
                m.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(Scenario {
        name,
        tags: o
            .get("tags")
            .and_then(|t| t.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        env: strings("env"),
        steps,
    })
}

impl Step {
    /// The id when the argument is a string or `{id}`.
    pub fn id(&self) -> Option<&str> {
        self.arg
            .as_str()
            .or_else(|| self.arg.get("id").and_then(|i| i.as_str()))
    }

    pub fn text_of(&self, key: &str) -> Option<&str> {
        self.arg.get(key).and_then(|v| v.as_str())
    }

    /// `timeout` of an object argument, in seconds.
    pub fn timeout(&self, default: f64) -> f64 {
        self.arg
            .get("timeout")
            .and_then(|t| t.as_f64())
            .unwrap_or(default)
    }

    /// A short line for the report: `press sidebar.images`.
    pub fn describe(&self) -> String {
        match self.arg.as_str() {
            Some(s) => format!("{} {s}", self.kind),
            None => format!("{} {}", self.kind, self.arg),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scenario_parses_its_steps_and_env() {
        let s = parse(
            r#"{"name":"x","env":{"A":"b"},"steps":[{"launch":{}},{"press":"sidebar.images"}]}"#,
        )
        .unwrap();
        assert_eq!(
            (s.steps.len(), s.steps[1].id(), s.env["A"].as_str()),
            (2, Some("sidebar.images"), "b")
        );
    }

    #[test]
    fn a_bad_step_is_named() {
        assert!(parse(r#"{"name":"x","steps":[{"press":"a","key":"b"}]}"#)
            .unwrap_err()
            .contains("exactly one key"));
        assert!(parse(r#"{"name":"x","steps":[{"click":"a"}]}"#)
            .unwrap_err()
            .contains("no step \"click\""));
        assert!(parse(r#"{"steps":[]}"#)
            .unwrap_err()
            .contains("no \"name\""));
    }
}
