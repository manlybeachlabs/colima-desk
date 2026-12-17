// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The toolbar the page hands to the window, the list pane (grouped rows, the inactive fold), the menus and the empty, loading and error states.

use super::page::{detail_tabs, ContainersView};
use super::tile::{container_tile, project_stack};
use castle_kit::symbols::Weight;
use castle_kit::TipExt as _;
use castle_kit::{
    choice_menu, icon,
    list_detail::{tab_bar, ListDetail},
    section_label::section_label,
    test_id::TestIdExt as _,
    text_field, text_style,
    toolbar::{ToolbarItem, ToolbarSpec},
    EmptyState, MenuEvent, MenuHandler, MenuRow, MenuSpec, MenuView, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::{ContainerAction, ContainerState, DeskError};
use desk_state::containers::*;
use gpui::{
    div, prelude::*, px, AnyElement, ClickEvent, Context, MouseButton, MouseDownEvent,
    SharedString, Window,
};
use std::rc::Rc;

pub const ROW_HEIGHT: f32 = 48.0;

/// What a menu row does.
#[derive(Clone)]
enum Cmd {
    Act(ContainerAction),
    Remove,
    Tab(Tab),
    OpenBrowser(u16),
    Copy(&'static str),
    None,
}

impl ContainersView {
    pub(super) fn head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let screen = self.screen.as_deref();
        let emptyish = matches!(screen, Some("empty" | "empty-migrate" | "empty-not-target"))
            || (screen.is_none()
                && self.state.phase == Phase::Ready
                && self.state.containers.is_empty());
        let sub = match self.state.phase {
            _ if emptyish => "0 running".to_string(),
            _ if screen.is_some() => String::new(),
            Phase::Ready => format!("{} running", self.state.running_count()),
            _ => String::new(),
        };
        let on_screen = screen.is_some() || emptyish;
        let filter_label = format!(
            "Show {}, sort by {}",
            self.state.filter.title().trim_start_matches("Show "),
            self.state.sort.key.title()
        );
        let enabled = self.state.target().is_some();
        let me = cx.entity();
        let (m1, m2, m3) = (me.clone(), me.clone(), me);
        let mut bar = ToolbarSpec::new();
        if !on_screen {
            bar = bar.list_item(
                // Swift's `ToolbarMenuLabel`: the circled filter symbol, filled while a filter is on.
                ToolbarItem::icon(
                    "sort",
                    if self.state.filter == Filter::All {
                        "list-filter-sf:line.3.horizontal.decrease.circle"
                    } else {
                        "list-filter-sf:line.3.horizontal.decrease.circle.fill"
                    },
                    filter_label,
                    move |_, _, cx| {
                        m1.update(cx, |this, cx| {
                            this.filter_menu = !this.filter_menu;
                            cx.notify();
                        })
                    },
                )
                .enabled(enabled),
            );
        }
        bar = bar
            .list_item(
                ToolbarItem::icon("refresh", "refresh-cw", "Refresh", move |_, _, cx| {
                    m2.update(cx, |this, cx| this.dispatch(ContainersAction::Load, cx))
                })
                .enabled(enabled),
            )
            .lead_item(
                ToolbarItem::icon("new", "plus", "New Container", move |_, _, cx| {
                    m3.update(cx, |this, cx| {
                        this.dispatch(ContainersAction::OpenNew(None), cx)
                    })
                })
                .enabled(enabled && (!on_screen || emptyish)),
            );
        // The tabs sit centred over the detail, in the window's toolbar row, while one container is chosen (as in the Swift app).
        if self.state.phase == Phase::Ready && self.chosen_container().is_some() {
            let ld = self.ld.clone();
            bar = bar.tabs(
                "containers-tabs",
                castle_kit::list_detail::tab_bar_width(detail_tabs().len()),
                move |window, cx| tab_bar("containers", &ld, &detail_tabs(), window, cx),
            );
        }
        self.env.toolbar.set_toolbar("containers", bar, cx);
        self.env
            .toolbar
            .set_subtitle((!sub.is_empty()).then_some(sub), cx);
        div()
            .relative()
            .flex_none()
            .when(self.filter_menu, |d| d.child(self.filter_menu_view(cx)))
            .into_any_element()
    }

    fn filter_menu_view(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let me = cx.entity();
        let sorts = [SortKey::Name, SortKey::Status, SortKey::Created];
        let filters = [Filter::All, Filter::Running, Filter::Stopped];
        let mut rows = vec![];
        for (i, s) in sorts.iter().enumerate() {
            let mut r =
                MenuRow::new(format!("Sort by {}", s.title())).checked(self.state.sort.key == *s);
            if i == 0 {
                r = r.group(Some("Sort"));
            }
            rows.push(r);
        }
        for (i, f) in filters.iter().enumerate() {
            let mut r = MenuRow::new(f.title()).checked(self.state.filter == *f);
            if i == 0 {
                r = r.group(Some("Show"));
            }
            rows.push(r);
        }
        let spec = MenuSpec {
            rows,
            ..Default::default()
        };
        let on: MenuHandler = Rc::new(move |ev, _, cx| {
            if let MenuEvent::Pick(i) = ev {
                me.update(cx, |this, cx| {
                    this.filter_menu = false;
                    if i < 3 {
                        // A pick on the sort key that already stands keeps its direction.
                        if this.state.sort.key != sorts[i] {
                            this.dispatch(ContainersAction::SetSort(sorts[i]), cx);
                        }
                    } else {
                        this.dispatch(ContainersAction::SetFilter(filters[i - 3]), cx);
                    }
                    cx.notify();
                });
            }
        });
        div()
            .absolute()
            .top(px(0.0))
            .left(px(castle_kit::list_detail::list_width() - 190.0))
            .w(px(190.0))
            .child(choice_menu(
                "containers.filter-menu",
                &spec,
                &MenuView::default(),
                &theme,
                on,
            ))
            .test_id("containers.filter-menu")
            .into_any_element()
    }

    pub(super) fn split(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let list = self.list_pane(window, cx);
        let detail = self.detail_pane(window, cx);
        // Nothing selected: the list takes the room beside the one-line detail (r07 M5).
        let wide = self.state.selection.single().is_none() && self.state.selection.len() <= 1;
        ListDetail::new("containers", &self.ld)
            .list(list)
            .detail(Some(detail))
            .wide_list(wide)
            .tabs_in_pane(false)
            .list_width(castle_kit::list_detail::list_width())
            .into_any_element()
    }

    pub(super) fn loading(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(metrics::S8))
            .flex_col()
            .child(
                div()
                    .w(px(76.0))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(theme.color(&color::FILL))
                    .child(
                        div()
                            .w(px(28.0))
                            .h_full()
                            .rounded_full()
                            .bg(theme.color(&color::ACCENT)),
                    ),
            )
            .child(
                text_style(div(), TextStyle::Body)
                    .text_color(theme.color(&color::TEXT2))
                    .child("Loading containers…"),
            )
            .test_id("containers.loading")
            .text("Loading containers…")
            .into_any_element()
    }

    pub(super) fn message(
        &self,
        id: &'static str,
        title: &str,
        message: &str,
        action: Option<(&'static str, ContainersAction)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut e = EmptyState::new(id, title.to_string()).message(message.to_string());
        if let Some((label, a)) = action {
            e = e.action(
                label,
                cx.listener(move |this, _: &ClickEvent, _, cx| this.dispatch(a.clone(), cx)),
            );
        }
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(e)
            .test_id(id)
            .text(title.to_string())
            .into_any_element()
    }

    pub(super) fn failed(
        &mut self,
        e: DeskError,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use desk_model::ErrorCode;
        let target = self.state.target.get();
        let id = target.as_ref().map(|t| t.as_str()).unwrap_or_default();
        // A Colima machine that is stopped has its own Start (Skip for Now on a first run with nothing running lands here); another
        // engine that does not answer is named, with what to do ("arcbox is not running", "Open arcbox, then Try Again").
        let screen = if self.state.engine_starting {
            Some(crate::screens::starting(
                "containers.engine-starting",
                &self.state.target_name(),
            ))
        } else if crate::screens::is_colima_machine(id)
            && desk_model::engine_names::docker_not_answering(&e)
        {
            // Colima says the machine runs but its Docker refuses (containers-list-S64): plain words, Restart, the path only below.
            Some(crate::screens::not_answering(
                "containers.not-answering",
                &self.state.target_name(),
                &e.message,
            ))
        } else if crate::screens::is_colima_machine(id)
            && (e.code == ErrorCode::MachineNotRunning || e.code == ErrorCode::DockerUnreachable)
        {
            Some(crate::screens::stopped(
                "containers.machine-stopped",
                &self.state.target_name(),
                "Docker runs inside this machine. Start it to see your containers.",
            ))
        } else if !crate::screens::is_colima_machine(id) && e.code == ErrorCode::DockerUnreachable {
            Some(crate::screens::not_running("containers.engine-off", id))
        } else {
            None
        };
        if let Some(sc) = screen {
            return self.draw_screen(sc, window, cx);
        }
        let title = match e.code {
            ErrorCode::MachineNotRunning => "Machine is stopped".to_string(),
            _ => e.message.clone(),
        };
        let hint = e
            .recovery
            .clone()
            .unwrap_or_else(|| "Check the connection and try again.".into());
        self.error_screen(&title, &hint, window, cx)
    }

    fn list_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let editor = self.search_editor();
        let search = text_field(&editor).icon("search").build(window, cx);
        let rows = Rc::new(self.state.rows());
        // The chosen row comes into view when the choice changes (a state that selects a row far down the list, an arrow key).
        let chosen = self.state.selection.single().cloned();
        if let Some(ix) = scroll_target(&rows, chosen.as_ref(), self.scrolled_to.as_ref()) {
            self.list_scroll
                .scroll_to_item(ix, gpui::ScrollStrategy::Nearest);
            self.scrolled_to = chosen;
        } else if chosen.is_none() {
            self.scrolled_to = None;
        }
        let body: AnyElement = if self.state.containers.is_empty() {
            self.message(
                "containers.empty",
                "No containers",
                "Run one with docker run or docker compose up in Terminal and it shows up here.",
                Some(("New Container", ContainersAction::OpenNew(None))),
                cx,
            )
        } else if rows.is_empty() {
            self.message(
                "containers.search-none",
                "No container matches",
                "Try another word.",
                None,
                cx,
            )
        } else {
            let count = rows.len();
            gpui::uniform_list(
                "containers.list",
                count,
                cx.processor(
                    move |this: &mut Self, range: std::ops::Range<usize>, _w, cx| {
                        range.map(|i| this.row(&rows[i], cx)).collect::<Vec<_>>()
                    },
                ),
            )
            .track_scroll(&self.list_scroll)
            .size_full()
            .into_any_element()
        };
        // What the sheets started and is still going (or failed): rows above the list, so the app stays usable meanwhile.
        let me = cx.entity();
        let actions = crate::job_row::JobRowActions {
            retry: {
                let me = me.clone();
                Rc::new(move |id, _, cx| {
                    me.update(cx, |this, cx| {
                        this.dispatch(ContainersAction::RetryJob(id), cx)
                    })
                })
            },
            edit: {
                let me = me.clone();
                Rc::new(move |id, _, cx| {
                    me.update(cx, |this, cx| {
                        this.dispatch(ContainersAction::EditJob(id), cx)
                    })
                })
            },
            cancel: {
                let me = me.clone();
                Rc::new(move |id, _, cx| {
                    me.update(cx, |this, cx| {
                        this.dispatch(ContainersAction::CancelJob(id), cx)
                    })
                })
            },
            dismiss: Rc::new(move |id, _, cx| {
                me.update(cx, |this, cx| {
                    this.dispatch(ContainersAction::DismissJob(id), cx)
                })
            }),
        };
        let jobs =
            crate::job_row::job_rows("containers", &self.state.job_rows(), &actions, window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(metrics::S16))
                    .pb(px(metrics::S8))
                    .child(search)
                    .test_id("containers.search"),
            )
            .children(jobs)
            .child(div().flex_1().min_h_0().child(body))
            .bg(theme.color(&color::PAGE))
            .into_any_element()
    }

    fn row(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        match row {
            Row::OtherHeader { count } => div()
                .h(px(ROW_HEIGHT))
                .px(px(metrics::S16))
                .flex()
                .items_end()
                .pb(px(metrics::S8))
                .child(section_label("Other containers", Some(*count), &theme))
                .test_id("containers.other-header")
                .text("Other containers")
                .into_any_element(),
            Row::NoneActive => div()
                .h(px(ROW_HEIGHT))
                .px(px(metrics::S16))
                .flex()
                .items_center()
                .child(
                    text_style(div(), TextStyle::Body)
                        .text_color(theme.color(&color::TEXT3))
                        .child("No container is running."),
                )
                .test_id("containers.none-active")
                .text("No container is running.")
                .into_any_element(),
            Row::InactiveHeader { count, open } => {
                let open = *open;
                div()
                    .id("containers.inactive.toggle")
                    .h(px(ROW_HEIGHT))
                    .px(px(metrics::S16))
                    .flex()
                    .items_center()
                    .gap(px(metrics::S8))
                    .cursor_pointer()
                    // InactiveFold's disclosure: `chevron.right` 11 semibold, turned a quarter when open (text2 in Swift).
                    .child(
                        icon(
                            if open {
                                "chevron-down"
                            } else {
                                "chevron-right"
                            },
                            12.0,
                            theme.color(&color::TEXT3),
                        )
                        .point(11.0)
                        .weight(Weight::Semibold),
                    )
                    .child(section_label("Stopped", Some(*count), &theme))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.dispatch(ContainersAction::ToggleInactive, cx)
                    }))
                    .test_id("containers.inactive.toggle")
                    .text(if open { "Open" } else { "Folded" })
                    .into_any_element()
            }
            Row::Project {
                name,
                running,
                total,
                folded,
            } => self.project_row(name, *running, *total, *folded, cx),
            Row::Member(id) => self.container_row(id, true, cx),
            Row::Container(id) => self.container_row(id, false, cx),
        }
    }

    fn row_shell(
        &self,
        id: String,
        key: RowKey,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let theme = cx.theme();
        let k1 = key.clone();
        let k2 = key;
        let group = SharedString::from(format!("{id}.hit"));
        let (tint, hover) = (
            theme.color(&color::LIST_SELECTED),
            theme.color(&color::ROW_HOVER),
        );
        let g = group.clone();
        div()
            .id(SharedString::from(id))
            .group(group)
            .relative()
            .h(px(ROW_HEIGHT))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .cursor_pointer()
            // The tint is a rounded plate set in from the list's edges (the Swift list), under the row's own content.
            .child(
                div()
                    .absolute()
                    .top(px(1.0))
                    .bottom(px(1.0))
                    .left(px(metrics::S8))
                    .right(px(metrics::S8))
                    .rounded(px(metrics::RADIUS_CONTROL))
                    .when(selected, |d| d.bg(tint))
                    .when(!selected, |d| d.group_hover(g, |d| d.bg(hover))),
            )
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                let m = ev.modifiers();
                this.filter_menu = false;
                this.dispatch(
                    ContainersAction::Click {
                        key: k1.clone(),
                        mods: Mods {
                            shift: m.shift,
                            ctrl: m.control || m.platform,
                        },
                    },
                    cx,
                );
                window.focus(&this.focus, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    this.menu_at = ev.position;
                    this.dispatch(ContainersAction::OpenMenu(k2.clone()), cx);
                }),
            )
    }

    fn slot(
        &self,
        id: String,
        glyph: &'static str,
        tip: &'static str,
        cx: &mut Context<Self>,
        on: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let theme = cx.theme();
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
            // OutlineRow's slot buttons: 12 medium in text2.
            .child(
                icon(glyph, 14.0, theme.color(&color::TEXT2))
                    .point(12.0)
                    .weight(Weight::Medium),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                on(this, cx);
            }))
            .tip(tip)
            .test_id(id)
            .text(tip)
            .into_any_element()
    }

    fn empty_slot() -> AnyElement {
        div().size(px(24.0)).flex_none().into_any_element()
    }

    fn project_row(
        &self,
        name: &str,
        running: usize,
        total: usize,
        folded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let key = RowKey::Project(name.to_string());
        let selected = self.state.selection.is_selected(&key);
        let n1 = name.to_string();
        let n2 = name.to_string();
        let n3 = name.to_string();
        let n4 = name.to_string();
        let any_running = running > 0;
        let state_slot = if any_running {
            self.slot(
                format!("containers.group.{name}-stop"),
                "stop-fill",
                "Stop",
                cx,
                move |this, cx| {
                    this.dispatch(
                        ContainersAction::Act {
                            keys: vec![RowKey::Project(n1.clone())],
                            action: ContainerAction::Stop,
                        },
                        cx,
                    )
                },
            )
        } else {
            self.slot(
                format!("containers.group.{name}-start"),
                "play-fill",
                "Start",
                cx,
                move |this, cx| {
                    this.dispatch(
                        ContainersAction::Act {
                            keys: vec![RowKey::Project(n2.clone())],
                            action: ContainerAction::Start,
                        },
                        cx,
                    )
                },
            )
        };
        let remove = self.slot(
            format!("containers.group.{name}-remove"),
            "trash",
            "Remove",
            cx,
            move |this, cx| {
                this.dispatch(
                    ContainersAction::AskRemove(vec![RowKey::Project(n3.clone())]),
                    cx,
                )
            },
        );
        let toggle = div()
            .id(SharedString::from(format!(
                "containers.group.{name}-toggle"
            )))
            .w(px(26.0))
            .h_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            // OutlineRow's disclosure: `chevron.right` 11 semibold, turned a quarter when open.
            .child(
                icon(
                    if folded {
                        "chevron-right"
                    } else {
                        "chevron-down"
                    },
                    14.0,
                    theme.color(&color::TEXT2),
                )
                .point(11.0)
                .weight(Weight::Semibold),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.dispatch(ContainersAction::ToggleProject(n4.clone()), cx)
            }))
            .test_id(format!("containers.group.{name}-toggle"))
            .text(if folded { "Folded" } else { "Open" });
        self.row_shell(format!("containers.group.{name}"), key, selected, cx)
            .child(div().w(px(8.0)).flex_none())
            .child(toggle)
            .child(div().w(px(4.0)).flex_none())
            .child(project_stack(name))
            .child(div().w(px(8.0)).flex_none())
            .child(
                text_style(div(), TextStyle::Callout)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.color(&color::TEXT))
                    .child(name.to_string()),
            )
            .child(
                text_style(div(), TextStyle::Callout)
                    .flex_none()
                    .mr(px(metrics::S8))
                    .text_color(theme.color(&color::TEXT2))
                    .child(format!("{running}/{total}")),
            )
            .child(Self::empty_slot())
            .child(state_slot)
            .child(remove)
            .child(div().w(px(16.0)).flex_none())
            .test_id(format!("containers.group.{name}"))
            .text(name.to_string())
            .into_any_element()
    }

    fn container_row(&self, id: &str, member: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let Some(c) = self.state.container(id).cloned() else {
            return div().h(px(ROW_HEIGHT)).into_any_element();
        };
        let key = RowKey::Container(c.id.clone());
        let selected = self.state.selection.is_selected(&key);
        let busy = self.state.is_busy(&c.id);
        let title = if member {
            c.compose_service.clone().unwrap_or_else(|| c.name.clone())
        } else {
            c.name.clone()
        };
        let second = match (c.state, c.health) {
            (_, desk_model::ContainerHealth::Unhealthy) => format!("Unhealthy · {}", c.image),
            (ContainerState::Paused, _) => format!("Paused · {}", c.image),
            _ => c.image.clone(),
        };
        let name = c.name.clone();
        let ports = self.state.port_urls(&c);
        let link = match ports.first() {
            Some((host_port, _, _)) => {
                let (id1, hp) = (c.id.clone(), *host_port);
                self.slot(
                    format!("containers.row.{name}-open"),
                    "link",
                    "Open in browser",
                    cx,
                    move |this, cx| {
                        this.dispatch(
                            ContainersAction::OpenPort {
                                id: id1.clone(),
                                host_port: hp,
                            },
                            cx,
                        )
                    },
                )
            }
            None => Self::empty_slot(),
        };
        let (a, b) = (c.id.clone(), c.id.clone());
        let state_slot = match c.state {
            ContainerState::Paused => self.slot(
                format!("containers.row.{name}-resume"),
                "play-fill",
                "Resume",
                cx,
                move |this, cx| {
                    this.dispatch(
                        ContainersAction::Act {
                            keys: vec![RowKey::Container(a.clone())],
                            action: ContainerAction::Unpause,
                        },
                        cx,
                    )
                },
            ),
            s if s.is_running() => self.slot(
                format!("containers.row.{name}-stop"),
                "stop-fill",
                "Stop",
                cx,
                move |this, cx| {
                    this.dispatch(
                        ContainersAction::Act {
                            keys: vec![RowKey::Container(a.clone())],
                            action: ContainerAction::Stop,
                        },
                        cx,
                    )
                },
            ),
            _ => self.slot(
                format!("containers.row.{name}-start"),
                "play-fill",
                "Start",
                cx,
                move |this, cx| {
                    this.dispatch(
                        ContainersAction::Act {
                            keys: vec![RowKey::Container(a.clone())],
                            action: ContainerAction::Start,
                        },
                        cx,
                    )
                },
            ),
        };
        let remove = self.slot(
            format!("containers.row.{name}-remove"),
            "trash",
            "Remove",
            cx,
            move |this, cx| {
                this.dispatch(
                    ContainersAction::AskRemove(vec![RowKey::Container(b.clone())]),
                    cx,
                )
            },
        );
        let indent = if member { 42.0 } else { 29.0 };
        self.row_shell(format!("containers.row.{name}"), key, selected, cx)
            .child(div().w(px(indent)).flex_none())
            .child(container_tile(&c, &theme))
            .child(div().w(px(12.0)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        text_style(div(), TextStyle::Callout)
                            .truncate()
                            .text_color(theme.color(&color::TEXT))
                            .child(title),
                    )
                    .child(
                        text_style(div(), TextStyle::Body)
                            .truncate()
                            .text_color(theme.color(&color::TEXT2))
                            .child(second),
                    ),
            )
            .child(link)
            .child(state_slot)
            .child(remove)
            .child(div().w(px(16.0)).flex_none())
            .opacity(if busy { 0.5 } else { 1.0 })
            .test_id(format!("containers.row.{name}"))
            .text(c.name.clone())
            .into_any_element()
    }

    /// The right-click menu of the row the state names (S36).
    pub(super) fn context_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let key = self.state.menu.clone()?;
        let theme = cx.theme();
        let me = cx.entity();
        let mut rows: Vec<MenuRow> = vec![];
        let mut cmds: Vec<Cmd> = vec![];
        let mut push = |r: MenuRow, c: Cmd| {
            rows.push(r);
            cmds.push(c);
        };
        match &key {
            RowKey::Project(_) => {
                push(
                    MenuRow::new("Start All").icon("play-fill"),
                    Cmd::Act(ContainerAction::Start),
                );
                push(
                    MenuRow::new("Stop All").icon("stop-fill"),
                    Cmd::Act(ContainerAction::Stop),
                );
                push(
                    MenuRow::new("Restart All").icon("rotate-cw"),
                    Cmd::Act(ContainerAction::Restart),
                );
                push(
                    MenuRow::new("Logs").icon("file-text").group(None),
                    Cmd::Tab(Tab::Logs),
                );
                push(
                    MenuRow::new("Delete Project…")
                        .icon("trash")
                        .danger(true)
                        .group(None),
                    Cmd::Remove,
                );
            }
            RowKey::Container(id) => {
                let c = self.state.container(id)?.clone();
                let running = c.state.is_running();
                let paused = c.state == ContainerState::Paused;
                let several = self.state.selection.len() > 1;
                if running || paused {
                    push(
                        MenuRow::new("Stop").icon("stop-fill"),
                        Cmd::Act(ContainerAction::Stop),
                    );
                } else {
                    push(
                        MenuRow::new("Start").icon("play-fill"),
                        Cmd::Act(ContainerAction::Start),
                    );
                }
                push(
                    MenuRow::new("Restart").icon("rotate-cw"),
                    Cmd::Act(ContainerAction::Restart),
                );
                push(
                    MenuRow::new("Kill")
                        .icon("octagon-x")
                        .disabled(!(running || paused)),
                    Cmd::Act(ContainerAction::Kill),
                );
                push(
                    MenuRow::new(if paused { "Resume" } else { "Pause" })
                        .icon(if paused { "play-fill" } else { "circle-dashed" })
                        .disabled(!(running || paused)),
                    Cmd::Act(ContainerAction::Pause),
                );
                push(
                    MenuRow::new("Delete…").icon("trash").danger(true),
                    Cmd::Remove,
                );
                push(
                    MenuRow::new("Logs")
                        .icon("file-text")
                        .group(None)
                        .disabled(several),
                    Cmd::Tab(Tab::Logs),
                );
                push(
                    MenuRow::new("Terminal")
                        .icon("terminal")
                        .disabled(several || !running),
                    Cmd::Tab(Tab::Terminal),
                );
                push(
                    MenuRow::new("Files").icon("folder").disabled(several),
                    Cmd::Tab(Tab::Files),
                );
                let port = self.state.port_urls(&c).first().map(|p| p.0);
                push(
                    MenuRow::new("Open in Browser")
                        .icon("globe")
                        .disabled(port.is_none() || several),
                    Cmd::OpenBrowser(port.unwrap_or(0)),
                );
                push(
                    MenuRow::new("Copy ID")
                        .icon("copy")
                        .group(None)
                        .disabled(several),
                    Cmd::Copy("id"),
                );
                push(
                    MenuRow::new("Copy Name").icon("copy").disabled(several),
                    Cmd::Copy("name"),
                );
                push(
                    MenuRow::new("Copy Image").icon("copy").disabled(several),
                    Cmd::Copy("image"),
                );
            }
        }
        let _ = Cmd::None;
        let spec = MenuSpec {
            rows,
            ..Default::default()
        };
        let key2 = key.clone();
        let on: MenuHandler = Rc::new(move |ev, _, cx| {
            let MenuEvent::Pick(i) = ev else { return };
            let cmd = cmds[i].clone();
            let key = key2.clone();
            me.update(cx, |this, cx| {
                use ContainersAction as A;
                let ids = if this.state.selection.is_selected(&key) {
                    vec![]
                } else {
                    vec![key.clone()]
                };
                let c = match &key {
                    RowKey::Container(id) => this.state.container(id).cloned(),
                    _ => None,
                };
                this.dispatch(A::CloseMenu, cx);
                match cmd {
                    Cmd::Act(a) => this.dispatch(
                        A::Act {
                            keys: ids,
                            action: a,
                        },
                        cx,
                    ),
                    Cmd::Remove => this.dispatch(A::AskRemove(ids), cx),
                    Cmd::Tab(t) => {
                        this.dispatch(A::SelectTab(t), cx);
                    }
                    Cmd::OpenBrowser(p) => {
                        if let Some(c) = c {
                            this.dispatch(
                                A::OpenPort {
                                    id: c.id,
                                    host_port: p,
                                },
                                cx,
                            )
                        }
                    }
                    Cmd::Copy(what) => {
                        if let Some(c) = c {
                            let text = match what {
                                "id" => c.id.clone(),
                                "name" => c.name.clone(),
                                _ => c.image.clone(),
                            };
                            let label = if what == "id" {
                                "ID".to_string()
                            } else {
                                what.to_string()
                            };
                            this.dispatch(A::Copy { label, text }, cx)
                        }
                    }
                    Cmd::None => {}
                }
            });
        });
        Some(
            div()
                .w(px(210.0))
                .child(choice_menu(
                    "containers.context-menu",
                    &spec,
                    &MenuView::default(),
                    &theme,
                    on,
                ))
                .test_id("containers.context-menu")
                .into_any_element(),
        )
    }
}
