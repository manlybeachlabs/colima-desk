// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Welcome & Connection Manager window (docs/spec-connections-ia.md ia-S26 to S37). State and logic are
//! `desk_state::manager` (`ManagerState`, its reducer); this file draws them, carries out the effects and hands what leaves the window
//! to the app through [`ConnectionOpener`].
//!
//! Left pane: the app's icon and name, one line, the three actions and the "Show this window at startup" checkbox. Right
//! pane: the search field and "+ New", then "This computer" and "Remote", the engines found on this computer with Add, or the empty
//! state with the three actions as cards. "Connect to a remote host" and "+ New" draw the Connections page's Add connection sheet over
//! the window (the page built with `ToolbarSlots::set_sheet_only`).
//!
//! Ids: `manager`, `manager.title`, `manager.show-on-start`, `manager.action.<colima|local|remote>`, `manager.search`, `manager.new`,
//! `manager.group.<computer|remote|found>`, `manager.row.<slug>` (`manager.row.colima`; `focused` while it is the highlighted row),
//! `manager.row.<slug>.sign-in`, `manager.found.<slug>`, `manager.found.<slug>.add`, `manager.found.none`, `manager.add-address`,
//! `manager.no-match`, `manager.empty`, `manager.card.<colima|local|remote>`.

use crate::runtime::EffectRunner;
use crate::shell::ToolbarSlots;
use crate::{entry, PageEnv, PageId, WorldInfo};
use castle_kit::text_field::{new_single_line, text_field, FieldEditor};
use castle_kit::{
    checkbox, icon, test_id::TestIdExt as _, text_style, with_focus_ring, Button, ButtonRole,
    ButtonSize, CheckState, ThemeExt as _,
};
use castle_tokens::{color, metrics, TextStyle};
use desk_model::DeskClients;
use desk_state::manager::{
    self, FoundRow, ManagerAction, ManagerDelegate, ManagerKey, ManagerList, ManagerRow,
    ManagerState, StartAction,
};
use desk_state::shell::{ConnId, ShellPage};
use desk_state::{Deps, Reducer};
use gpui::{
    div, prelude::*, px, AnyElement, AnyView, App, ClickEvent, Context, ElementId, FocusHandle,
    FontWeight, Global, KeyDownEvent, Render, Window,
};
use std::rc::Rc;

/// The window's size (the left pane 300, the list the rest).
pub const WINDOW_SIZE: (f32, f32) = (900.0, 600.0);
const LEFT_WIDTH: f32 = 300.0;
const ROW_HEIGHT: f32 = 52.0;

/// What a window asks of the app: the manager, or a connection's window (opened, or brought to the front, ia-S07).
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Manager,
    Open {
        conn: ConnId,
        page: Option<ShellPage>,
    },
}

/// Set by the app: what opens the manager or a connection's window. Without it (a test, a picture) the asks go nowhere.
#[derive(Clone)]
pub struct ConnectionOpener(pub Rc<OpenFn>);

/// What the app does with an ask.
pub type OpenFn = dyn Fn(Ask, &mut App);

impl Global for ConnectionOpener {}

/// Hands `ask` to the app once the current update is over.
pub fn ask(ask: Ask, cx: &mut App) {
    if let Some(opener) = cx.try_global::<ConnectionOpener>().cloned() {
        cx.defer(move |cx| (opener.0)(ask, cx));
    }
}

/// The window's title: the app's name (ia-S26).
pub fn window_title() -> String {
    crate::window_title(None)
}

/// What the manager starts with.
#[derive(Clone)]
pub struct ManagerEnv {
    pub clients: DeskClients,
    pub world: WorldInfo,
}

pub struct ManagerView {
    env: ManagerEnv,
    pub(crate) state: ManagerState,
    reducer: Box<dyn Reducer<State = ManagerState, Action = ManagerAction>>,
    runner: EffectRunner<ManagerAction>,
    search: FieldEditor,
    focus: FocusHandle,
    /// The Connections page drawn for its Add connection sheet only, and the slots it tells through when the sheet goes.
    add: Option<(AnyView, ToolbarSlots)>,
    /// An ask for the sheet, built at the next draw (building a page needs the window).
    pending_add: Option<ToolbarSlots>,
    navigator: desk_state::Navigator,
    /// "Use an engine you already have" was pressed: the keyboard goes to the first Add at the next draw.
    found_asked_seen: u32,
    _subs: Vec<gpui::Subscription>,
    _listen: Option<gpui::Task<()>>,
}

