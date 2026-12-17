// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The launcher panel (docs/test-cases-linux-tray.md, `linux-S30`..`S11`).

use castle_kit::{test_id, Theme};
use castle_tokens::Appearance;
use desk_fakes::World;
use desk_model::MachineStatus;
use desk_state::menubar::HostCommand;
use desk_ui::menubar::{
    panel_origin, PanelHost, PanelView, DRIVER_IDS, MAX_HEIGHT, PANEL_MARGIN, PANEL_WIDTH,
};
use gpui::{bounds, point, px, size, Entity, Modifiers, TestAppContext, VisualTestContext};
use std::{cell::RefCell, rc::Rc};

type Commands = Rc<RefCell<Vec<HostCommand>>>;

fn open<'a>(
    cx: &'a mut TestAppContext,
    world: &str,
) -> (Entity<PanelView>, &'a mut VisualTestContext, Commands) {
    test_id::enable();
    cx.update(|cx| cx.set_global(Theme::new(Appearance::Light)));
    let clients = World::load(world).unwrap().clients();
    let log: Commands = Rc::default();
    let sink = log.clone();
    let host = Rc::new(PanelHost::new(move |c, _| sink.borrow_mut().push(c)));
    let (view, vcx) =
        cx.add_window_view(move |window, cx| PanelView::new(clients, None, Some(host), window, cx));
    vcx.simulate_resize(size(px(PANEL_WIDTH), px(MAX_HEIGHT)));
    for _ in 0..4 {
        vcx.run_until_parked();
    }
    (view, vcx, log)
}

fn table(cx: &mut VisualTestContext) -> Vec<test_id::Entry> {
    cx.simulate_resize(size(px(PANEL_WIDTH), px(MAX_HEIGHT)));
    cx.run_until_parked();
    test_id::snapshot()
}

fn press(cx: &mut VisualTestContext, id: &str) {
    let t = table(cx);
    let e = t
        .iter()
        .find(|e| e.id == id)
        .unwrap_or_else(|| panic!("{id} is not drawn"));
    cx.simulate_click(
        point(px(e.x + e.w / 2.0), px(e.y + e.h / 2.0)),
        Modifiers::default(),
    );
    for _ in 0..4 {
        cx.run_until_parked();
    }
}

fn text_of(cx: &mut VisualTestContext, id: &str) -> Option<String> {
    table(cx).into_iter().find(|e| e.id == id).map(|e| e.text)
}

#[gpui::test]
fn linux_s30_the_panel_draws_its_rows(cx: &mut TestAppContext) {
    let (_v, vcx, _) = open(cx, "busy-20");
    let t = table(vcx);
    for id in DRIVER_IDS {
        assert!(t.iter().any(|e| e.id == *id), "{id} is not drawn");
    }
    let header = text_of(vcx, "menubar.header").unwrap();
    assert!(header.starts_with("default running · "), "{header}");
    assert_eq!(text_of(vcx, "menubar.open").unwrap(), "Open Colima Desk");
    assert_eq!(text_of(vcx, "menubar.settings").unwrap(), "Settings…");
    assert_eq!(text_of(vcx, "menubar.quit").unwrap(), "Quit Colima Desk");
    // order top to bottom: header, Open, machines, Settings, Quit
    let y = |id: &str| t.iter().find(|e| e.id == id).unwrap().y;
    assert!(y("menubar.header") < y("menubar.open"));
    assert!(y("menubar.open") < y("menubar.machines"));
    assert!(y("menubar.machines") < y("menubar.settings"));
    assert!(y("menubar.settings") < y("menubar.quit"));
    // Stop on the running machine, Start on the stopped one
    assert!(t.iter().any(|e| e.id == "menubar.machine.default.stop"));
    assert!(t.iter().any(|e| e.id == "menubar.machine.work.start"));
    assert!(!t.iter().any(|e| e.id == "menubar.machine.work.stop"));
}

