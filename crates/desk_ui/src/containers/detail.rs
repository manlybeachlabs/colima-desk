// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The detail pane: what is selected, the tab bar, and the Info tab.

use super::list::ROW_HEIGHT;
use super::page::ContainersView;
use super::tile::{container_tile, project_stack, tone_of};
use castle_kit::{
    pill,
    scroll_area::{page_fill, scroll_area},
    test_id::TestIdExt as _,
    text_segmented, text_style, Button, ButtonRole, ButtonSize, TextSegment, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{Container, ContainerDetails, ContainerState, COMPOSE_WORKING_DIR_LABEL};
use desk_state::containers::*;
use gpui::{
    div, prelude::*, px, AnyElement, ClickEvent, Context, FontWeight, SharedString, Window,
};
use std::rc::Rc;

fn centred(text: &str, id: &'static str, cx: &mut Context<ContainersView>) -> AnyElement {
    let theme = cx.theme();
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(metrics::S24))
        .child(
            text_style(div(), TextStyle::Body)
                .text_color(theme.color(&color::TEXT2))
                .child(text.to_string()),
        )
        .test_id(id)
        .text(text.to_string())
        .into_any_element()
}

impl ContainersView {
    pub(super) fn detail_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.state.selection.len() > 1 {
            let words = self.state.selection_words();
            return centred(&words, "containers.detail.multi", cx);
        }
        match self.state.selection.single().cloned() {
            None => match &self.state.detail {
                Detail::Removed(name) => centred(
                    &format!("{name} was removed."),
                    "containers.detail.removed",
                    cx,
                ),
                _ => centred(
                    "Select a container or a project to see its details.",
                    "containers.detail.none",
                    cx,
                ),
            },
            Some(RowKey::Project(p)) => self.project_detail(&p, cx),
            Some(RowKey::Container(id)) => {
                let Some(c) = self.state.container(&id).cloned() else {
                    return centred("This container is gone.", "containers.detail.removed", cx);
                };
                self.container_detail(c, window, cx)
            }
        }
    }

    fn head_line(
        &self,
        tile: AnyElement,
        title: String,
        sub: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        div()
            .flex_none()
            .px(px(metrics::size::PAGE_MARGIN))
            .pt(px(metrics::S16))
            .pb(px(metrics::S12))
            .flex()
            .items_center()
            .gap(px(metrics::S12))
            .child(tile)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        text_style(div(), TextStyle::CalloutSemibold)
                            .truncate()
                            .text_color(theme.color(&color::TEXT))
                            .child(title.clone())
                            .test_id("containers.detail.title")
                            .text(title),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .truncate()
                            .text_color(theme.color(&color::TEXT2))
                            .child(sub),
                    ),
            )
            .into_any_element()
    }

    fn container_detail(
        &mut self,
        c: Container,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let me = cx.entity();
        let tab = self.state.tab;
        let items: Vec<TextSegment> = Tab::ALL
            .iter()
            .map(|t| TextSegment {
                title: t.title().to_string(),
                icon: None,
                disabled: false,
                test_id: Some(SharedString::from(format!("containers.tab.{}", t.id()))),
            })
            .collect();
        let chosen = Tab::ALL.iter().position(|t| *t == tab).unwrap_or(0);
        let tabs = text_segmented(
            "containers.tabs",
            &items,
            chosen,
            false,
            &theme,
            window,
            cx,
            Rc::new(move |i, _, cx| {
                me.update(cx, |this, cx| {
                    this.dispatch(ContainersAction::SelectTab(Tab::ALL[i]), cx)
                });
            }),
        )
        .test_id("containers.tabs");
        let tone = tone_of(&c);
        let state_word = match (c.state, c.health) {
            (_, desk_model::ContainerHealth::Unhealthy) => "Unhealthy".to_string(),
            (s, _) => format!("{s:?}"),
        };
        let head = self.head_line(
            container_tile(&c, &theme).into_any_element(),
            c.name.clone(),
            format!("{} · {}", c.image, c.status),
            cx,
        );
        let _ = (tone, state_word);
        let body: AnyElement = if tab == Tab::Info {
            self.info_tab(&c, window, cx)
        } else {
            match self.tab_body(&c, tab, window, cx) {
                Some(v) => div().size_full().child(v).into_any_element(),
                None => div().into_any_element(),
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .flex_none()
                    .px(px(metrics::size::PAGE_MARGIN))
                    .pb(px(metrics::S12))
                    .child(tabs),
            )
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    fn project_detail(&mut self, project: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let members: Vec<Container> = self
            .state
            .members_of(project)
            .into_iter()
            .cloned()
            .collect();
        let running = members.iter().filter(|c| c.state.is_running()).count();
        let dir = members
            .first()
            .and_then(|m| m.labels.get(COMPOSE_WORKING_DIR_LABEL).cloned());
        let head = self.head_line(
            project_stack(project).into_any_element(),
            project.to_string(),
            format!("{running} of {} running", members.len()),
            cx,
        );
        let mut rows: Vec<AnyElement> = vec![];
        rows.push(self.section("Containers", &theme));
        for m in &members {
            let key = RowKey::Container(m.id.clone());
            let name = m.name.clone();
            rows.push(
                div()
                    .id(SharedString::from(format!("containers.info.member.{name}")))
                    .h(px(ROW_HEIGHT - 8.0))
                    .px(px(metrics::size::PAGE_MARGIN))
                    .flex()
                    .items_center()
                    .gap(px(metrics::S12))
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                    .child(castle_kit::status_dot(tone_of(m), 8.0, &theme))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .flex_1()
                            .truncate()
                            .text_color(theme.color(&color::TEXT))
                            .child(m.name.clone()),
                    )
                    .child(
                        text_style(div(), TextStyle::Caption)
                            .text_color(theme.color(&color::TEXT3))
                            .child(m.image.clone()),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.dispatch(
                            ContainersAction::Click {
                                key: key.clone(),
                                mods: Mods::default(),
                            },
                            cx,
                        )
                    }))
                    .test_id(format!("containers.info.member.{name}"))
                    .text(m.name.clone())
                    .into_any_element(),
            );
        }
        if let Some(dir) = dir {
            rows.push(self.section("Compose folder", &theme));
            rows.push(self.value_row("working-dir", "Folder", &dir, true, cx));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(div().flex_1().min_h_0().child(scroll_area(
                "containers.info.scroll",
                &self.info_scroll,
                Some(page_fill(&theme)),
                rows,
            )))
            .into_any_element()
    }

    fn section(&self, title: &str, theme: &castle_kit::Theme) -> AnyElement {
        div()
            .px(px(metrics::size::PAGE_MARGIN))
            .pt(px(metrics::S16))
            .pb(px(metrics::S4))
            .child(
                text_style(div(), TextStyle::CaptionSemibold)
                    .text_color(theme.color(&color::TEXT3))
                    .child(title.to_uppercase()),
            )
            .into_any_element()
    }

    /// One label and value; a copy button when the value can be copied.
    fn value_row(
        &self,
        field: &str,
        label: &str,
        value: &str,
        copy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let text = value.to_string();
        let label_text = label.to_string();
        let copy_btn = copy.then(|| {
            let (t, l) = (text.clone(), label_text.clone());
            let id = format!("containers.info.{field}-copy");
            div()
                .id(SharedString::from(id.clone()))
                .size(px(24.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(metrics::RADIUS_CONTROL))
                .cursor_pointer()
                .hover(|d| d.bg(theme.color(&color::HOVER)))
                .child(castle_kit::icon("copy", 13.0, theme.color(&color::TEXT3)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.dispatch(
                        ContainersAction::Copy {
                            label: l.clone(),
                            text: t.clone(),
                        },
                        cx,
                    )
                }))
                .test_id(id)
                .text(format!("Copy {label_text}"))
        });
        div()
            .min_h(px(28.0))
            .px(px(metrics::size::PAGE_MARGIN))
            .py(px(metrics::S4))
            .flex()
            .items_start()
            .gap(px(metrics::S12))
            .child(
                text_style(div(), TextStyle::Body)
                    .w(px(150.0))
                    .flex_none()
                    .truncate()
                    .text_color(theme.color(&color::TEXT3))
                    .child(label.to_string()),
            )
            .child(
                text_style(div(), TextStyle::Body)
                    .flex_1()
                    .min_w_0()
                    .text_color(theme.color(&color::TEXT))
                    .child(value.to_string())
                    .test_id(format!("containers.info.{field}"))
                    .text(value.to_string()),
            )
            .children(copy_btn)
            .into_any_element()
    }

    fn info_tab(
        &mut self,
        c: &Container,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let details: Option<ContainerDetails> = match &self.state.detail {
            Detail::Ready(d) if d.container.id == c.id => Some((**d).clone()),
            _ => None,
        };
        let mut rows: Vec<AnyElement> = vec![];
        rows.push(self.value_row("image", "Image", &c.image, true, cx));
        rows.push(self.value_row("status", "Status", &c.status, false, cx));
        rows.push(self.value_row("health", "Health", c.health.as_str(), false, cx));
        rows.push(self.value_row("restarts", "Restarts", &c.restarts.to_string(), false, cx));
        rows.push(self.value_row(
            "created",
            "Created",
            &c.created.format("%Y-%m-%d %H:%M").to_string(),
            false,
            cx,
        ));
        rows.push(self.value_row("id", "ID", c.short_id(), true, cx));
        if let Some(d) = &details {
            if let Some(ip) = &d.ip_address {
                rows.push(self.value_row("ip", "IP address", ip, true, cx));
            }
            let cmd = d.command.join(" ");
            if !cmd.is_empty() {
                rows.push(self.value_row("command", "Command", &cmd, true, cx));
            }
            if !d.working_dir.is_empty() {
                rows.push(self.value_row("working-dir", "Working dir", &d.working_dir, false, cx));
            }
            rows.push(self.value_row(
                "restart-policy",
                "Restart policy",
                &d.restart_policy,
                false,
                cx,
            ));
        } else if matches!(self.state.detail, Detail::Loading(_)) {
            rows.push(self.value_row("loading", "Details", "Loading…", false, cx));
        }
        // Ports, with Open in browser on the target's host.
        let ports = self.state.port_urls(c);
        rows.push(self.section("Ports", &theme));
        if c.ports.is_empty() {
            rows.push(self.value_row("ports", "Published", "None", false, cx));
        }
        for (n, p) in c.ports.iter().enumerate() {
            let words = match p.host_port {
                Some(h) => format!("{h} → {}/{}", p.container_port, p.proto),
                None => format!("{}/{}", p.container_port, p.proto),
            };
            let url = p.host_port.and_then(|h| {
                ports
                    .iter()
                    .find(|(hp, _, _)| *hp == h)
                    .map(|x| (h, x.2.clone()))
            });
            let open = url.map(|(h, url)| {
                let id = c.id.clone();
                Button::new(
                    SharedString::from(format!("containers.info.port.{n}.open")),
                    ButtonRole::Secondary,
                )
                .size(ButtonSize::Small)
                .glyph("globe")
                .label(format!("Open {url}"))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.dispatch(
                        ContainersAction::OpenPort {
                            id: id.clone(),
                            host_port: h,
                        },
                        cx,
                    )
                }))
            });
            let mut row = div()
                .min_h(px(28.0))
                .px(px(metrics::size::PAGE_MARGIN))
                .py(px(metrics::S4))
                .flex()
                .items_center()
                .gap(px(metrics::S12))
                .child(
                    text_style(div(), TextStyle::Body)
                        .flex_1()
                        .text_color(theme.color(&color::TEXT))
                        .child(words.clone())
                        .test_id(format!("containers.info.port.{n}"))
                        .text(words),
                );
            if let Some(b) = open {
                row = row.child(
                    b.build(window, cx)
                        .test_id(format!("containers.info.port.{n}.open")),
                );
            }
            rows.push(row.into_any_element());
        }
        rows.push(self.section("Mounts", &theme));
        if c.mounts.is_empty() {
            rows.push(self.value_row("mounts", "Mounts", "None", false, cx));
        }
        for (n, m) in c.mounts.iter().enumerate() {
            let value = format!(
                "{} → {}{}",
                m.source,
                m.destination,
                if m.read_only { " (read only)" } else { "" }
            );
            rows.push(self.value_row(&format!("mount.{n}"), &m.kind, &value, true, cx));
        }
        rows.push(self.section("Networks", &theme));
        rows.push(self.value_row(
            "networks",
            "Networks",
            &if c.networks.is_empty() {
                "None".to_string()
            } else {
                c.networks.join(", ")
            },
            false,
            cx,
        ));
        if let Some(d) = &details {
            rows.push(self.section("Environment", &theme));
            for (n, e) in d.env.iter().enumerate() {
                let (k, v) = e.split_once('=').unwrap_or((e.as_str(), ""));
                rows.push(self.value_row(&format!("env.{n}"), k, v, true, cx));
            }
        }
        rows.push(self.section("Labels", &theme));
        if c.labels.is_empty() {
            rows.push(self.value_row("labels", "Labels", "None", false, cx));
        }
        for (n, (k, v)) in c.labels.iter().enumerate() {
            rows.push(self.value_row(&format!("label.{n}"), k, v, true, cx));
        }
        rows.push(div().h(px(metrics::S24)).into_any_element());
        let _ = (
            FontWeight::NORMAL,
            ContainerState::Running,
            pill as fn(_, _, _, _) -> _,
        );
        scroll_area(
            "containers.info.scroll",
            &self.info_scroll,
            Some(page_fill(&theme)),
            rows,
        )
        .test_id("containers.info")
        .into_any_element()
    }
}
