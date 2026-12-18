// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Colima Desk components on GPUI. One file per component; every colour, size and radius comes from `castle_tokens`.

pub mod assets;
pub mod badge;
pub mod button;
pub mod charts;
pub mod checkbox;
pub mod choice_menu;
pub mod compact_menu;
pub mod count;
pub mod disclosure_chevron;
pub mod edges;
pub mod empty_state;
pub mod files;
pub mod floating;
pub mod focus_areas;
pub mod focus_ring;
pub mod fold;
pub mod forms;
pub mod glass;
pub mod glide;
pub mod hover_fade;
pub mod icon;
pub mod icon_button;
pub mod interaction;
pub mod key_chord;
pub mod keyboard_navigation;
pub mod list_detail;
pub mod log_view;
pub(crate) mod mark_paint;
pub mod motion_state;
pub mod notice;
pub mod pill;
pub mod pixel;
pub mod popover;
pub mod popover_surface;
pub mod reduce_motion;
pub mod round_action;
pub mod scroll_area;
pub mod scroll_indicator;
pub mod section_label;
pub mod segmented_pill;
pub mod sentence_banner;
pub mod sheet;
pub mod sheet_host;
pub mod spring;
pub mod status_mark;
pub mod surface;
pub mod switch;
pub mod symbol_map;
pub mod symbols;
pub mod system_look;
pub mod table;
pub mod terminal;
pub mod test_id;
pub mod text;
pub mod text_field;
pub mod text_fit;
pub mod text_segmented;
pub mod theme;
pub mod toast;
pub mod toolbar;
pub mod toolbar_button;
pub mod tooltip;
pub mod tracked_text;
pub mod transition;
pub mod typing_pointer;
pub mod validation;

/// The pinned GPUI Kit foundation (`gpui-base` 0.11.0), re-exported so later jobs reach it through this crate.
pub use gpui_base;

pub use assets::{register_fonts, use_text_family, Assets};
pub use badge::{badge_text, toolbar_badge};
pub use badge::{count_badge, text_badge, text_badge_with_symbol};
pub use button::{Button, ButtonRole, ButtonSize};
pub use checkbox::{checkbox, CheckState};
pub use choice_menu::{
    choice_menu, choice_menu_with, fade_in, fade_out, lit_fade, MenuCursor, MenuEvent, MenuFade,
    MenuHandler, MenuRow, MenuSpec, MenuSubmenu, MenuView, PickHandler,
};
pub use choice_menu::{grow_menu, menu_key, row_for_digit, MenuKey};
pub use compact_menu::{compact_key, grow_compact, grow_compact_held, grow_kept, keep_menu};
pub use compact_menu::{compact_menu, compact_menu_with, step_cursor, CompactItem, LeaveHandler};
pub use count::{count, rolling_number};
pub use disclosure_chevron::{disclosure_chevron, disclosure_chevron_at, symbol_chevron};
pub use edges::{animated_field_chrome, field_chrome, kit_edge, EdgeEmphasis, FieldLook};
pub use empty_state::EmptyState;
pub use focus_ring::{focus_edge, focus_ring, focus_stop, with_focus_ring};
pub use hover_fade::{hover_fade, Hover, HoverFade};
pub use icon::{icon, icon_px, Icon, IconEl};
pub use icon_button::{foot_glyph_button, icon_button, icon_button_sized, list_glyph_button};
pub use interaction::{Interaction, PreviewState};
pub use key_chord::{KeyChord, Mods, Platform};
pub use motion_state::animate_to;
pub use notice::{
    inline_notice_row, notice_row, BannerAction, BannerVariant, LinePart, NoticeBanner, NoticeKind,
    NoticeLine,
};
pub use pill::{pill, Tone};
pub use popover::{CloseCause, Popover};
pub use popover_surface::popover_surface;
pub use reduce_motion::{motion, Motion, MotionMode};
pub use round_action::{round_action, round_icon_button, RoundLook};
pub use scroll_area::scroll_area;
pub use section_label::section_label;
pub use segmented_pill::{bubble_pill, step_wrap, LensMove, SegmentPick};
pub use segmented_pill::{segmented_pill, Segment};
pub use sentence_banner::{sentence_banner, SentenceTone};
pub use sheet::{Sheet, SheetButton, SheetFocus, SheetRole, SheetWidth};
pub use sheet_host::{sheet_host, SheetQueue};
pub use spring::{spring_config, Animated};
pub use status_mark::{
    freeze_breath, status_dot, status_shape, status_view, StatusShape, StatusSize,
};
pub use surface::{surface, RoundedRadiusExt, SurfaceExt};
pub use switch::{kit_switch, SwitchState};
pub use text::{text_style, TextStyleExt};
pub use text_field::{
    bare_input, ime_guard_key, keyed_multi_line, keyed_single_line, new_multi_line,
    new_single_line, text_field, FieldEditor, ImeKeyGuard, TextField,
};
pub use text_fit::text_width;
pub use text_segmented::{
    text_segmented, text_segmented_choice, text_segmented_regular, text_segmented_sized,
    thumb_span, SegmentChosen, TextSegment,
};
pub use theme::{rgba_of, Theme, ThemeExt};
pub use toast::toast;
pub use toolbar_button::{
    bare_toolbar_button, label_button_width, toolbar_icon_button, toolbar_icon_button_over,
    toolbar_label_button, BARE_GLYPH, BARE_SIDE,
};
pub use tooltip::{Align as TooltipAlign, Tip, TipExt, Tooltip};
pub use tracked_text::{tracked_text, TrackedText};
pub use transition::cut_then_fade_opacity;
