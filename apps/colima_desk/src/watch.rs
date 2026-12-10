// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Notices a machine that stopped or a connection that stopped answering, and says so as a desktop notification. Pure: the app feeds it
//! what it reads every few seconds, and sends what comes back.
//!
//! A change the person made in the window is not news, so the app sends these only while no window of its own is active.

use desk_model::{ConnectionStatus, Machine, MachineStatus, Reachability, TargetId, TargetKind};
use desk_platform::host::Alert;
use std::collections::BTreeMap;

/// What one reading saw.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    pub machines: BTreeMap<String, MachineStatus>,
    /// Saved remote connections and clusters: their name and whether they answered. Local engines and machines are not here.
    pub connections: BTreeMap<TargetId, (String, bool, Option<String>)>,
}

impl Reading {
    pub fn of(machines: &[Machine], connections: &[ConnectionStatus]) -> Self {
        Self {
            machines: machines
                .iter()
                .map(|m| (m.name.clone(), m.status))
                .collect(),
            connections: connections
                .iter()
                .filter(|c| is_remote(&c.connection.kind))
                .map(|c| {
                    let (up, why) = match &c.reachability {
                        Reachability::Reachable { .. } => (true, None),
                        Reachability::Unreachable { error, .. } => {
                            (false, Some(error.message.clone()))
                        }
                        Reachability::Connecting => (true, None),
                    };
                    (c.connection.id(), (c.connection.name.clone(), up, why))
                })
                .collect(),
        }
    }
}

fn is_remote(kind: &TargetKind) -> bool {
    use desk_model::DockerEndpoint;
    match kind {
        TargetKind::Docker { endpoint } => !matches!(endpoint, DockerEndpoint::Unix { .. }),
        TargetKind::Kube { .. } => true,
        TargetKind::Colima { .. } => false,
    }
}

#[derive(Default)]
pub struct Watcher {
    last: Option<Reading>,
}

impl Watcher {
    /// What is news since the last reading. The first reading is never news (it is the state the app started in).
    pub fn observe(&mut self, now: Reading) -> Vec<Alert> {
        let Some(before) = self.last.replace(now.clone()) else {
            return vec![];
        };
        let mut alerts = vec![];
        for (name, status) in &now.machines {
            if before.machines.get(name) == Some(&MachineStatus::Running)
                && matches!(status, MachineStatus::Stopped | MachineStatus::Error)
            {
                let body = if *status == MachineStatus::Error {
                    "It stopped with an error. Open Colima Desk to see why."
                } else {
                    "It is no longer running."
                };
                alerts.push(
                    Alert::new(format!("{name} stopped"), body).with_action("machines", "Open"),
                );
            }
        }
        for (id, (name, up, why)) in &now.connections {
            if !up && before.connections.get(id).is_some_and(|b| b.1) {
                let body = why
                    .clone()
                    .unwrap_or_else(|| "It does not answer.".to_string());
                alerts.push(
                    Alert::new(format!("{name} is unreachable"), body)
                        .with_action("connections", "Open"),
                );
            }
        }
        alerts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(machine: MachineStatus, up: bool) -> Reading {
        let mut r = Reading::default();
        r.machines.insert("default".into(), machine);
        r.connections.insert(
            TargetId::new("docker/ssh://prod-1"),
            (
                "prod-1".into(),
                up,
                (!up).then(|| "Connection timed out".to_string()),
            ),
        );
        r
    }

    #[test]
    fn case_wire_50_the_first_reading_is_never_news() {
        let mut w = Watcher::default();
        assert!(w.observe(reading(MachineStatus::Stopped, false)).is_empty());
    }

    #[test]
    fn case_wire_51_a_machine_that_stops_is_news_once() {
        let mut w = Watcher::default();
        w.observe(reading(MachineStatus::Running, true));
        let alerts = w.observe(reading(MachineStatus::Stopped, true));
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].summary, "default stopped");
        assert!(w.observe(reading(MachineStatus::Stopped, true)).is_empty());
    }

    #[test]
    fn case_wire_52_a_connection_that_stops_answering_says_why() {
        let mut w = Watcher::default();
        w.observe(reading(MachineStatus::Running, true));
        let alerts = w.observe(reading(MachineStatus::Running, false));
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].summary, "prod-1 is unreachable");
        assert_eq!(alerts[0].body, "Connection timed out");
    }

    #[test]
    fn case_wire_53_starting_up_and_connecting_are_not_news() {
        let mut w = Watcher::default();
        w.observe(reading(MachineStatus::Stopped, false));
        assert!(w.observe(reading(MachineStatus::Running, true)).is_empty());
    }
}