impl ManagerView {
    pub fn new(env: ManagerEnv, window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::install::provide(&env.clients, cx);
        let search = new_single_line("Search connections…", window, cx);
        let mut subs = Vec::new();
        if let Some(entity) = search.single_state() {
            let watched = search.clone();
            subs.push(cx.subscribe_in(
                entity,
                window,
                move |this: &mut Self,
                      _,
                      event: &castle_kit::gpui_base::input::InputEvent,
                      _,
                      cx| {
                    if matches!(event, castle_kit::gpui_base::input::InputEvent::Change) {
                        let text = watched.value(cx);
                        if this.state.search != text {
                            this.dispatch(ManagerAction::SearchChanged(text), cx);
                        }
                    }
                },
            ));
        }
        let focus = cx.focus_handle();
        let navigator = desk_state::Navigator::new();
        // The Add sheet saved a connection: the list is read again at once (ia-S35).
        let requests = navigator.requests();
        let listen = cx.spawn(async move |this, cx| {
            while let Ok(request) = requests.recv().await {
                if request.refresh_targets
                    && this
                        .update(cx, |v, cx| v.dispatch(ManagerAction::Refresh, cx))
                        .is_err()
                {
                    break;
                }
            }
        });
        let state = ManagerState {
            computer_name: if castle_kit::key_chord::Platform::current().is_mac() {
                "This Mac"
            } else {
                "This computer"
            },
            ..ManagerState::default()
        };
        let mut this = Self {
            runner: EffectRunner::with_deps(
                Deps::live(env.clients.clone()).with_navigator(navigator.clone()),
            ),
            env,
            state,
            reducer: Box::new(manager::reducer()),
            search,
            focus: focus.clone(),
            add: None,
            pending_add: None,
            navigator,
            found_asked_seen: 0,
            _subs: subs,
            _listen: Some(listen),
        };
        this.dispatch(ManagerAction::OnAppear, cx);
        window.defer(cx, {
            let search = this.search.clone();
            move |window, cx| search.focus(window, cx)
        });
        this
    }

    pub fn state(&self) -> &ManagerState {
        &self.state
    }

    /// The manager came to the front again (ia-S66): the search starts empty, with the keyboard in it.
    pub fn brought_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.set_value("", window, cx);
        self.dispatch(ManagerAction::BroughtForward, cx);
        let search = self.search.clone();
        window.defer(cx, move |window, cx| search.focus(window, cx));
    }

    /// Whether the Add connection sheet is drawn over the window.
    pub fn add_open(&self) -> bool {
        self.add.is_some()
    }

    pub fn act(&mut self, action: ManagerAction, cx: &mut Context<Self>) {
        self.dispatch(action, cx);
    }

    fn dispatch(&mut self, action: ManagerAction, cx: &mut Context<Self>) {
        if let ManagerAction::Delegate(d) = &action {
            match d.clone() {
                ManagerDelegate::Open { conn, page } => ask(Ask::Open { conn, page }, cx),
                ManagerDelegate::AddConnection { address } => self.ask_add(address, cx),
            }
        }
        let effect = self.reducer.reduce(&mut self.state, action);
        self.runner
            .run_effect(effect, cx, |this, action, cx| this.dispatch(action, cx));
        cx.notify();
    }

    /// The Add connection sheet, on its SSH tab, over the window (built at the next draw, which has a window).
    fn ask_add(&mut self, address: Option<String>, cx: &mut Context<Self>) {
        let slots = ToolbarSlots::new();
        slots.attach(cx.entity_id(), self.navigator.clone());
        slots.set_open_add(true);
        slots.set_sheet_only(true);
        slots.set_add_address(address);
        self.pending_add = Some(slots);
        cx.notify();
    }

    fn build_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slots) = self.pending_add.take() else {
            return;
        };
        let page_env = PageEnv {
            clients: self.env.clients.clone(),
            world: self.env.world.clone(),
            target: None,
            target_handle: desk_state::Shared::new(None),
            no_target: None,
            state: None,
            toolbar: slots.clone(),
            jobs: desk_state::Jobs::new(
                Deps::live(self.env.clients.clone()),
                std::sync::Arc::new(crate::runtime::GpuiSpawn::new(cx)),
            ),
        };
        let view = (entry(PageId::Connections).view)(&page_env, window, cx);
        self.add = Some((view, slots));
    }

    fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.add.is_some() {
            return;
        }
        let m = &e.keystroke.modifiers;
        if m.control || m.alt || m.platform || m.shift {
            return;
        }
        let in_field = self.search.focus_handle(cx).is_focused(window);
        let key = match e.keystroke.key.as_str() {
            "down" => ManagerKey::Down,
            "up" => ManagerKey::Up,
            "enter" if in_field || window.focused(cx).as_ref() == Some(&self.focus) => {
                ManagerKey::Return
            }
            "home" if !in_field => ManagerKey::Home,
            "end" if !in_field => ManagerKey::End,
            _ => return,
        };
        self.dispatch(ManagerAction::Key(key), cx);
        window.prevent_default();
        cx.stop_propagation();
    }
}

