// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The detail pane: what is selected, the tab bar, and the Info tab.

use super::page::ContainersView;
use super::tile::{container_tile, project_stack, tone_of};
use castle_kit::TipExt as _;
use castle_kit::{
    pill,
    scroll_area::{page_fill, scroll_area},
    test_id::TestIdExt as _,
    text_style, Button, ButtonRole, ButtonSize, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{Container, ContainerDetails, ContainerState, COMPOSE_WORKING_DIR_LABEL};
use desk_state::containers::*;
use gpui::{
    div, prelude::*, px, AnyElement, ClickEvent, Context, FontWeight, SharedString, Window,
};

fn centred(text: &str, id: &'static str, cx: &mut Context<ContainersView>) -> AnyElement {
    let theme = cx.theme();
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(metrics::S24))
        .child(
            // Wraps in a narrow pane, never cut (r07 M1).
            text_style(div(), TextStyle::Body)
                .w_full()
                .min_w_0()
                .text_center()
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
            Some(RowKey::Project(p)) => self.project_detail(&p, window, cx),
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
        let tab = self.state.tab;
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
            // The tab left behind goes: back on it later, the view is built again and starts its stream (a kept one would stay
            // "waiting for the first reading" for good).
            self.tab_view = None;
            self.info_tab(&c, window, cx)
        } else {
            match self.tab_body(&c, window, cx) {
                Some(v) => div().size_full().child(v).into_any_element(),
                None => div().into_any_element(),
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }

    fn project_detail(
        &mut self,
        project: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let members: Vec<Container> = self
            .state
            .members_of(project)
            .into_iter()
            .cloned()
            .collect();
        let running = members.iter().filter(|c| c.state.is_running()).count();
        // The running ones first, as the Swift app lists them.
        let mut members = members;
        members.sort_by_key(|m| !m.state.is_running());
        let dir = members
            .first()
            .and_then(|m| m.labels.get(COMPOSE_WORKING_DIR_LABEL).cloned());
        let head = self.head_line(
            project_stack(project).into_any_element(),
            project.to_string(),
            format!("{running} of {} running", members.len()),
            cx,
        );
        let mut member_rows: Vec<AnyElement> = vec![];
        for (i, m) in members.iter().enumerate() {
            let key = RowKey::Container(m.id.clone());
            let name = m.name.clone();
            let row = div()
                .id(SharedString::from(format!("containers.info.member.{name}")))
                .relative()
                .flex()
                .flex_col()
                .w_full()
                .cursor_pointer()
                .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
                .when(i > 0, |d| {
                    d.child(
                        div()
                            .h(px(0.5))
                            .ml(px(metrics::size::GROUP_PADDING))
                            .bg(theme.color(&color::SEP)),
                    )
                })
                .child(
                    div()
                        .min_h(px(40.0))
                        .px(px(metrics::size::GROUP_PADDING))
                        .py(px(metrics::S4))
                        .flex()
                        .items_center()
                        .gap(px(metrics::S12))
                        .child(
                            text_style(div(), TextStyle::Body)
                                .w(px(160.0))
                                .flex_none()
                                .truncate()
                                .text_color(theme.color(&color::TEXT))
                                .child(m.compose_service.clone().unwrap_or_else(|| m.name.clone())),
                        )
                        .child(div().flex_1())
                        .child(
                            text_style(div(), TextStyle::Caption)
                                .truncate()
                                .text_color(theme.color(&color::TEXT2))
                                .child(m.image.clone()),
                        )
                        .child(castle_kit::status_dot(tone_of(m), 8.0, &theme)),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.dispatch(
                        ContainersAction::Click {
                            key: key.clone(),
                            mods: Mods::default(),
                        },
                        cx,
                    )
                }));
            member_rows.push(
                castle_kit::with_focus_ring(
                    row,
                    SharedString::from(format!("containers.info.member.{name}")),
                    metrics::RADIUS_CONTROL,
                    false,
                    false,
                    &theme,
                    window,
                    cx,
                )
                .test_id(format!("containers.info.member.{name}"))
                .text(m.name.clone())
                .into_any_element(),
            );
        }
        // Project: name, how many run, and the Compose folder with a button that shows it in the file manager.
        let mut project_rows = vec![
            self.value_row(window, ("name", "Name", project), true, false, None, cx),
            self.value_row(
                window,
                (
                    "running",
                    "Running",
                    &format!("{running} of {} running", members.len()),
                ),
                false,
                true,
                None,
                cx,
            ),
        ];
        if let Some(dir) = dir {
            let target = dir.clone();
            let show = Button::new("containers.info.show-folder", ButtonRole::Secondary)
                .size(ButtonSize::Small)
                .label(if std::env::consts::OS == "macos" {
                    "Show in Finder"
                } else {
                    "Show in Files"
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.dispatch(ContainersAction::OpenFolder(target.clone()), cx)
                }))
                .build(window, cx)
                .test_id("containers.info.show-folder")
                .into_any_element();
            project_rows.push(self.value_row(
                window,
                ("working-dir", "Folder", &dir),
                false,
                true,
                Some(show),
                cx,
            ));
        }
        let groups = vec![
            self.group("Project", project_rows, &theme),
            self.group("Containers", member_rows, &theme),
        ];
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.info_page(groups, &theme)),
            )
            .into_any_element()
    }

    /// A group of the Info tab: a small title over a card (the Swift `FormGroup`); the rows draw their own dividers.
    fn group(&self, title: &str, rows: Vec<AnyElement>, theme: &castle_kit::Theme) -> AnyElement {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(metrics::S4))
            .w_full()
            .child(
                div().pl(px(metrics::S4)).child(
                    text_style(div(), TextStyle::CaptionSemibold)
                        .text_color(theme.color(&color::TEXT2))
                        .child(title.to_string()),
                ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(metrics::RADIUS_CARD))
                    .bg(theme.color(&color::CARD))
                    .border(px(0.5))
                    .border_color(theme.color(&color::SEP))
                    .children(rows),
            )
            .into_any_element()
    }

    /// The page of the Info tab: groups one under another, scrolling, with the page's margin around them.
    fn info_page(&self, groups: Vec<AnyElement>, theme: &castle_kit::Theme) -> gpui::Div {
        scroll_area(
            "containers.info.scroll",
            &self.info_scroll,
            Some(page_fill(theme)),
            [div()
                .flex()
                .flex_col()
                .gap(px(metrics::S16))
                .p(px(metrics::size::PAGE_MARGIN))
                .children(groups)
                .into_any_element()],
        )
    }

    /// One row of a group: the label at the left (110 pt wide), the value at the right with a copy button when it can be copied, a
    /// hairline above it unless it is the first row (the Swift `FormRow` and `InfoRow`).
    fn value_row(
        &self,
        window: &mut Window,
        (field, label, value): (&str, &str, &str),
        copy: bool,
        divider: bool,
        extra: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let text = value.to_string();
        let label_text = label.to_string();
        let copy_btn = copy.then(|| {
            let (t, l) = (text.clone(), label_text.clone());
            let id = format!("containers.info.{field}-copy");
            let button = div()
                .id(SharedString::from(id.clone()))
                .relative()
                .size(px(32.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(metrics::RADIUS_CONTROL))
                .cursor_pointer()
                .hover(|d| d.bg(theme.color(&color::HOVER)))
                // CopyButton, icon only: `doc.on.doc` at the body size, medium.
                .child(
                    castle_kit::icon("copy", 14.0, theme.color(&color::ACCENT))
                        .point(13.0)
                        .weight(castle_kit::symbols::Weight::Medium),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.dispatch(
                        ContainersAction::Copy {
                            label: l.clone(),
                            text: t.clone(),
                        },
                        cx,
                    )
                }));
            // A Tab stop with the ring; Enter and Space press it.
            castle_kit::with_focus_ring(
                button,
                SharedString::from(id.clone()),
                metrics::RADIUS_CONTROL,
                false,
                false,
                &theme,
                window,
                cx,
            )
            .tip(format!("Copy {label_text}"))
            .test_id(id)
            .text(format!("Copy {label_text}"))
        });
        div()
            .flex()
            .flex_col()
            .w_full()
            .when(divider, |d| {
                d.child(
                    div()
                        .h(px(0.5))
                        .ml(px(metrics::size::GROUP_PADDING))
                        .bg(theme.color(&color::SEP)),
                )
            })
            .child(
                div()
                    .min_h(px(40.0))
                    .px(px(metrics::size::GROUP_PADDING))
                    .py(px(metrics::S4))
                    .flex()
                    .items_center()
                    .gap(px(metrics::S12))
                    .child(
                        text_style(div(), TextStyle::Body)
                            .w(px(110.0))
                            .flex_none()
                            .text_color(theme.color(&color::TEXT))
                            .child(label.to_string()),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .justify_end()
                            .text_right()
                            .text_color(theme.color(&color::TEXT))
                            .child(value.to_string())
                            .test_id(format!("containers.info.{field}"))
                            .text(value.to_string()),
                    )
                    .children(extra)
                    .children(copy_btn),
            )
            .into_any_element()
    }

    /// The rows of a group from (field, label, value, copyable) lines; the first has no hairline above it.
    fn value_rows(
        &self,
        window: &mut Window,
        lines: Vec<(String, String, String, bool)>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        lines
            .into_iter()
            .enumerate()
            .map(|(i, (field, label, value, copy))| {
                self.value_row(window, (&field, &label, &value), copy, i > 0, None, cx)
            })
            .collect()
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
        let line = |field: &str, label: &str, value: String, copy: bool| {
            (field.to_string(), label.to_string(), value, copy)
        };
        let mut groups: Vec<AnyElement> = vec![];

        // Container: the words of the Swift `ContainerInfo`.
        let health = match c.health {
            desk_model::ContainerHealth::None => "No health check".to_string(),
            h => {
                let w = h.as_str();
                let mut cs = w.chars();
                cs.next()
                    .map(|f| f.to_uppercase().collect::<String>() + cs.as_str())
                    .unwrap_or_default()
            }
        };
        let mut lines = vec![
            line("name", "Name", c.name.clone(), true),
            line("id", "ID", c.short_id().to_string(), true),
            line("image", "Image", c.image.clone(), true),
            line("status", "Status", c.status.clone(), false),
            line("health", "Health", health, false),
            line("restarts", "Restarts", c.restarts.to_string(), false),
            line(
                "created",
                "Created",
                c.created.format("%b %-d, %Y at %-I:%M %p").to_string(),
                false,
            ),
        ];
        if let Some(d) = &details {
            let cmd = d
                .entrypoint
                .iter()
                .chain(d.command.iter())
                .cloned()
                .collect::<Vec<_>>()
                .join(" ");
            if !cmd.is_empty() {
                lines.push(line("command", "Command", cmd, true));
            }
            if !d.working_dir.is_empty() {
                lines.push(line(
                    "working-dir",
                    "Working dir",
                    d.working_dir.clone(),
                    false,
                ));
            }
            lines.push(line(
                "restart-policy",
                "Restart policy",
                d.restart_policy.clone(),
                false,
            ));
        } else if matches!(self.state.detail, Detail::Loading(_)) {
            lines.push(line("loading", "Details", "Loading…".into(), false));
        }
        let rows = self.value_rows(window, lines, cx);
        groups.push(self.group("Container", rows, &theme));

        // Ports, with Open in browser on the target's host.
        let urls = self.state.port_urls(c);
        let mut rows: Vec<AnyElement> = vec![];
        if c.ports.is_empty() {
            rows.push(self.value_row(
                window,
                ("ports", "Ports", "None published"),
                false,
                false,
                None,
                cx,
            ));
        }
        for (n, p) in c.ports.iter().enumerate() {
            let words = match p.host_port {
                Some(h) => format!("{h} → {}/{}", p.container_port, p.proto),
                None => format!("{}/{}", p.container_port, p.proto),
            };
            let label = match p.host_ip.as_deref() {
                Some("0.0.0.0") => "All addresses".to_string(),
                Some(ip) => ip.to_string(),
                None => "Port".to_string(),
            };
            let open = p
                .host_port
                .and_then(|h| {
                    urls.iter()
                        .find(|(hp, _, _)| *hp == h)
                        .map(|x| (h, x.2.clone()))
                })
                .map(|(h, url)| {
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
                    .build(window, cx)
                    .test_id(format!("containers.info.port.{n}.open"))
                    .into_any_element()
                });
            rows.push(self.value_row(
                window,
                (&format!("port.{n}"), &label, &words),
                true,
                n > 0,
                open,
                cx,
            ));
        }
        groups.push(self.group("Ports", rows, &theme));

        // Mounts: the source above the destination, each on its own row.
        if !c.mounts.is_empty() {
            let mut lines = vec![];
            for (n, m) in c.mounts.iter().enumerate() {
                lines.push(line(
                    &format!("mount.{n}.source"),
                    "Source",
                    m.source.clone(),
                    true,
                ));
                lines.push(line(
                    &format!("mount.{n}"),
                    "Destination",
                    format!(
                        "{}{}",
                        m.destination,
                        if m.read_only { " (read only)" } else { "" }
                    ),
                    true,
                ));
            }
            let rows = self.value_rows(window, lines, cx);
            groups.push(self.group("Mounts", rows, &theme));
        }

        // Networks: the first row is labelled with the container's address.
        let rows = if c.networks.is_empty() {
            vec![self.value_row(
                window,
                ("networks", "Networks", "None"),
                false,
                false,
                None,
                cx,
            )]
        } else {
            let ip = details.as_ref().and_then(|d| d.ip_address.clone());
            let lines = c
                .networks
                .iter()
                .enumerate()
                .map(|(n, net)| {
                    let label = match (n, &ip) {
                        (0, Some(ip)) => ip.clone(),
                        (0, None) => "Network".to_string(),
                        _ => "Network".to_string(),
                    };
                    line(&format!("network.{n}"), &label, net.clone(), true)
                })
                .collect();
            self.value_rows(window, lines, cx)
        };
        groups.push(self.group("Networks", rows, &theme));

        // Environment (Rust shows it as the spec asks; it comes with the details).
        if let Some(d) = details.as_ref().filter(|d| !d.env.is_empty()) {
            let lines = d
                .env
                .iter()
                .enumerate()
                .map(|(n, e)| {
                    let (k, v) = e.split_once('=').unwrap_or((e.as_str(), ""));
                    line(&format!("env.{n}"), k, v.to_string(), true)
                })
                .collect();
            let rows = self.value_rows(window, lines, cx);
            groups.push(self.group("Environment", rows, &theme));
        }

        if !c.labels.is_empty() {
            let lines = c
                .labels
                .iter()
                .enumerate()
                .map(|(n, (k, v))| line(&format!("label.{n}"), k, v.clone(), true))
                .collect();
            let rows = self.value_rows(window, lines, cx);
            groups.push(self.group("Labels", rows, &theme));
        }
        let _ = (
            FontWeight::NORMAL,
            ContainerState::Running,
            pill as fn(_, _, _, _) -> _,
        );
        self.info_page(groups, &theme)
            .test_id("containers.info")
            .into_any_element()
    }
}
