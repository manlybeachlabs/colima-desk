// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Desktop notifications of the app: what is read every few seconds, what is news (`watch`), and sending it. Sending waits for a click on
//! the button, so it runs on its own thread; a click comes back as the page to open.

use crate::watch::{Reading, Watcher};
use desk_model::DeskClients;
use desk_platform::host::{Alert, Desktop, Sent};
use desk_ui::PageId;
use std::sync::Arc;
use std::time::Duration;

/// How often the app reads the machines and connections for news.
pub const EVERY: Duration = Duration::from_secs(10);
/// How long a notification waits for a click on its button.
const WAIT_FOR_CLICK: Duration = Duration::from_secs(120);

/// One reading of the clients and what is news since the last one.
pub async fn tick(clients: &DeskClients, watcher: &mut Watcher) -> Vec<Alert> {
    let machines = clients.machines.list().await.unwrap_or_default();
    let connections = clients.connections.list().await.unwrap_or_default();
    watcher.observe(Reading::of(&machines, &connections))
}

/// The page a button of an alert opens.
pub fn page_of(key: &str) -> Option<PageId> {
    match key {
        "machines" => Some(PageId::Machines),
        "connections" => Some(PageId::Connections),
        "settings" => Some(PageId::Settings),
        _ => None,
    }
}

/// Sends each alert on its own thread; `on_click` hears the key of a pressed button (called on that thread).
pub fn deliver(
    desktop: &Desktop,
    alerts: Vec<Alert>,
    on_click: Arc<dyn Fn(String) + Send + Sync>,
) -> Vec<std::thread::JoinHandle<Sent>> {
    deliver_logged(desktop, alerts, on_click, None)
}

/// [`deliver`], and a notification the desktop did not show leaves a line in the app's log with the system's reason (settings-S73: a
/// refused permission or a missing service is otherwise silent).
pub fn deliver_logged(
    desktop: &Desktop,
    alerts: Vec<Alert>,
    on_click: Arc<dyn Fn(String) + Send + Sync>,
    log: Option<desk_ui::applog::AppLog>,
) -> Vec<std::thread::JoinHandle<Sent>> {
    alerts
        .into_iter()
        .filter_map(|alert| {
            let notify = desktop.notify.clone();
            let on_click = on_click.clone();
            let log = log.clone();
            std::thread::Builder::new()
                .name("notify".into())
                .spawn(move || {
                    let (sent, clicked) = notify.send_and_wait(&alert, WAIT_FOR_CLICK);
                    if let (Sent::Unavailable(why), Some(log)) = (&sent, &log) {
                        log.append(&format!(
                            "Notification \"{}\" not shown: {why}",
                            alert.summary
                        ));
                    }
                    if let Some(key) = clicked {
                        on_click(key);
                    }
                    sent
                })
                .ok()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use desk_fakes::World;
    use desk_platform::host::{Notify, OpenExternal, StartAtLogin};
    use desk_platform::secrets::MemorySecrets;
    use std::sync::Mutex;

    /// A desktop that records what it is asked to send and answers a click on the first alert.
    #[derive(Default)]
    struct Recorder {
        sent: Mutex<Vec<Alert>>,
    }

    impl Notify for Recorder {
        fn send(&self, alert: &Alert) -> Sent {
            self.sent.lock().unwrap().push(alert.clone());
            Sent::Shown
        }
        fn send_and_wait(&self, alert: &Alert, _wait: Duration) -> (Sent, Option<String>) {
            self.sent.lock().unwrap().push(alert.clone());
            (Sent::Shown, alert.action.as_ref().map(|a| a.0.clone()))
        }
        fn set_do_not_disturb(&self, _on: bool) {}
    }

    struct Nothing;
    impl StartAtLogin for Nothing {
        fn is_enabled(&self) -> Option<bool> {
            None
        }
        fn set_enabled(&self, _: bool) -> Result<(), String> {
            Ok(())
        }
    }
    impl OpenExternal for Nothing {
        fn open_url(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn open_path(&self, _: &std::path::Path) -> Result<(), String> {
            Ok(())
        }
    }

    fn desktop(recorder: Arc<Recorder>) -> Desktop {
        Desktop {
            autostart: Arc::new(Nothing),
            notify: recorder,
            open: Arc::new(Nothing),
            secrets: Arc::new(MemorySecrets::new()),
            has_tray_service: false,
        }
    }

    #[test]
    fn case_wire_55_a_machine_stopped_by_the_world_is_sent_as_a_notification_and_its_button_opens_machines(
    ) {
        let world = World::load("busy-20").unwrap();
        let clients = world.clients();
        let mut watcher = Watcher::default();
        futures_lite::future::block_on(async {
            assert!(tick(&clients, &mut watcher).await.is_empty());
            clients
                .machines
                .stop(&desk_model::TargetId::colima("default"))
                .await
                .unwrap();
            let alerts = tick(&clients, &mut watcher).await;
            assert_eq!(alerts.len(), 1, "{alerts:?}");
            let recorder = Arc::new(Recorder::default());
            let clicked = Arc::new(Mutex::new(vec![]));
            let c = clicked.clone();
            for handle in deliver(
                &desktop(recorder.clone()),
                alerts,
                Arc::new(move |key| c.lock().unwrap().push(key)),
            ) {
                assert_eq!(handle.join().unwrap(), Sent::Shown);
            }
            assert_eq!(recorder.sent.lock().unwrap()[0].summary, "default stopped");
            assert_eq!(clicked.lock().unwrap().as_slice(), ["machines"]);
        });
        assert_eq!(page_of("machines"), Some(PageId::Machines));
        assert_eq!(page_of("nope"), None);
    }
}