fn plain_text(style: TextStyle, ink: gpui::Hsla, text: impl Into<String>) -> gpui::Div {
    let text: String = text.into();
    text_style(div(), style).text_color(ink).child(text)
}

/// A large action of the left pane, or a card of the empty state.
fn action_view(
    action: StartAction,
    card: bool,
    window: &mut Window,
    cx: &mut Context<ManagerView>,
) -> AnyElement {
    let theme = cx.theme();
    let key = if card {
        format!("manager-card-{}", action.slug())
    } else {
        format!("manager-action-{}", action.slug())
    };
    let el = div()
        .id(ElementId::from(gpui::SharedString::from(key.clone())))
        .w_full()
        .min_w_0()
        .p(px(if card { 14.0 } else { 10.0 }))
        .flex()
        .items_center()
        .gap(px(12.0))
        .rounded(px(12.0))
        .cursor_pointer()
        .bg(theme.color(&color::CARD))
        .border(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP))
        .hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        .child(
            div()
                .size(px(34.0))
                .flex_none()
                .rounded(px(9.0))
                .bg(theme.color(&color::ACCENT_SOFT))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(action.glyph(), 18.0, theme.color(&color::ACCENT))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.color(&color::TEXT))
                        .child(action.title()),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .text_color(theme.color(&color::TEXT3))
                        .child(action.line()),
                ),
        )
        .on_click(cx.listener(move |v, _, _, cx| v.act(ManagerAction::ActionTapped(action), cx)));
    let el = with_focus_ring(el, key.clone(), 12.0, false, false, &theme, window, cx);
    let el = crate::shell::act_on_enter(
        el,
        cx.listener(move |v, _, _, cx| v.act(ManagerAction::ActionTapped(action), cx)),
    );
    let id = if card {
        format!("manager.card.{}", action.slug())
    } else {
        format!("manager.action.{}", action.slug())
    };
    el.test_id(id)
        .focus_of(&key)
        .text(action.title())
        .into_any_element()
}

