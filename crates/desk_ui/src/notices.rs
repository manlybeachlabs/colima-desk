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
