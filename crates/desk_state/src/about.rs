// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The About page's state. Twin of `Sources/FeatureAbout/AboutFeature.swift` and `AboutWords.swift`.
//!
//! The app, Made by Manly Beach Labs, Colima in plain words, what is installed and the links. Links open in the browser and the copy goes
//! to the clipboard through delegate actions (the view owns the platform); the brand links carry the utm tags of [`brand_url`] and
//! Colima's and Lima's carry none. The app sends nothing by itself.

use crate::compose::{CasePath, PresentationAction, Presents, Reduce, Reducer, ReducerExt};
use crate::Effect;
use desk_model::TargetId;
use std::time::Duration;

pub const APP_NAME: &str = "Colima Desk";
pub const LICENSE: &str = "MIT";
pub const MAKER: &str = "Manly Beach Labs";

pub const WHATS_NEW: &str = "What's new";
pub const COPY_VERSION_INFO: &str = "Copy version info";
pub const COPIED: &str = "Copied version info: versions only, no file paths or names.";
/// The sheet of every package the app is built from, with its licence (THIRD-PARTY-NOTICES.md in the repository).
pub const LICENCES: &str = "Third-Party Notices…";
/// What the app is. Platform note: the Swift page says "A native Mac app"; the Linux page says "desktop app".
pub const APP_LEAD: &str = "A desktop app for Colima: your machines, containers, images and Kubernetes in one window, one click away.";
/// The words on the Mac, the Swift page's own: "A native Mac app", "your Mac", and the one Mac engine sentence (the page picks by system).
pub const APP_LEAD_MAC: &str = "A native Mac app for Colima: your machines, containers, images and Kubernetes in one window, one click away.";
pub const BRAND_LINE_MAC: &str = "More free apps for your Mac.";
pub const COLIMA_ENGINES_MAC: &str =
    "Machines use Apple Virtualization or the lightweight Krunkit engine.";
pub const APP_INDEPENDENT: &str = "Colima Desk is an independent project and is not affiliated with the Colima project, Docker or OrbStack.";
pub const COLIMA_HEADING: &str = "About Colima";
pub const COLIMA_LEAD: &str = "Colima is a free, open-source program that runs Docker inside small Linux machines. Colima Desk is a window on Colima: it runs the colima command for you, so the machines you see here are the same ones colima list shows in Terminal.";
pub const COLIMA_POINTS: [&str; 3] = [
    "Docker Desktop and OrbStack run one engine for everything. With Colima each machine has its own Docker, with its own containers, images and volumes; docker commands go to one machine at a time.",
    "No account, no licence, no subscription.",
    "Machines use Apple Virtualization or the lightweight Krunkit engine on a Mac, and QEMU on Linux.",
];
pub const INSTALLED_HEADING: &str = "Installed";
pub const NOT_INSTALLED: &str = "Not installed";
pub const BRAND_HEADING: &str = "Made by Manly Beach Labs";
pub const BRAND_LINE: &str = "More free apps for your computer.";

/// "Version 0.3.0 (1) · Free and open source (MIT)"; the dots while the version is not read.
pub fn version_line(version: &str) -> String {
    let v = if version.is_empty() { "…" } else { version };
    format!("Version {v} · Free and open source ({LICENSE})")
}

// ---- brand links in one place (Swift `Brand`, `BrandLinks`, `utmURL`) -----------------------------------------------------------------

pub const BRAND_WEBSITE: &str = "https://manlybeachlabs.com";
pub const BRAND_X: &str = "https://x.com/manlybeachlabs";
pub const REPO: &str = "https://github.com/manlybeachlabs/colima-desk";
pub const APP_WEBSITE: &str = "https://colima-desk.github.io/";
pub const BRAND_ORG: &str = "https://github.com/manlybeachlabs";
pub const COLIMA_GITHUB: &str = "https://github.com/abiosoft/colima";
pub const COLIMA_DOCS: &str = "https://colima.run/docs/";
pub const LIMA: &str = "https://lima-vm.io";

