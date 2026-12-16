// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The About view: state and reducer in `desk_state::about`.

use crate::runtime::EffectRunner;
use crate::settings::ui;
use crate::PageEnv;
use castle_kit::{
    forms::FormRow, scroll_area, sheet_host, test_id::TestIdExt as _, text_style, ButtonRole,
    Sheet, SheetButton, SheetRole, SheetWidth, Theme, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_state::about::{
    self, AboutAction as A, AboutState, InstalledTool, Link, Load, ToolName, APP_INDEPENDENT,
    APP_LEAD, APP_NAME, BRAND_HEADING, BRAND_LINE, COLIMA_HEADING, COLIMA_LEAD, COLIMA_POINTS,
    COPY_VERSION_INFO, INSTALLED_HEADING, LICENCES,
};

/// The words of this system: the Mac page says "native Mac app", "your Mac" and has no Linux sentence (the Swift page's own words).
fn app_lead() -> &'static str {
    if on_mac() {
        about::APP_LEAD_MAC
    } else {
        APP_LEAD
    }
}

fn brand_line() -> &'static str {
    if on_mac() {
        about::BRAND_LINE_MAC
    } else {
        BRAND_LINE
    }
}

fn colima_points() -> [&'static str; 3] {
    let mut points = COLIMA_POINTS;
    if on_mac() {
        points[2] = about::COLIMA_ENGINES_MAC;
    }
    points
}

fn on_mac() -> bool {
    castle_kit::key_chord::Platform::current().is_mac()
}
use desk_state::compose::{PresentationAction, Reducer};
use gpui::{
    div, prelude::*, px, AnyElement, App, Context, Entity, IntoElement, Render, ScrollHandle,
    Window,
};

pub const STATES: &[&str] = &[
    "about",
    "about-large",
    "about-loading",
    "about-no-colima",
    "about-copied",
    "licences-sheet",
];

const COLUMN: f32 = 560.0;

pub struct AboutView {
    state: AboutState,
    runner: EffectRunner<A>,
    scroll: ScrollHandle,
}

fn system_line() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

impl AboutView {
    pub fn new(env: &PageEnv, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let version = crate::about::app_version().to_string();
        let mut this = Self {
            state: AboutState::new(version, system_line(), env.target.clone())
                .with_build(crate::about::app_build().map(str::to_string)),
            runner: EffectRunner::new(env.clients.clone()),
            scroll: ScrollHandle::new(),
        };
        let tool = |n, v: Option<&str>| InstalledTool {
            name: n,
            version: v.map(Into::into),
        };
        // A picture's made-up state goes in as an action, like any change (`about::Seed`).
        let fixed = |this: &mut Self,
                     tools: Vec<InstalledTool>,
                     toast: Option<String>,
                     cx: &mut Context<Self>| {
            this.dispatch(
                A::Seed(about::Seed {
                    load: Load::Loaded,
                    tools,
                    toast,
                }),
                cx,
            );
        };
        match env.state.as_deref() {
            Some("about-loading") => this.dispatch(
                A::Seed(about::Seed {
                    load: Load::Loading,
                    tools: vec![],
                    toast: None,
                }),
                cx,
            ),
            Some("about-no-colima") => {
                fixed(&mut this, vec![tool(ToolName::Colima, None)], None, cx)
            }
            Some(s @ ("about" | "about-large" | "about-copied" | "licences-sheet")) => {
                fixed(
                    &mut this,
                    vec![
                        tool(ToolName::Colima, Some("0.10.3")),
                        tool(ToolName::Docker, Some("29.4.1")),
                    ],
                    (s == "about-copied").then(|| about::COPIED.to_string()),
                    cx,
                );
                if s == "licences-sheet" {
                    this.dispatch(A::ShowLicences, cx);
                }
            }
            _ => this.dispatch(A::OnAppear, cx),
        }
        this
    }