fn left_pane(
    state: &ManagerState,
    window: &mut Window,
    cx: &mut Context<ManagerView>,
) -> AnyElement {
    let theme = cx.theme();
    // With no saved connection the right pane's cards are the only ways in (ia-S67): the left pane keeps the app and the checkbox.
    let empty = state.list().empty && state.search.trim().is_empty();
    let mut actions = div().flex().flex_col().gap(px(8.0));
    if !empty {
        for a in StartAction::ALL {
            actions = actions.child(action_view(a, false, window, cx));
        }
    }
    let on = state.settings.show_manager_on_start;
    let me = cx.entity().downgrade();
    let toggle: castle_kit::interaction::Toggle = Rc::new(move |_, _, cx| {
        me.update(cx, |v, cx| v.act(ManagerAction::ShowOnStartToggled, cx))
            .ok();
    });
    let check = checkbox(
        "manager-show-on-start",
        "Show this window at startup",
        on,
        CheckState::default(),
        &theme,
        window,
        cx,
        toggle,
    )
    .test_id("manager.show-on-start")
    .focus_of("manager-show-on-start")
    .text(if on { "on" } else { "off" });
    div()
        .w(px(LEFT_WIDTH))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .p(px(24.0))
        .gap(px(16.0))
        .bg(theme.color(&color::SIDEBAR))
        .border_r(px(metrics::size::HAIRLINE))
        .border_color(theme.color(&color::SEP))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.0))
                .pt(px(12.0))
                .child(crate::settings::ui::app_icon(64.0))
                .child(
                    text_style(div(), TextStyle::Title)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.color(&color::TEXT))
                        .child(crate::launch::APP_NAME)
                        .test_id("manager.title")
                        .text(crate::launch::APP_NAME),
                )
                .child(
                    plain_text(
                        TextStyle::Caption,
                        theme.color(&color::TEXT2),
                        manager::PURPOSE,
                    )
                    .text_center(),
                ),
        )
        .child(actions)
        .child(div().flex_1())
        .child(check)
        .into_any_element()
}

fn group_title(title: &str, id: &str, cx: &mut Context<ManagerView>) -> AnyElement {
    let theme = cx.theme();
    text_style(div(), TextStyle::CaptionSemibold)
        .px(px(8.0))
        .pt(px(12.0))
        .pb(px(4.0))
        .text_color(theme.color(&color::TEXT3))
        .child(title.to_string())
        .test_id(format!("manager.group.{id}"))
        .text(title.to_string())
        .into_any_element()
}

fn row_view(
    row: &ManagerRow,
    highlighted: bool,
    window: &mut Window,
    cx: &mut Context<ManagerView>,
) -> AnyElement {
    let theme = cx.theme();
    let key = format!("manager-row-{}", row.slug);
    let (pick, conn) = (row.pick, row.conn.clone());
    let open = conn.clone();
    let mut el = div()
        .id(ElementId::from(gpui::SharedString::from(key.clone())))
        .h(px(ROW_HEIGHT))
        .w_full()
        .min_w_0()
        .px(px(10.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .rounded(px(10.0))
        .cursor_pointer()
        .when(highlighted, |d| d.bg(theme.color(&color::ACCENT_SOFT)))
        .when(!highlighted, |d| {
            d.hover(|d| d.bg(theme.color(&color::ROW_HOVER)))
        })
        .child(crate::shell::kind_tile(
            row.kind,
            row.dot,
            30.0,
            theme.color(&color::ACCENT),
            theme.color(&color::PAGE),
            &theme,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .font_weight(FontWeight::SEMIBOLD)
                        .truncate()
                        .text_color(theme.color(&color::TEXT))
                        .child(row.name.clone()),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .truncate()
                        .text_color(theme.color(&color::TEXT3))
                        .child(row.place.clone())
                        .test_id(format!("manager.row.{}.place", row.slug))
                        .text(row.place.clone()),
                ),
        );
    if let Some(id) = row.sign_in.clone() {
        let bid = format!("manager.row.{}.sign-in", row.slug);
        el = el.child(
            Button::new(gpui::SharedString::from(bid.clone()), ButtonRole::Secondary)
                .size(ButtonSize::Small)
                .label("Sign in")
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.act(ManagerAction::SignInTapped(id.clone()), cx)
                }))
                .build(window, cx)
                .test_id(bid)
                .text("Sign in"),
        );
    }
    let el = el.on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
        if e.click_count() >= 2 {
            v.act(ManagerAction::OpenTapped(conn.clone()), cx);
        } else {
            v.act(ManagerAction::Highlight(pick), cx);
        }
    }));
    let el = with_focus_ring(el, key.clone(), 10.0, false, false, &theme, window, cx);
    let el = crate::shell::act_on_enter(
        el,
        cx.listener(move |v, _, _, cx| v.act(ManagerAction::OpenTapped(open.clone()), cx)),
    );
    let mut t = el
        .test_id(format!("manager.row.{}", row.slug))
        .text(format!("{} · {}", row.name, row.place));
    if highlighted {
        t = t.focus_of(&key);
    }
    t.into_any_element()
}

