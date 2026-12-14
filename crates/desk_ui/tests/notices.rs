// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The notices of pages a connection cannot show (O4, `docs/spec-notices.md`, `docs/test-cases-notices.md`): each test opens the shell in
//! a window of the test platform on the remote fake world, opens a page the chosen connection cannot show and reads the ids table.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_model::TargetId;
use desk_ui::{PageId, Shell, ShellEnv, WorldInfo};
use gpui::{px, size, Entity, TestAppContext, VisualTestContext};

fn open<'a>(
    cx: &'a mut TestAppContext,
    page: PageId,
    world: &str,
    target: &str,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    test_id::enable();
    cx.executor().allow_parking();
    cx.update(|cx| {
        cx.set_global(Theme::new(Appearance::Light));
        desk_ui::init(cx, Appearance::Light).expect("the kit starts");
    });
    let world = World::load(world).unwrap();
    let env = ShellEnv {
        clients: world.clients(),
        world: WorldInfo {
            name: world.name().to_string(),
            summary: world.summary(),
        },
        target: Some(target.to_string()),
        state: None,
    };
    let (shell, cx) = cx.add_window_view(move |window, cx| Shell::new(env, page, window, cx));
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    settle(cx);
    (shell, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..10 {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let window_id = cx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window_id);
    CURRENT.with(|c| c.set(window_id));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

thread_local! {
    static CURRENT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn find(id: &str) -> Option<test_id::Entry> {
    test_id::snapshot_window(CURRENT.with(|c| c.get()))
        .into_iter()
        .rev()
        .find(|e| e.id == id)
}

fn text(id: &str) -> String {
    find(id).unwrap_or_else(|| panic!("the id {id}")).text
}

fn click(cx: &mut VisualTestContext, id: &str) {
    let row = find(id).unwrap_or_else(|| panic!("the control {id}"));
    cx.simulate_click(
        gpui::point(px(row.x + row.w / 2.0), px(row.y + row.h / 2.0)),
        gpui::Modifiers::none(),
    );
    settle(cx);
}

/// Shows a page: its sidebar row when the connection has it, else as a key or a jump would (ia-S18, ia-S25: a page the connection does
/// not have has no row, and still opens with its notice).
fn go(shell: &Entity<Shell>, cx: &mut VisualTestContext, row: &str) {
    let id = format!("sidebar.{row}");
    if find(&id).is_some() {
        click(cx, &id);
    } else {
        let page = PageId::from_id(row).unwrap();
        cx.update(|window, cx| shell.update(cx, |s, cx| s.show(page, window, cx)));
        settle(cx);
    }
}

fn page_of(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> PageId {
    shell.read_with(cx, |s, _| s.page())
}

fn target_of(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<TargetId> {
    shell.read_with(cx, |s, _| s.target())
}

const PROD: &str = "docker/ssh://deploy@prod-1";
const EKS: &str = "kube/eks-staging";

/// notices-S01: a Docker page on a cluster says it has no Docker; Show Pods opens Pods and the cluster stays chosen.
#[gpui::test]
fn notices_s01_a_docker_page_on_a_cluster_says_it_has_no_docker(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Containers, "remote", EKS);
    assert_eq!(
        text("containers.notice.no-docker"),
        "eks-staging has no Docker"
    );
    assert_eq!(text("containers.notice.primary"), "Show Pods");
    assert_eq!(text("containers.notice.secondary"), "Switch Host…");
    // The other Docker pages say the same in their own ids.
    for (row, page, id) in [
        ("images", PageId::Images, "images.notice.no-docker"),
        ("volumes", PageId::Volumes, "volumes.notice.no-docker"),
        ("networks", PageId::Networks, "networks.notice.no-docker"),
    ] {
        go(&shell, cx, row);
        assert_eq!(page_of(&shell, cx), page, "{row} opens");
        assert_eq!(text(id), "eks-staging has no Docker");
    }
    go(&shell, cx, "containers");
    click(cx, "containers.notice.primary");
    assert_eq!(page_of(&shell, cx), PageId::Pods, "Show Pods opens Pods");
    assert_eq!(
        target_of(&shell, cx),
        Some(TargetId::new(EKS)),
        "the cluster stays"
    );
    assert!(find("pods.notice.no-kubernetes").is_none());
}

/// notices-S02: Pods on a host without Colima says it has no Kubernetes, with the three ways on; Install Colima on it opens Machines on
/// that host.
#[gpui::test]
fn notices_s02_pods_on_a_host_without_colima_offers_install_switch_and_add(
    app: &mut TestAppContext,
) {
    let (shell, cx) = open(app, PageId::Pods, "remote", PROD);
    assert_eq!(
        text("pods.notice.no-kubernetes"),
        "prod-1 has no Kubernetes"
    );
    assert_eq!(text("pods.notice.primary"), "Install Colima on prod-1…");
    assert_eq!(text("pods.notice.secondary"), "Switch to a Cluster…");
    assert_eq!(text("pods.notice.tertiary"), "Add a Cluster…");
    assert!(text("pods.notice.foot").starts_with("prod-1 runs Docker without Colima."));
    // Services says the same in its own ids.
    go(&shell, cx, "services");
    assert_eq!(page_of(&shell, cx), PageId::Services);
    assert_eq!(text("services.notice.primary"), "Install Colima on prod-1…");
    click(cx, "services.notice.primary");
    assert_eq!(page_of(&shell, cx), PageId::Machines);
    assert_eq!(
        target_of(&shell, cx),
        Some(TargetId::new(PROD)),
        "Machines of the same host"
    );
}

/// notices-S02: Add a Cluster… opens Connections on its Add connection sheet.
#[gpui::test]
fn notices_s02_add_a_cluster_opens_the_add_connection_sheet(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Pods, "remote", PROD);
    click(cx, "pods.notice.tertiary");
    assert_eq!(page_of(&shell, cx), PageId::Connections);
    assert!(
        find("connections.sheet.tab.ssh").is_some(),
        "the Add connection sheet is open"
    );
}

/// notices-S05: Commands on an SSH host: the two commands, Create the Context adds a context, the link goes to this computer.
#[gpui::test]
fn notices_s05_commands_on_an_ssh_host_shows_the_context_commands(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Commands, "remote", PROD);
    assert_eq!(
        text("commands.notice.ssh-host"),
        "Use prod-1 from your terminal"
    );
    assert_eq!(
        text("commands.notice.command.1"),
        "docker context create prod-1 --docker host=ssh://deploy@prod-1"
    );
    assert_eq!(
        text("commands.notice.command.2"),
        "docker --context prod-1 ps"
    );
    assert_eq!(text("commands.notice.primary"), "Create the Context");
    assert_eq!(text("commands.notice.secondary"), "Copy Commands");
    click(cx, "commands.notice.primary");
    assert_eq!(
        text("commands.notice.context-line"),
        "Created the Docker context prod-1."
    );
    assert_eq!(
        target_of(&shell, cx),
        Some(TargetId::new(PROD)),
        "nothing changes target"
    );
    // The link asks for Colima's window on Commands (ia-S07); this window stays prod-1's.
    click(cx, "commands.notice.link");
    assert_eq!(page_of(&shell, cx), PageId::Commands);
    assert_eq!(target_of(&shell, cx), Some(TargetId::new(PROD)));
}

/// notices-S07: Commands on a cluster gives the kubectl line.
#[gpui::test]
fn notices_s07_commands_on_a_cluster_copies_the_kubectl_line(app: &mut TestAppContext) {
    let (_shell, _cx) = open(app, PageId::Commands, "remote", EKS);
    assert_eq!(text("commands.notice.cluster"), "eks-staging is a cluster");
    assert_eq!(
        text("commands.notice.command.1"),
        "kubectl --context eks-staging get pods"
    );
    assert_eq!(text("commands.notice.primary"), "Copy Command");
    assert_eq!(text("commands.notice.secondary"), "Switch Host…");
}

/// notices-S08: on an SSH host every page opens and none is dimmed; the notices are in place of the bodies, the target stays.
#[gpui::test]
fn notices_s08_every_page_opens_with_a_notice_on_an_ssh_host(app: &mut TestAppContext) {
    let (shell, cx) = open(app, PageId::Containers, "remote", PROD);
    for (row, page) in [
        ("pods", PageId::Pods),
        ("services", PageId::Services),
        ("machines", PageId::Machines),
        ("commands", PageId::Commands),
        ("monitor", PageId::Monitor),
    ] {
        go(&shell, cx, row);
        assert_eq!(page_of(&shell, cx), page, "{row} opens");
        assert_eq!(target_of(&shell, cx), Some(TargetId::new(PROD)));
    }
}
