// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Docker permission page (cases linux-S20, S22, S23, S24): every id is drawn, Copy puts the command on the clipboard and nothing
//! runs it, Check again reads the facts again.

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_state::permissions::{Connect, Facts};
use desk_ui::permissions::{fixture, PermissionsView, Sources, DRIVER_IDS, STATES};
use gpui::{point, px, size, Entity, Modifiers, TestAppContext, VisualTestContext};
use std::os::unix::net::UnixListener;

fn open(
    cx: &mut TestAppContext,
    view: impl FnOnce(&mut gpui::Context<PermissionsView>) -> PermissionsView + 'static,
) -> (Entity<PermissionsView>, &mut VisualTestContext) {
    test_id::enable();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let (v, vcx) = cx.add_window_view(move |_, cx| view(cx));
    vcx.simulate_resize(size(px(1000.0), px(700.0)));
    vcx.run_until_parked();
    (v, vcx)
}

fn ids(vcx: &mut VisualTestContext) -> Vec<test_id::Entry> {
    // The table keeps what earlier frames drew: forget it so only this frame's ids are in it.
    let window = vcx.update(|window, _| window.window_handle().window_id().as_u64());
    test_id::clear_window(window);
    vcx.simulate_resize(size(px(1000.0), px(700.0)));
    vcx.run_until_parked();
    test_id::snapshot()
}

fn press(vcx: &mut VisualTestContext, id: &str) {
    let table = ids(vcx);
    let e = table
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"));
    vcx.simulate_click(
        point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        Modifiers::default(),
    );
    vcx.run_until_parked();
}

fn text_of(vcx: &mut VisualTestContext, id: &str) -> String {
    ids(vcx)
        .into_iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"))
        .text
}

#[gpui::test]
fn linux_s22_the_page_draws_its_root_in_every_state_and_every_declared_id(cx: &mut TestAppContext) {
    for name in STATES {
        let facts = fixture(name).unwrap();
        let (_v, vcx) = open(cx, move |_| PermissionsView::with_facts(facts));
        let table = ids(vcx);
        let root = table
            .iter()
            .find(|e| e.id == "page.permissions")
            .unwrap_or_else(|| panic!("{name}: no page root"));
        assert_eq!(root.text, "Docker permission");
        assert!(table.iter().any(|e| e.id == "permissions.lead"), "{name}");
        if *name == "docker-group" {
            for id in DRIVER_IDS {
                assert!(
                    table.iter().any(|e| e.id == *id),
                    "the id {id} is declared but not drawn"
                );
            }
        }
    }
}

#[gpui::test]
fn linux_s20_the_page_has_copy_buttons_and_no_run_button(cx: &mut TestAppContext) {
    let facts = fixture("docker-group").unwrap();
    let (_v, vcx) = open(cx, move |_| PermissionsView::with_facts(facts));
    let table = ids(vcx);
    assert!(
        !table
            .iter()
            .any(|e| e.id.contains("run") || e.id.contains("sudo") || e.id.contains("execute")),
        "no id offers to run a command"
    );
    assert_eq!(
        text_of(vcx, "permissions.command.add-user"),
        "sudo usermod -aG docker alex"
    );
    assert_eq!(text_of(vcx, "permissions.copy.add-user"), "Copy");
    press(vcx, "permissions.copy.add-user");
    let clip = vcx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(clip.as_deref(), Some("sudo usermod -aG docker alex"));
    assert_eq!(text_of(vcx, "permissions.copy.add-user"), "Copied");
    // The mark goes after two seconds.
    vcx.executor()
        .advance_clock(std::time::Duration::from_millis(2100));
    vcx.run_until_parked();
    assert_eq!(text_of(vcx, "permissions.copy.add-user"), "Copy");
}

#[gpui::test]
fn linux_s23_check_again_reads_the_facts_again(cx: &mut TestAppContext) {
    let dir = std::env::temp_dir().join(format!("colima-desk-perm-page-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("group"), "docker:x:999:alex\n").unwrap();
    std::fs::write(dir.join("passwd"), "alex:x:1000:1000::/home/alex:/bin/sh\n").unwrap();
    std::fs::write(
        dir.join("status"),
        "Uid:\t1000\t1000\t1000\t1000\nGroups:\t999\n",
    )
    .unwrap();
    let sources = Sources {
        socket: dir.join("docker.sock"),
        etc_group: dir.join("group"),
        etc_passwd: dir.join("passwd"),
        proc_status: dir.join("status"),
        runtime_dir: Some(dir.clone()),
    };
    let s2 = sources.clone();
    let (_v, vcx) = open(cx, move |cx| PermissionsView::with_sources(s2, cx));
    assert_eq!(
        text_of(vcx, "permissions.lead"),
        "Docker isn't running here"
    );
    let _listener = UnixListener::bind(&sources.socket).unwrap();
    press(vcx, "permissions.check-again");
    assert_eq!(text_of(vcx, "permissions.lead"), "Docker is reachable");
    assert!(
        !ids(vcx)
            .iter()
            .any(|e| e.id.starts_with("permissions.command.")),
        "no command when the socket answers"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[gpui::test]
fn linux_s24_a_rootless_socket_is_mentioned(cx: &mut TestAppContext) {
    let facts = Facts {
        rootless_socket: Some("/run/user/1000/docker.sock".into()),
        ..fixture("docker-group").unwrap()
    };
    assert_eq!(facts.connect, Connect::Denied);
    let (_v, vcx) = open(cx, move |_| PermissionsView::with_facts(facts));
    assert_eq!(
        text_of(vcx, "permissions.rootless-found"),
        "/run/user/1000/docker.sock"
    );
}