/// `base` plus the four utm tags of the convention: source colima-desk, medium app, campaign about, content as given.
pub fn brand_url(base: &str, content: &str) -> String {
    let sep = if base.contains('?') { '&' } else { '?' };
    // A bare host gets the path "/".
    let base = if base.matches('/').count() == 2 && !base.contains('?') {
        format!("{base}/")
    } else {
        base.to_string()
    };
    format!(
        "{base}{sep}utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content={content}"
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Link {
    WhatsNew,
    AppWebsite,
    Source,
    Licence,
    ReportProblem,
    ColimaGitHub,
    ColimaDocs,
    Lima,
    Website,
    X,
    GitHub,
}

impl Link {
    pub const ALL: [Link; 11] = [
        Link::WhatsNew,
        Link::AppWebsite,
        Link::Source,
        Link::Licence,
        Link::ReportProblem,
        Link::ColimaGitHub,
        Link::ColimaDocs,
        Link::Lima,
        Link::Website,
        Link::X,
        Link::GitHub,
    ];
    pub fn url(self) -> String {
        match self {
            Link::WhatsNew => brand_url(&format!("{REPO}/releases"), "whats_new"),
            Link::AppWebsite => brand_url(APP_WEBSITE, "website"),
            Link::Source => brand_url(REPO, "github"),
            Link::Licence => brand_url(&format!("{REPO}/blob/main/LICENSE"), "github"),
            Link::ReportProblem => brand_url(&format!("{REPO}/issues/new?labels=bug"), "github"),
            Link::ColimaGitHub => COLIMA_GITHUB.into(),
            Link::ColimaDocs => COLIMA_DOCS.into(),
            Link::Lima => LIMA.into(),
            Link::Website => brand_url(BRAND_WEBSITE, "website"),
            Link::X => brand_url(BRAND_X, "x"),
            Link::GitHub => brand_url(BRAND_ORG, "github"),
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Link::WhatsNew => WHATS_NEW,
            Link::AppWebsite | Link::Website => "Website",
            Link::Source => "Source on GitHub",
            Link::Licence => "MIT Licence",
            Link::ReportProblem => "Report a Problem…",
            Link::ColimaGitHub => "Colima on GitHub",
            Link::ColimaDocs => "Colima documentation",
            Link::Lima => "Lima",
            Link::X => "Follow on X",
            Link::GitHub => "GitHub",
        }
    }
    /// The test id: `about.whats-new`, `about.colima-github`, `about.brand-website` ...
    pub fn id(self) -> &'static str {
        match self {
            Link::WhatsNew => "about.whats-new",
            Link::AppWebsite => "about.app-website",
            Link::Source => "about.app-source",
            Link::Licence => "about.app-licence",
            Link::ReportProblem => "about.app-report",
            Link::ColimaGitHub => "about.colima-github",
            Link::ColimaDocs => "about.colima-docs",
            Link::Lima => "about.lima",
            Link::Website => "about.brand-website",
            Link::X => "about.brand-x",
            Link::GitHub => "about.brand-github",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolName {
    Colima,
    Docker,
}

impl ToolName {
    pub fn title(self) -> &'static str {
        match self {
            ToolName::Colima => "Colima",
            ToolName::Docker => "Docker command",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            ToolName::Colima => "colima",
            ToolName::Docker => "docker",
        }
    }
}

/// One program the page lists with its version (none: not installed).
#[derive(Clone, Debug, PartialEq)]
pub struct InstalledTool {
    pub name: ToolName,
    pub version: Option<String>,
}

impl InstalledTool {
    pub fn version_text(&self) -> String {
        self.version.clone().unwrap_or_else(|| NOT_INSTALLED.into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    Idle,
    Loading,
    Loaded,
}

/// The Licences sheet (the one About has them): a row opens to its text.
#[derive(Clone, Debug, PartialEq)]
pub struct LicencesState {
    pub rows: Vec<LicenceRow>,
    pub expanded: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LicenceRow {
    pub name: String,
    pub licence: String,
}

impl LicenceRow {
    pub fn text(&self) -> String {
        format!(
            "Licensed under the {} licence. The full text is in the THIRD-PARTY-NOTICES file shipped with the app.",
            self.licence
        )
    }
}

/// The open source parts of the Rust app (THIRD-PARTY-NOTICES lists them with their copyright).
pub fn licence_rows() -> Vec<LicenceRow> {
    [
        ("Colima", "MIT"),
        ("Lima", "Apache-2.0"),
        ("GPUI (Zed)", "Apache-2.0"),
        ("Blitz Code kit", "MIT"),
        ("Lucide icons", "ISC"),
        ("Inter", "OFL-1.1"),
        ("serde", "MIT"),
        ("tokio-free async-channel", "MIT"),
        ("chrono", "MIT"),
        ("colima-desk", "MIT"),
    ]
    .into_iter()
    .map(|(n, l)| LicenceRow {
        name: n.into(),
        licence: l.into(),
    })
    .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct AboutState {
    pub load: Load,
    /// "0.3.0 (1)"; empty until read.
    pub app_version: String,
    /// The computer's system and version, for the copied info ("Linux 6.8").
    pub system_version: String,
    pub colima_version: Option<String>,
    /// The programs the app has read; one it cannot read is left out rather than shown with a made-up value.
    pub tools: Vec<InstalledTool>,
    pub toast: Option<String>,
    pub licences: Presents<LicencesState>,
    /// The target the Docker command row reads (the selected one).
    pub target: Option<TargetId>,
    /// The build the app was made from (the commit's short id), when the packaging said it.
    pub build: Option<String>,
}

impl AboutState {
    pub fn new(
        app_version: impl Into<String>,
        system_version: impl Into<String>,
        target: Option<TargetId>,
    ) -> Self {
        Self {
            load: Load::Idle,
            app_version: app_version.into(),
            system_version: system_version.into(),
            colima_version: None,
            tools: vec![],
            toast: None,
            licences: Presents::none(),
            target,
            build: None,
        }
    }
    pub fn version_line(&self) -> String {
        match &self.build {
            Some(b) => version_line(&format!("{} (build {b})", self.app_version)),
            None => version_line(&self.app_version),
        }
    }
    /// The build the app was made from (the commit's short id), shown after the version (old-3).
    pub fn with_build(mut self, build: Option<String>) -> Self {
        self.build = build;
        self
    }
    /// The three lines "Copy version info" copies: the app, the system and Colima. No path or name.
    pub fn version_info(&self) -> String {
        let colima = self.colima_version.as_deref().unwrap_or(NOT_INSTALLED);
        format!(
            "{APP_NAME} {}\n{}\nColima {colima}\n",
            self.app_version, self.system_version
        )
    }
}

/// What a picture of the page shows (`--state`): made up, nothing is read. It goes in as [`AboutAction::Seed`], so a picture changes
/// the state the way the app does, through the reducer (finding TQ4).
#[derive(Clone, Debug, PartialEq)]
pub struct Seed {
    pub load: Load,
    pub tools: Vec<InstalledTool>,
    pub toast: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LicencesAction {
    Toggle(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum AboutAction {
    OnAppear,
    VersionsLoaded {
        tools: Vec<InstalledTool>,
    },
    LinkTapped(Link),
    CopyVersionInfoTapped,
    ToastCleared,
    ShowLicences,
    Licences(PresentationAction<LicencesAction>),
    /// A picture's made-up state (see [`Seed`]).
    Seed(Seed),
}

const TOAST_FOR: Duration = Duration::from_secs(3);

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Toast,
}

fn logic(state: &mut AboutState, action: AboutAction) -> Effect<AboutAction> {
    use AboutAction as A;
    match action {
        A::OnAppear => {
            if state.load != Load::Idle {
                return Effect::none();
            }
            state.load = Load::Loading;
            let target = state.target.clone();
            Effect::run_with("read versions", move |deps, send| async move {
                let c = &deps.clients;
                let colima = c.machines.version().await.ok().filter(|v| !v.is_empty());
                let mut tools = vec![InstalledTool {
                    name: ToolName::Colima,
                    version: colima,
                }];
                // The docker command is read from the engine of the selected target; without one it is left out.
                if let Some(target) = target {
                    if let Ok(info) = c.system.engine_info(&target).await {
                        tools.push(InstalledTool {
                            name: ToolName::Docker,
                            version: Some(info.version.clone()),
                        });
                    }
                }
                send.send(A::VersionsLoaded { tools });
            })
        }
        A::VersionsLoaded { tools } => {
            state.load = Load::Loaded;
            state.colima_version = tools
                .iter()
                .find(|t| t.name == ToolName::Colima)
                .and_then(|t| t.version.clone());
            state.tools = tools;
            Effect::none()
        }
        // The browser is the host's (`deps.host`), not a delegate the view carries out.
        A::LinkTapped(link) => Effect::open_url(link.url()),
        A::CopyVersionInfoTapped => {
            state.toast = Some(COPIED.into());
            Effect::merge([
                Effect::copy(state.version_info()),
                Effect::run_with("toast", |deps, send| async move {
                    deps.clock.sleep(TOAST_FOR).await;
                    send.send(A::ToastCleared);
                })
                .cancellable(CancelID::Toast, true),
            ])
        }
        A::ToastCleared => {
            state.toast = None;
            Effect::none()
        }
        A::ShowLicences => {
            state.licences = Presents::some(LicencesState {
                rows: licence_rows(),
                expanded: None,
            });
            Effect::none()
        }
        A::Seed(seed) => {
            state.load = seed.load;
            state.colima_version = seed.tools.first().and_then(|t| t.version.clone());
            state.tools = seed.tools;
            state.toast = seed.toast;
            Effect::none()
        }
        A::Licences(_) => Effect::none(),
    }
}

fn licences_logic(state: &mut LicencesState, action: LicencesAction) -> Effect<LicencesAction> {
    match action {
        LicencesAction::Toggle(name) => {
            state.expanded = if state.expanded.as_deref() == Some(name.as_str()) {
                None
            } else {
                Some(name)
            };
            Effect::none()
        }
    }
}

/// The page's reducer: the logic plus the Licences sheet as presented child state.
pub fn about_reducer() -> impl Reducer<State = AboutState, Action = AboutAction> {
    Reduce::new(logic).presents(
        |s: &mut AboutState| &mut s.licences,
        CasePath::new(AboutAction::Licences, |a: &AboutAction| match a {
            AboutAction::Licences(p) => Some(p),
            _ => None,
        }),
        Reduce::new(licences_logic),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deps, TcaStore};
    use desk_model::DeskClients;

    fn clients(world: &str) -> DeskClients {
        let world = desk_fakes::World::load(world).unwrap();
        world.with_delay(Duration::ZERO).clients()
    }

    fn store(world: &str, target: Option<TargetId>) -> TcaStore<AboutState, AboutAction> {
        store_with_host(world, target, crate::RecordingHost::new())
    }

    fn store_with_host(
        world: &str,
        target: Option<TargetId>,
        host: crate::RecordingHost,
    ) -> TcaStore<AboutState, AboutAction> {
        let deps = Deps::test()
            .with_clients(clients(world))
            .with_test_clock()
            .with_host(std::sync::Arc::new(host));
        TcaStore::with_reducer(
            AboutState::new("0.3.0 (1)", "Linux 6.8", target),
            about_reducer(),
            deps,
        )
    }

    #[test]
    fn case_about_02_versions_load_once() {
        let mut store = store("busy-20", Some(TargetId::colima("default")));
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(AboutAction::OnAppear, |s| s.load = Load::Loading);
        store.receive_where(|a| matches!(a, AboutAction::VersionsLoaded { .. }), |_| {});
        assert_eq!(store.state().load, Load::Loaded);
        assert!(store.state().colima_version.is_some());
        assert_eq!(
            store.state().version_line(),
            "Version 0.3.0 (1) · Free and open source (MIT)"
        );
        // Showing the page again reads nothing more.
        store.send(AboutAction::OnAppear, |_| {});
        store.finish();
    }

    /// R07 old-3: a packaged app says its build (the commit) after the version; with none the line is the version alone.
    #[test]
    fn case_about_13_the_build_follows_the_version() {
        let mut state = store("busy-20", None).state().clone();
        state.app_version = "0.3.0".into();
        assert_eq!(
            state.version_line(),
            "Version 0.3.0 · Free and open source (MIT)"
        );
        let state = state.with_build(Some("f3269c9".into()));
        assert_eq!(
            state.version_line(),
            "Version 0.3.0 (build f3269c9) · Free and open source (MIT)"
        );
    }

    #[test]
    fn case_about_03_missing_tool_reads_not_installed() {
        let mut store = store("no-colima", None);
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(AboutAction::OnAppear, |_| {});
        store.receive_where(|a| matches!(a, AboutAction::VersionsLoaded { .. }), |_| {});
        assert_eq!(store.state().colima_version, None);
        assert_eq!(
            store.state().tools.len(),
            1,
            "an unread docker is left out, not made up"
        );
        assert_eq!(store.state().tools[0].version_text(), "Not installed");
    }

    #[test]
    fn case_about_04_copy_version_info_copies_and_toasts() {
        let host = crate::RecordingHost::new();
        let mut store = store_with_host("busy-20", None, host.clone());
        store.exhaustivity(crate::Exhaustivity::Off);
        store.send(
            AboutAction::VersionsLoaded {
                tools: vec![InstalledTool {
                    name: ToolName::Colima,
                    version: Some("0.8.1".into()),
                }],
            },
            |s| {
                s.load = Load::Loaded;
                s.colima_version = Some("0.8.1".into());
                s.tools = vec![InstalledTool {
                    name: ToolName::Colima,
                    version: Some("0.8.1".into()),
                }];
            },
        );
        store.send(AboutAction::CopyVersionInfoTapped, |s| {
            s.toast = Some(COPIED.into())
        });
        let text = "Colima Desk 0.3.0 (1)\nLinux 6.8\nColima 0.8.1\n".to_string();
        store.advance(TOAST_FOR);
        store.receive(AboutAction::ToastCleared, |s| s.toast = None);
        store.finish();
        // The host put the text on the clipboard; the page's state holds no request for the view to carry out.
        assert_eq!(host.copied(), vec![text]);
    }

    #[test]
    fn case_about_05_links_open_their_pages() {
        let host = crate::RecordingHost::new();
        let mut store = store_with_host("busy-20", None, host.clone());
        for link in Link::ALL {
            let url = link.url();
            store.send(AboutAction::LinkTapped(link), |_| {});
            store.finish();
            assert_eq!(host.opened().last(), Some(&url));
            if matches!(link, Link::ColimaGitHub | Link::ColimaDocs | Link::Lima) {
                assert!(!url.contains("utm_"), "{url}: not ours, so not tagged");
            } else {
                assert!(url.contains("utm_source=colima-desk"), "{url}");
            }
        }
        store.finish();
    }

    #[test]
    fn case_about_06_brand_links_golden() {
        assert_eq!(
            brand_url(BRAND_WEBSITE, "website"),
            "https://manlybeachlabs.com/?utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=website"
        );
        assert_eq!(
            brand_url("https://x.com/manlybeachlabs?lang=en", "x"),
            "https://x.com/manlybeachlabs?lang=en&utm_source=colima-desk&utm_medium=app&utm_campaign=about&utm_content=x"
        );
    }

    #[test]
    fn case_about_09_licences_sheet_lists_every_package_and_opens_a_row() {
        let mut store = store("busy-20", None);
        store.send(AboutAction::ShowLicences, |s| {
            s.licences = Presents::some(LicencesState {
                rows: licence_rows(),
                expanded: None,
            })
        });
        assert_eq!(
            store.state().licences.as_ref().unwrap().rows.len(),
            licence_rows().len()
        );
        store.send(
            AboutAction::Licences(PresentationAction::Presented(LicencesAction::Toggle(
                "serde".into(),
            ))),
            |s| s.licences.as_mut().unwrap().expanded = Some("serde".into()),
        );
        store.send(
            AboutAction::Licences(PresentationAction::Presented(LicencesAction::Toggle(
                "serde".into(),
            ))),
            |s| s.licences.as_mut().unwrap().expanded = None,
        );
        store.send(AboutAction::Licences(PresentationAction::Dismiss), |s| {
            s.licences.dismiss()
        });
        store.finish();
    }

    #[test]
    fn case_about_12_linux_words() {
        let all: String = [APP_LEAD, COLIMA_LEAD].join(" ");
        assert!(COLIMA_POINTS[2].contains("QEMU"));
        assert!(!all.contains("Mac"), "{all}");
        assert!(!all.contains("macOS"));
        assert!(licence_rows().iter().any(|r| r.name == "GPUI (Zed)"));
        assert!(!licence_rows().iter().any(|r| r.name.contains("Sparkle")));
    }

    #[test]
    fn case_about_02_a_picture_seeds_the_state_through_the_reducer() {
        let mut store = store("busy-20", None);
        let tools = vec![InstalledTool {
            name: ToolName::Colima,
            version: Some("0.10.3".into()),
        }];
        let seed = Seed {
            load: Load::Loaded,
            tools: tools.clone(),
            toast: Some(COPIED.into()),
        };
        store.send(AboutAction::Seed(seed), |s| {
            s.load = Load::Loaded;
            s.colima_version = Some("0.10.3".into());
            s.tools = tools.clone();
            s.toast = Some(COPIED.into());
        });
        store.finish();
    }
}