    fn dispatch(&mut self, action: A, cx: &mut Context<Self>) {
        let effects = about::about_reducer().reduce(&mut self.state, action);
        self.runner
            .run_effect(effects, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }
}

type Press = Box<dyn Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static>;

fn send(this: &Entity<AboutView>, action: A) -> Press {
    let this = this.clone();
    Box::new(move |_, _, cx| this.update(cx, |s, cx| s.dispatch(action.clone(), cx)))
}

fn text(
    theme: &Theme,
    style: TextStyle,
    ink: &'static castle_tokens::ColorToken,
    t: impl Into<gpui::SharedString>,
) -> gpui::Div {
    text_style(div(), style)
        .text_color(theme.color(ink))
        .child(t.into())
}

impl Render for AboutView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let this = cx.entity();
        let divider = || {
            div()
                .w_full()
                .h(px(1.0))
                .bg(theme.color(&color::SEP))
                .into_any_element()
        };
        let column = div()
            .w_full()
            .max_w(px(COLUMN))
            .flex()
            .flex_col()
            .gap(px(metrics::S24))
            .child(self.header(&this, &theme, window, cx))
            .child(self.app(&this, &theme, window, cx))
            .child(divider())
            .child(self.brand(&this, &theme, window, cx))
            .child(divider())
            .child(self.colima(&this, &theme, window, cx));
        let page_bg = ui::page_bg(&theme);
        let body = div()
            .w_full()
            .flex()
            .justify_center()
            .px(px(metrics::size::PAGE_MARGIN))
            .pb(px(metrics::S24))
            .pt(px(metrics::S16))
            .child(column);
        let mut root = div().relative().size_full().bg(page_bg).child(scroll_area(
            "about.scroll",
            &self.scroll,
            Some(page_bg),
            [body.into_any_element()],
        ));
        if let Some(t) = &self.state.toast {
            root = root.child(ui::toast_overlay(t, &theme));
        }
        let licences = self.state.licences.as_ref().cloned();
        let t2 = this.clone();
        let host = sheet_host(
            "about.licences-host",
            licences,
            &theme,
            window,
            cx,
            move |l, _, _| licences_sheet(l, &t2),
        );
        root.children(host).test_id("page.about").text("About")
    }
}

impl AboutView {
    fn link_button(
        &self,
        this: &Entity<Self>,
        link: Link,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        ui::small_button(
            link.id(),
            link.title(),
            ButtonRole::Secondary,
            window,
            cx,
            send(this, A::LinkTapped(link)),
        )
    }