fn found_view(row: &FoundRow, window: &mut Window, cx: &mut Context<ManagerView>) -> AnyElement {
    let theme = cx.theme();
    let id = row.id.clone();
    let bid = format!("manager.found.{}.add", row.slug);
    div()
        .h(px(ROW_HEIGHT))
        .w_full()
        .min_w_0()
        .px(px(10.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(crate::shell::kind_tile(
            desk_state::shell::ConnKind::Local,
            row.dot,
            30.0,
            theme.color(&color::TEXT2),
            theme.color(&color::PAGE),
            &theme,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(
                    text_style(div(), TextStyle::BodyMedium)
                        .truncate()
                        .text_color(theme.color(&color::TEXT))
                        .child(row.name.clone()),
                )
                .child(
                    text_style(div(), TextStyle::Caption)
                        .truncate()
                        .text_color(theme.color(&color::TEXT3))
                        .child(row.place.clone()),
                ),
        )
        .child(
            Button::new(gpui::SharedString::from(bid.clone()), ButtonRole::Secondary)
                .size(ButtonSize::Small)
                .label("Add")
                .on_click(
                    cx.listener(move |v, _, _, cx| v.act(ManagerAction::AddFound(id.clone()), cx)),
                )
                .build(window, cx)
                .test_id(bid.clone())
                .focus_of(&bid)
                .text("Add"),
        )
        .test_id(format!("manager.found.{}", row.slug))
        .text(format!("{} · {}", row.name, row.place))
        .into_any_element()
}

fn found_section(
    list: &ManagerList,
    asked: bool,
    window: &mut Window,
    cx: &mut Context<ManagerView>,
) -> Option<AnyElement> {
    let theme = cx.theme();
    if list.found.is_empty() {
        return asked.then(|| {
            plain_text(
                TextStyle::Caption,
                theme.color(&color::TEXT3),
                manager::NOTHING_FOUND,
            )
            .px(px(8.0))
            .pt(px(12.0))
            .test_id("manager.found.none")
            .text(manager::NOTHING_FOUND)
            .into_any_element()
        });
    }
    let mut col = div()
        .flex()
        .flex_col()
        .child(group_title("Found on this computer", "found", cx));
    for row in &list.found {
        col = col.child(found_view(row, window, cx));
    }
    Some(col.into_any_element())
}

fn right_pane(
    view: &ManagerView,
    window: &mut Window,
    cx: &mut Context<ManagerView>,
) -> AnyElement {
    let theme = cx.theme();
    let state = &view.state;
    let list = state.list();
    let highlight = state.highlighted(&list);
    let new_button = Button::new("manager.new", ButtonRole::Secondary)
        .glyph("plus")
        .label("New")
        .on_click(cx.listener(|v, _, _, cx| v.act(ManagerAction::NewTapped, cx)))
        .build(window, cx)
        .test_id("manager.new")
        .text("+ New");
    let top = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(16.0))
        .pt(px(16.0))
        .pb(px(8.0))
        .child(
            div().flex_1().min_w_0().child(
                text_field(&view.search)
                    .icon("search")
                    .test_id("manager.search")
                    .build(window, cx),
            ),
        )
        .child(new_button);
    let mut body = div()
        .id("manager-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .px(px(12.0))
        .pb(px(16.0));
    let asked = state.found_asked > 0;
    if list.empty && state.search.trim().is_empty() && state.looking_for_colima() {
        // Colima is still being read (containers-list-S65): a quiet row, never the empty chooser.
        body = body.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(8.0))
                .py(px(12.0))
                .child(castle_kit::icon("search", 14.0, theme.color(&color::TEXT3)))
                .child(plain_text(
                    TextStyle::Body,
                    theme.color(&color::TEXT2),
                    manager::LOOKING,
                ))
                .test_id("manager.looking")
                .text(manager::LOOKING),
        );
    } else if list.empty && state.search.trim().is_empty() {
        let mut cards = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .w_full()
            .max_w(px(460.0));
        for a in StartAction::ALL {
            cards = cards.child(action_view(a, true, window, cx));
        }
        body = body.child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .pt(px(36.0))
                .child(
                    text_style(div(), TextStyle::Title)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.color(&color::TEXT))
                        .child(manager::EMPTY_TITLE),
                )
                .child(cards)
                .child(plain_text(
                    TextStyle::Caption,
                    theme.color(&color::TEXT3),
                    manager::EMPTY_LINE,
                ))
                .test_id("manager.empty")
                .text(manager::EMPTY_TITLE),
        );
        body = body.children(found_section(&list, asked, window, cx));
    } else {
        if !list.computer.is_empty() {
            body = body.child(group_title("This computer", "computer", cx));
            for row in &list.computer {
                body = body.child(row_view(row, highlight == Some(row.pick), window, cx));
            }
        }
        if !list.remote.is_empty() {
            body = body.child(group_title("Remote", "remote", cx));
            for row in &list.remote {
                body = body.child(row_view(row, highlight == Some(row.pick), window, cx));
            }
        }
        if let Some(address) = list.add_address.clone() {
            let words = format!("Add {address} as an SSH host…");
            let a = address.clone();
            body = body.child(
                div()
                    .id("manager-add-address")
                    .h(px(40.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(10.0))
                    .cursor_pointer()
                    .bg(theme.color(&color::ACCENT_SOFT))
                    .child(icon("plus", 14.0, theme.color(&color::ACCENT)))
                    .child(plain_text(
                        TextStyle::Body,
                        theme.color(&color::TEXT),
                        words.clone(),
                    ))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.act(ManagerAction::AddAddressTapped(a.clone()), cx)
                    }))
                    .test_id("manager.add-address")
                    .text(words),
            );
        } else if list.no_match {
            body = body.child(
                plain_text(
                    TextStyle::Body,
                    theme.color(&color::TEXT3),
                    "No connection matches",
                )
                .px(px(8.0))
                .pt(px(16.0))
                .test_id("manager.no-match")
                .text("No connection matches"),
            );
        }
        if state.search.trim().is_empty() {
            body = body.children(found_section(&list, asked, window, cx));
        }
    }
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .bg(theme.color(&color::PAGE))
        .child(top)
        .child(body)
        .into_any_element()
}

