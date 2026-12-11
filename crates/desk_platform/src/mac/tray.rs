// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The menu bar item (MAC-003, first slice): an `NSStatusItem` with the llama, and the system's own menu under it, as the Swift app's
//! `MenuBarExtra` in `.menu` style. The app builds the menu from its menubar state ([`TrayState`], the same data the Linux tray draws);
//! a chosen item comes back as [`TrayEvent::Menu`] with the item's id, and the menu opening as [`TrayEvent::MenuAboutToShow`].
//!
//! Chosen over a Swift bridge because AppKit's status item takes about 200 lines of `objc2` and the build gets no second compiler;
//! `objc2` is already in the build through GPUI. The icon is the brand kit's llama as a template image (the system tints it for a light
//! or dark menu bar); "stopped" and "changing" are the same llama drawn fainter (the Swift icon does the same), "error" adds the words
//! to the tooltip.

use crate::tray::{TrayEntry, TrayEvent, TrayIcon, TrayState};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, Sel};
use objc2::{define_class, msg_send, sel, AllocAnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_foundation::{MainThreadMarker, NSData, NSSize, NSString};
use std::cell::RefCell;

/// The llama of the brand kit (`menu-bar-template-2x.png`, 36 x 36 px: 18 x 18 pt).
const LLAMA: &[u8] = include_bytes!("../../assets/menu-bar-template-2x.png");

/// How strongly the llama is drawn in a state (`StatusIcon.strength` of the Swift app: whole when a machine runs, faint when none does).
pub fn strength(icon: TrayIcon) -> f64 {
    match icon {
        TrayIcon::Running | TrayIcon::Error => 1.0,
        TrayIcon::Changing => 0.7,
        TrayIcon::Stopped => 0.4,
    }
}

/// The menu in the Swift app's order: the Containers section stands before the Machines section (the Linux tray lists the machines
/// first, spec linux-S29). The menu is cut at its separators; the group of machines (the second) and the group of containers (the
/// third, its first line "Containers" or "Containers on …") change places, and anything else stays as it was.
pub fn swift_order(menu: &[TrayEntry]) -> Vec<TrayEntry> {
    let mut groups: Vec<Vec<TrayEntry>> = vec![vec![]];
    for entry in menu {
        if *entry == TrayEntry::Separator {
            groups.push(vec![]);
        } else if let Some(last) = groups.last_mut() {
            last.push(entry.clone());
        }
    }
    let is_containers = |g: &Vec<TrayEntry>| matches!(g.first(), Some(TrayEntry::Header(h)) if h.starts_with("Containers"));
    if groups.len() > 2 && is_containers(&groups[2]) {
        groups.swap(1, 2);
    }
    let mut out = vec![];
    for (i, group) in groups.into_iter().enumerate() {
        if i > 0 {
            out.push(TrayEntry::Separator);
        }
        out.extend(group);
    }
    out
}

struct Ivars {
    events: async_channel::Sender<TrayEvent>,
    /// The id of every chosen-able item of the menu now shown, by the item's tag.
    ids: RefCell<Vec<String>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and the class has no Drop.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Target;

    unsafe impl NSObjectProtocol for Target {}

    unsafe impl NSMenuDelegate for Target {
        #[unsafe(method(menuWillOpen:))]
        fn menu_will_open(&self, _menu: &NSMenu) {
            let _ = self.ivars().events.try_send(TrayEvent::MenuAboutToShow);
        }
    }

    impl Target {
        #[unsafe(method(chosen:))]
        fn chosen(&self, sender: &NSMenuItem) {
            let tag = sender.tag();
            let id = usize::try_from(tag)
                .ok()
                .and_then(|i| self.ivars().ids.borrow().get(i).cloned());
            if let Some(id) = id {
                let _ = self.ivars().events.try_send(TrayEvent::Menu(id));
            }
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker, events: async_channel::Sender<TrayEvent>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            events,
            ids: RefCell::new(vec![]),
        });
        // SAFETY: NSObject's `init`.
        unsafe { msg_send![super(this), init] }
    }
}

/// A running menu bar item. It lives on the main thread (the app's tray host is an entity there); dropping it removes the item.
pub struct MacTray {
    item: Retained<NSStatusItem>,
    target: Retained<Target>,
    image: Retained<NSImage>,
    /// The one menu of the item. A new state is written into it in place, so a menu that is open shows it at once (a replaced menu would
    /// leave the open one as it was drawn).
    menu: Retained<NSMenu>,
    last: RefCell<Option<TrayState>>,
}

// SAFETY: the handle is created, updated and dropped by the app's tray host on the main thread (`update` and `drop` check for it and do
// nothing otherwise); the trait asks for `Send` only because the Linux tray runs on its own thread.
unsafe impl Send for MacTray {}

