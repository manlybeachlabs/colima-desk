// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! E5 of the explore test of beta.3: the head at the sidebar top (the switcher button before docs/spec-connections-ia.md, ia-S09) shows
//! "Colima on this computer" and its second line whole at the default window size, on the layout where the round toggle sits beside it
//! (Linux). The button's two lines are as wide as the glyphs of the longest
//! words the second line takes ("Docker 29.1 · no Colima", 23 characters at 11 pt, about 130 pt in Inter) need.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, TestAppContext};

/// Inter at 13 pt semibold: "Colima on this computer" is about 160 pt; at 11 pt: "Docker 29.1 · no Colima" is about 130 pt.
const LONGEST_LINE: f32 = 132.0;
const NAME: f32 = 160.0;

#[gpui::test]
fn case_shell_118_the_switcher_button_shows_this_computer_and_its_line_whole(
    cx: &mut TestAppContext,
) {
    // The Linux layout (the toggle beside the button) on whatever machine runs the test.
    std::env::set_var("CASTLE_PLATFORM", "linux");
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let world = World::load("busy-20").unwrap();
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: None,
        state: None,
    };
    let (_shell, cx) =
        cx.add_window_view(move |window, cx| Shell::new(env, PageId::Containers, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    let table = test_id::snapshot_window(window_id);
    let find = |id: &str| {
        table
            .iter()
            .rev()
            .find(|e| e.id == id)
            .unwrap_or_else(|| panic!("no {id}"))
    };
    let (name, line) = (find("shell.connection-name"), find("shell.connection-line"));
    assert_eq!(name.text, "Colima on this computer");
    assert!(
        name.w >= NAME && line.w >= LONGEST_LINE,
        "the head's lines are {} and {} wide; the words need {NAME} and {LONGEST_LINE}",
        name.w,
        line.w
    );
    // The head and the round toggle both stand inside the sidebar.
    let (button, toggle) = (find("shell.connection"), find("shell.toggle"));
    assert!(toggle.x + toggle.w <= 268.0 && button.x + button.w <= toggle.x);
}

/// The world's connections, with machine default's Docker refusing (its socket is there): "Docker not answering".
struct NotAnswering(std::sync::Arc<dyn desk_model::Connections>);

#[async_trait::async_trait]
impl desk_model::Connections for NotAnswering {
    async fn list(&self) -> desk_model::DeskResult<Vec<desk_model::ConnectionStatus>> {
        let mut list = self.0.list().await?;
        for t in &mut list {
            if t.connection.id().as_str() == "colima/default" {
                t.reachability = desk_model::Reachability::Unreachable {
                    error: desk_model::DeskError::new(
                        desk_model::ErrorCode::DockerUnreachable,
                        "Cannot reach Docker at /tmp/dk-x/colima/default/docker.sock: connection refused",
                    ),
                    since: desk_model::Timestamp::from(std::time::SystemTime::UNIX_EPOCH),
                };
            }
        }
        Ok(list)
    }
    async fn add(&self, c: desk_model::Connection) -> desk_model::DeskResult<desk_model::TargetId> {
        self.0.add(c).await
    }
    async fn update(&self, c: desk_model::Connection) -> desk_model::DeskResult<()> {
        self.0.update(c).await
    }
    async fn test(
        &self,
        c: &desk_model::Connection,
    ) -> desk_model::DeskResult<desk_model::TestReport> {
        self.0.test(c).await
    }
    async fn remove(&self, t: &desk_model::TargetId) -> desk_model::DeskResult<()> {
        self.0.remove(t).await
    }
    async fn ssh_hosts(&self) -> desk_model::DeskResult<Vec<desk_model::SshHostEntry>> {
        self.0.ssh_hosts().await
    }
    async fn kubeconfig(&self, p: Option<&str>) -> desk_model::DeskResult<desk_model::Kubeconfig> {
        self.0.kubeconfig(p).await
    }
    async fn importable_docker_contexts(
        &self,
    ) -> desk_model::DeskResult<Vec<desk_model::DeskContext>> {
        self.0.importable_docker_contexts().await
    }
    async fn activity(
        &self,
        limit: usize,
    ) -> desk_model::DeskResult<Vec<desk_model::ActivityEntry>> {
        self.0.activity(limit).await
    }
}

/// CASE-SHELL-120 (shell-S85, rc1 self-test F): a machine whose Docker does not answer: the open head shows "› default" and the
/// state "Docker not answering" on its own line, both whole, at the default window size and at the minimum one.
#[gpui::test]
fn case_shell_120_the_head_never_cuts_the_machine_state(cx: &mut TestAppContext) {
    std::env::set_var("CASTLE_PLATFORM", "linux");
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let world = World::load("busy-20").unwrap();
    let mut clients = world.clients();
    clients.connections = std::sync::Arc::new(NotAnswering(clients.connections.clone()));
    let env = ShellEnv {
        clients,
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: None,
        state: None,
    };
    let (_shell, cx) =
        cx.add_window_view(move |window, cx| Shell::new(env, PageId::Containers, window, cx));
    for (w, h) in [(1280.0, 800.0), (900.0, 600.0)] {
        cx.simulate_resize(size(px(w), px(h)));
        for _ in 0..10 {
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
        let table = test_id::snapshot_window(window_id);
        let find = |id: &str| {
            table
                .iter()
                .rev()
                .find(|e| e.id == id)
                .unwrap_or_else(|| panic!("no {id} at {w} x {h}"))
        };
        let (picker, state) = (find("toolbar.engine"), find("shell.connection-state"));
        assert_eq!(picker.text, "default · Docker not answering");
        assert_eq!(state.text, "Docker not answering");
        // "Docker not answering" at 11 pt is about 115 pt wide in Inter: the line has its room, inside the sidebar.
        assert!(
            state.w >= 110.0 && state.x + state.w <= 268.0,
            "the state line is {} wide at {} ({w} x {h})",
            state.w,
            state.x
        );
        let button = find("shell.connection");
        assert!(
            state.y >= picker.y + picker.h - 1.0 && state.y + state.h <= button.y + button.h + 1.0
        );
    }
}
