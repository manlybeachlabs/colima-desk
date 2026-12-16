// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The pages of the other kinds of a cluster (R07, `docs/spec-kube-remote.md`): Workloads, Ingresses, ConfigMaps, Secrets, Nodes and
//! Events. Each is the Kubernetes page view (`crate::pods::page`) on its own section; their lists and details are `crate::pods::kinds`.

macro_rules! kube_page {
    ($m:ident, $section:ident, $id:literal) => {
        pub mod $m {
            use crate::PageEnv;
            use desk_state::kube::Section;
            use gpui::{AnyView, App, Window};

            /// The page's view.
            pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView {
                crate::pods::page::view(Section::$section, env, window, cx)
            }

            /// The test ids the page draws as the registry test opens it.
            pub const DRIVER_IDS: &[&str] = &[concat!("page.", $id)];

            /// The names `castle_render --state <name>` accepts for this page.
            pub const STATES: &[&str] = &[
                "selected",
                "secret-revealed",
                "scale-sheet",
                "loading",
                "error",
                "expired-token",
                "unreachable",
                "no-cluster",
            ];
        }
    };
}

kube_page!(workloads, Workloads, "workloads");
kube_page!(ingresses, Ingresses, "ingresses");
kube_page!(configmaps, ConfigMaps, "configmaps");
kube_page!(secrets, Secrets, "secrets");
kube_page!(nodes, Nodes, "nodes");
kube_page!(events, Events, "events");
