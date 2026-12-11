// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The notices of pages a connection cannot show (design O4): the Docker pages on a cluster, Pods and Services on a host without
//! Colima, Commands on an SSH host. Owned by job J3; `screens::for_no_target` calls into it.

use crate::screens::Screen;
use desk_state::shell::NoTarget;

/// The notice of a Docker page (Containers, Images, Volumes, Networks, Monitor) when the chosen connection is a cluster ("eks-staging has
/// no Docker"). `page` is the page's id prefix. The stub has none: `None` lets the screen for `why` stand.
pub fn docker_page_on_cluster(_why: &NoTarget, _page: &str) -> Option<Screen> {
    None
}

/// A page's own notice with working buttons, drawn in place of the shell's generic one (`shell::notice_view` calls this first). Owned by
/// job J3. The stub draws none: `None` keeps the generic notice.
pub fn draw_page_notice(
    _n: &desk_state::shell::PageNotice,
    _shell: &crate::shell::Shell,
    _me: &gpui::Entity<crate::shell::Shell>,
    _window: &mut gpui::Window,
    _cx: &mut gpui::Context<crate::shell::Shell>,
) -> Option<gpui::AnyElement> {
    None
}