impl MacTray {
    /// Puts the item in the menu bar. `None` when not on the main thread or the llama cannot be read.
    pub fn start(events: async_channel::Sender<TrayEvent>, initial: &TrayState) -> Option<Self> {
        let mtm = MainThreadMarker::new()?;
        let data = NSData::with_bytes(LLAMA);
        let image = NSImage::initWithData(NSImage::alloc(), &data)?;
        image.setSize(NSSize::new(18.0, 18.0));
        image.setTemplate(true);
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let target = Target::new(mtm, events.clone());
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(objc2::runtime::ProtocolObject::from_ref(&*target)));
        item.setMenu(Some(&menu));
        let tray = MacTray {
            item,
            target,
            image,
            menu,
            last: RefCell::new(None),
        };
        tray.show(initial, mtm);
        let _ = events.try_send(TrayEvent::Availability(
            crate::tray::Availability::Available,
        ));
        Some(tray)
    }

    fn show(&self, state: &TrayState, mtm: MainThreadMarker) {
        if self.last.borrow().as_ref() == Some(state) {
            return;
        }
        if let Some(button) = self.item.button(mtm) {
            button.setImage(Some(&self.image));
            button.setAlphaValue(strength(state.icon));
            button.setToolTip(Some(&NSString::from_str(&state.tooltip)));
        }
        self.menu.removeAllItems();
        let mut ids = vec![];
        for entry in &swift_order(&state.menu) {
            self.add(&self.menu, entry, &mut ids, mtm);
        }
        *self.target.ivars().ids.borrow_mut() = ids;
        *self.last.borrow_mut() = Some(state.clone());
    }

    fn add(&self, menu: &NSMenu, entry: &TrayEntry, ids: &mut Vec<String>, mtm: MainThreadMarker) {
        match entry {
            TrayEntry::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
            TrayEntry::Header(text) => {
                let item = self.item_of(text, None, mtm);
                item.setEnabled(false);
                menu.addItem(&item);
            }
            TrayEntry::Item { id, label, enabled } => {
                let item = self.item_of(label, Some(sel!(chosen:)), mtm);
                item.setEnabled(*enabled);
                item.setTag(ids.len() as isize);
                ids.push(id.clone());
                // SAFETY: the target outlives the menu: the tray owns both.
                unsafe { item.setTarget(Some(&*self.target as &AnyObject)) };
                menu.addItem(&item);
            }
            TrayEntry::Submenu { label, items } => {
                let item = self.item_of(label, None, mtm);
                let sub = NSMenu::new(mtm);
                sub.setAutoenablesItems(false);
                for e in items {
                    self.add(&sub, e, ids, mtm);
                }
                item.setSubmenu(Some(&sub));
                menu.addItem(&item);
            }
        }
    }

    fn item_of(
        &self,
        title: &str,
        action: Option<Sel>,
        mtm: MainThreadMarker,
    ) -> Retained<NSMenuItem> {
        // SAFETY: a plain item with a title, an optional action and no key equivalent.
        unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                action,
                &NSString::new(),
            )
        }
    }

    /// Shows a new state: the icon strength, the tooltip and the menu. Does nothing off the main thread.
    pub fn update(&self, state: &TrayState) {
        if let Some(mtm) = MainThreadMarker::new() {
            self.show(state, mtm);
        }
    }
}

impl Drop for MacTray {
    fn drop(&mut self) {
        if MainThreadMarker::new().is_some() {
            NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_mac_08_the_menu_lists_containers_before_machines_as_the_swift_app_does() {
        let h = |t: &str| TrayEntry::Header(t.to_string());
        let item = |id: &str| TrayEntry::Item {
            id: id.into(),
            label: id.into(),
            enabled: true,
        };
        let sep = TrayEntry::Separator;
        let menu = vec![
            h("default running"),
            item("open"),
            sep.clone(),
            h("Machines"),
            item("m1"),
            sep.clone(),
            h("Containers"),
            item("c1"),
            sep.clone(),
            item("updates"),
        ];
        let want = vec![
            h("default running"),
            item("open"),
            sep.clone(),
            h("Containers"),
            item("c1"),
            sep.clone(),
            h("Machines"),
            item("m1"),
            sep.clone(),
            item("updates"),
        ];
        assert_eq!(swift_order(&menu), want);
        // No containers section (no machine runs): the menu is as it was.
        let none = vec![
            h("x"),
            sep.clone(),
            h("No machines yet"),
            sep.clone(),
            item("q"),
        ];
        assert_eq!(swift_order(&none), none);
    }

    #[test]
    fn case_mac_01_the_llama_is_whole_when_machines_run_and_faint_when_none_does() {
        assert_eq!(strength(TrayIcon::Running), 1.0);
        assert_eq!(strength(TrayIcon::Error), 1.0);
        assert!(strength(TrayIcon::Stopped) < strength(TrayIcon::Changing));
        assert!(strength(TrayIcon::Changing) < 1.0);
    }

    #[test]
    fn case_mac_02_the_llama_image_is_the_brand_kits_36_pixel_template() {
        assert_eq!(&LLAMA[1..4], b"PNG");
        let (w, h) = (
            u32::from_be_bytes(LLAMA[16..20].try_into().unwrap()),
            u32::from_be_bytes(LLAMA[20..24].try_into().unwrap()),
        );
        assert_eq!((w, h), (36, 36));
    }
}