#[gpui::test]
fn linux_s30_the_panel_draws_the_containers_section_and_check_for_updates(cx: &mut TestAppContext) {
    // review N14: Containers after the machines, Check for Updates… before Settings….
    let (_v, vcx, _) = open(cx, "busy-20");
    let t = table(vcx);
    let y = |id: &str| {
        t.iter()
            .find(|e| e.id == id)
            .unwrap_or_else(|| panic!("{id} is not drawn"))
            .y
    };
    assert!(t.iter().any(|e| e.id == "menubar.container.default.shop"));
    assert!(y("menubar.machines") < y("menubar.container.default.shop"));
    assert!(y("menubar.container.default.shop") < y("menubar.updates"));
    assert!(y("menubar.updates") < y("menubar.settings"));
    assert_eq!(
        text_of(vcx, "menubar.updates").unwrap(),
        "Check for Updates…"
    );
}

#[gpui::test]
fn linux_s30_no_colima_and_errors_say_so(cx: &mut TestAppContext) {
    let (_v, vcx, _) = open(cx, "no-colima");
    assert_eq!(
        text_of(vcx, "menubar.header").unwrap(),
        "Colima not installed"
    );
    assert!(text_of(vcx, "menubar.error")
        .unwrap()
        .contains(desk_model::install_colima_words()));
    assert_eq!(text_of(vcx, "menubar.retry").unwrap(), "Check Again");
}

#[gpui::test]
fn linux_s33_start_in_the_panel_starts_the_machine(cx: &mut TestAppContext) {
    let (view, vcx, _) = open(cx, "busy-20");
    press(vcx, "menubar.machine.work.start");
    let status = view.read_with(vcx, |v, _| {
        v.state()
            .machines
            .iter()
            .find(|m| m.name == "work")
            .unwrap()
            .status
    });
    assert_eq!(status, MachineStatus::Running);
    assert!(table(vcx)
        .iter()
        .any(|e| e.id == "menubar.machine.work.stop"));
}

#[gpui::test]
fn linux_s34_stop_with_containers_asks_the_app(cx: &mut TestAppContext) {
    let (_v, vcx, log) = open(cx, "busy-20");
    press(vcx, "menubar.machine.default.stop");
    let log = log.borrow();
    assert!(
        matches!(log.first(), Some(HostCommand::AskStop { machine, running }) if machine == "default" && *running > 0),
        "{log:?}"
    );
}

#[gpui::test]
fn linux_s35_open_settings_and_quit_reach_the_app(cx: &mut TestAppContext) {
    let (_v, vcx, log) = open(cx, "busy-20");
    press(vcx, "menubar.settings");
    assert_eq!(log.borrow().first(), Some(&HostCommand::OpenSettings));
    let (_v, vcx, log) = open(cx, "busy-20");
    press(vcx, "menubar.quit");
    assert_eq!(log.borrow().first(), Some(&HostCommand::Quit));
}

#[gpui::test]
fn linux_s32_the_panel_closes_on_escape(cx: &mut TestAppContext) {
    let (view, vcx, _) = open(cx, "busy-20");
    vcx.simulate_keystrokes("escape");
    vcx.run_until_parked();
    assert!(!view.read_with(vcx, |v, _| v.state().panel_open));
}

#[test]
fn linux_s31_the_panel_opens_near_the_pointer_and_stays_on_screen() {
    let screen = bounds(point(px(0.0), px(0.0)), size(px(1920.0), px(1080.0)));
    let panel = size(px(PANEL_WIDTH), px(300.0));
    // a top bar: below the pointer, centred on it
    let o = panel_origin(Some((1000.0, 12.0)), screen, panel);
    assert_eq!(f32::from(o.y), 12.0 + PANEL_MARGIN);
    assert_eq!(f32::from(o.x), 1000.0 - PANEL_WIDTH / 2.0);
    // a bottom panel: above the pointer
    let o = panel_origin(Some((1000.0, 1070.0)), screen, panel);
    assert_eq!(f32::from(o.y), 1070.0 - 300.0 - PANEL_MARGIN);
    // the right edge: kept inside
    let o = panel_origin(Some((1915.0, 10.0)), screen, panel);
    assert_eq!(f32::from(o.x), 1920.0 - PANEL_WIDTH - PANEL_MARGIN);
    // no pointer, or 0,0: top right
    for p in [None, Some((0.0, 0.0))] {
        let o = panel_origin(p, screen, panel);
        assert_eq!(f32::from(o.x), 1920.0 - PANEL_WIDTH - PANEL_MARGIN);
        assert_eq!(f32::from(o.y), PANEL_MARGIN);
    }
}