impl Render for ManagerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.build_add(window, cx);
        if self
            .add
            .as_ref()
            .is_some_and(|(_, slots)| slots.sheet_closed())
        {
            self.add = None;
            let search = self.search.clone();
            window.defer(cx, move |window, cx| search.focus(window, cx));
        }
        // "Use an engine you already have": the keyboard on the first Add (ia-S35).
        if self.state.found_asked != self.found_asked_seen {
            self.found_asked_seen = self.state.found_asked;
            if let Some(first) = self.state.list().found.first() {
                let key = format!("manager.found.{}.add", first.slug);
                let handle = castle_kit::focus_ring::keyed_focus_handle(
                    ElementId::from((ElementId::from(gpui::SharedString::from(key)), "focus")),
                    window,
                    cx,
                );
                window.defer(cx, move |window, cx| {
                    handle.focus(window, cx);
                    castle_kit::keyboard_navigation::note_key(
                        &gpui::Keystroke::parse("tab").unwrap(),
                        cx,
                    );
                });
            }
        }
        let theme = cx.theme();
        let left = left_pane(&self.state, window, cx);
        let right = right_pane(self, window, cx);
        let overlay = self.add.as_ref().map(|(view, _)| {
            div()
                .absolute()
                .inset_0()
                .child(view.clone())
                .into_any_element()
        });
        div()
            .size_full()
            .relative()
            .flex()
            .bg(theme.color(&color::PAGE))
            .track_focus(&self.focus)
            .capture_key_down(
                cx.listener(|v, e: &KeyDownEvent, window, cx| v.key_down(e, window, cx)),
            )
            .child(left)
            .child(right)
            .children(overlay)
            .test_id("manager")
            .text(crate::launch::APP_NAME)
    }
}