    fn header(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let whats_new = ui::small_button(
            Link::WhatsNew.id(),
            Link::WhatsNew.title(),
            ButtonRole::Plain,
            window,
            cx,
            send(this, A::LinkTapped(Link::WhatsNew)),
        );
        let copy = ui::small_button(
            "about.copy-version",
            COPY_VERSION_INFO,
            ButtonRole::Secondary,
            window,
            cx,
            send(this, A::CopyVersionInfoTapped),
        );
        let licences = ui::small_button(
            "about.licences",
            LICENCES,
            ButtonRole::Secondary,
            window,
            cx,
            send(this, A::ShowLicences),
        );
        // The Colima Desk icon, from the Swift app's AppIcon (M9).
        let tile = div()
            .size(px(72.0))
            .flex_none()
            .child(ui::app_icon(72.0))
            .test_id("about.app-icon");
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(metrics::S16))
            .child(tile)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(metrics::S4))
                    .child(text(theme, TextStyle::Title, &color::TEXT, APP_NAME))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(metrics::S8))
                            .child(
                                text(
                                    theme,
                                    TextStyle::Body,
                                    &color::TEXT2,
                                    self.state.version_line(),
                                )
                                .test_id("about.version-line")
                                .text(self.state.version_line()),
                            )
                            .child(whats_new),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(metrics::S8))
                            .pt(px(metrics::S4))
                            .child(copy)
                            .child(licences),
                    ),
            )
            .into_any_element()
    }

    fn app(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .child(
                text(theme, TextStyle::Body, &color::TEXT, app_lead())
                    .test_id("about.app-lead")
                    .text(app_lead()),
            )
            .child(
                text(theme, TextStyle::Body, &color::TEXT2, APP_INDEPENDENT)
                    .test_id("about.independent")
                    .text(APP_INDEPENDENT),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(metrics::S8))
                    .pt(px(metrics::S4))
                    .child(self.link_button(this, Link::AppWebsite, window, cx))
                    .child(self.link_button(this, Link::Source, window, cx))
                    .child(self.link_button(this, Link::Licence, window, cx))
                    .child(self.link_button(this, Link::ReportProblem, window, cx)),
            )
            .test_id("about.app")
            .into_any_element()
    }

    fn brand(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::S8))
            .child(
                text(
                    theme,
                    TextStyle::CalloutSemibold,
                    &color::TEXT,
                    BRAND_HEADING,
                )
                .test_id("about.brand-heading")
                .text(BRAND_HEADING),
            )
            .child(text(theme, TextStyle::Body, &color::TEXT2, brand_line()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(metrics::S8))
                    .pt(px(metrics::S4))
                    .child(self.link_button(this, Link::Website, window, cx))
                    .child(self.link_button(this, Link::X, window, cx))
                    .child(self.link_button(this, Link::GitHub, window, cx)),
            )
            .into_any_element()
    }

    fn colima(
        &self,
        this: &Entity<Self>,
        theme: &Theme,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let mut points = div().flex().flex_col().gap(px(metrics::S8));
        for p in colima_points() {
            points = points.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(metrics::S8))
                    .child(text(theme, TextStyle::Body, &color::TEXT2, "•"))
                    .child(div().flex_1().min_w_0().child(text(
                        theme,
                        TextStyle::Body,
                        &color::TEXT,
                        p,
                    ))),
            );
        }
        // What is installed: a name and its version (or "Not installed") per row.
        let tools: Vec<InstalledTool> = if self.state.tools.is_empty() {
            vec![]
        } else {
            self.state.tools.clone()
        };
        let mut rows = vec![];
        if tools.is_empty() {
            rows.push(
                FormRow::new("about.tool-pending", ToolName::Colima.title())
                    .divider(false)
                    .control(text(theme, TextStyle::Body, &color::TEXT2, "…"))
                    .build(cx),
            );
        }
        let n = tools.len();
        for (i, t) in tools.iter().enumerate() {
            let ink = if t.version.is_none() {
                &color::TEXT2
            } else {
                &color::TEXT
            };
            let id = format!("about.tool-{}", t.name.id());
            rows.push(
                FormRow::new(format!("{id}-row"), t.name.title())
                    .divider(i + 1 < n)
                    .control(
                        text(theme, TextStyle::Body, ink, t.version_text())
                            .test_id(id)
                            .text(t.version_text()),
                    )
                    .build(cx),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(metrics::S12))
            .child(
                text(
                    theme,
                    TextStyle::CalloutSemibold,
                    &color::TEXT,
                    COLIMA_HEADING,
                )
                .test_id("about.colima-heading")
                .text(COLIMA_HEADING),
            )
            .child(
                text(theme, TextStyle::Body, &color::TEXT, COLIMA_LEAD)
                    .test_id("about.colima-lead")
                    .text(COLIMA_LEAD),
            )
            .child(points)
            .child(ui::group(INSTALLED_HEADING, theme, rows).test_id("about.installed"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(metrics::S8))
                    .child(self.link_button(this, Link::ColimaGitHub, window, cx))
                    .child(self.link_button(this, Link::ColimaDocs, window, cx))
                    .child(self.link_button(this, Link::Lima, window, cx)),
            )
            .into_any_element()
    }
}

fn licences_sheet(l: &about::LicencesState, this: &Entity<AboutView>) -> AnyElement {
    let t = this.clone();
    let mut list = div().flex().flex_col().w_full();
    for (i, row) in l.rows.iter().enumerate() {
        let open = l.expanded.as_deref() == Some(row.name.as_str());
        let name = row.name.clone();
        let t = this.clone();
        let id = format!("about.licence-{i}");
        list = list.child(
            div()
                .id(id.clone())
                .w_full()
                .py(px(metrics::S8))
                .flex()
                .flex_col()
                .gap(px(metrics::S4))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    let name = name.clone();
                    t.update(cx, |s, cx| {
                        s.dispatch(
                            A::Licences(PresentationAction::Presented(
                                about::LicencesAction::Toggle(name),
                            )),
                            cx,
                        )
                    })
                })
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(div().child(row.name.clone()))
                        .child(div().child(if open {
                            "Hide text".to_string()
                        } else {
                            format!("{} · Show text", row.licence)
                        })),
                )
                .when(open, |d| d.child(div().child(row.text())))
                .test_id(id)
                .text(row.name.clone()),
        );
    }
    let mut sheet = Sheet::new(
        "about.licences-sheet",
        "Third-Party Notices",
        SheetWidth::Read,
    )
    .buttons(vec![SheetButton::new(
        "Done",
        SheetRole::Action,
        move |_, _, cx| {
            t.update(cx, |s, cx| {
                s.dispatch(A::Licences(PresentationAction::Dismiss), cx)
            })
        },
    )
    .default_button(true)
    .answers_escape(true)
    .test_id("about.licences-done")]);
    sheet = sheet.child(list.into_any_element());
    sheet.into_any_element()
}