/// A port that says one status and does nothing else.
struct Still(desk_ui::updates::Snapshot);

#[async_trait::async_trait]
impl desk_ui::updates::UpdatesPort for Still {
    async fn status(&self) -> desk_ui::updates::Snapshot {
        self.0.clone()
    }
    async fn check(&self) -> Result<desk_ui::updates::Snapshot, desk_ui::updates::Problem> {
        Ok(self.0.clone())
    }
    async fn download(&self) -> Result<desk_ui::updates::Snapshot, desk_ui::updates::Problem> {
        Ok(self.0.clone())
    }
    async fn install_and_restart(&self) -> Result<(), desk_ui::updates::Problem> {
        Ok(())
    }
    async fn cancel_download(
        &self,
    ) -> Result<desk_ui::updates::Snapshot, desk_ui::updates::Problem> {
        Ok(self.0.clone())
    }
    async fn skip_version(
        &self,
        _: &str,
    ) -> Result<desk_ui::updates::Snapshot, desk_ui::updates::Problem> {
        Ok(self.0.clone())
    }
    async fn remind_later(&self) -> Result<desk_ui::updates::Snapshot, desk_ui::updates::Problem> {
        Ok(self.0.clone())
    }
    async fn set_automatic_downloads(
        &self,
        _: bool,
    ) -> Result<desk_ui::updates::Snapshot, desk_ui::updates::Problem> {
        Ok(self.0.clone())
    }
    fn changes(&self) -> async_channel::Receiver<desk_ui::updates::Snapshot> {
        async_channel::unbounded().1
    }
}

fn install_updater(cx: &mut TestAppContext, state: &str) {
    let snap = desk_ui::updates::sample_snapshot(state).unwrap();
    cx.update(|cx| {
        desk_ui::updates::install(
            std::sync::Arc::new(Still(snap)),
            Rc::new(|_| {}),
            Rc::new(|_, _, _| {}),
            cx,
        )
    });
}

#[gpui::test]
fn case_updr_31_check_for_updates_in_the_panel_asks_the_app_to_open_the_window(
    cx: &mut TestAppContext,
) {
    let (_v, vcx, log) = open(cx, "busy-20");
    press(vcx, "menubar.updates");
    let commands = log.borrow().clone();
    assert!(
        commands.contains(&HostCommand::CheckForUpdates),
        "{commands:?}"
    );
}

#[gpui::test]
fn case_updr_31_no_row_while_the_update_is_only_found(cx: &mut TestAppContext) {
    install_updater(cx, "found");
    let (_v, vcx, _) = open(cx, "busy-20");
    assert!(text_of(vcx, "menubar.update-ready").is_none());
}

#[gpui::test]
fn case_updr_31_an_update_that_is_ready_is_the_first_row_of_the_panel(cx: &mut TestAppContext) {
    install_updater(cx, "ready");
    let (_v, vcx, log) = open(cx, "busy-20");
    let t = table(vcx);
    let y = |id: &str| t.iter().find(|e| e.id == id).unwrap().y;
    assert!(y("menubar.update-ready") < y("menubar.header"));
    assert_eq!(
        text_of(vcx, "menubar.update-ready").unwrap(),
        "Update Ready: Install and Relaunch…"
    );
    press(vcx, "menubar.update-ready");
    assert!(
        log.borrow().contains(&HostCommand::OpenUpdate),
        "{:?}",
        log.borrow()
    );
}
