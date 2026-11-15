//! API 0.9's menus of the plugin's own and what a profile offers around a level: the parent menu every menu entry
//! may name, `register_menu`, `register_dropdown_item`, and the commands, takeovers and items of a profile.

use super::{HostContext, context, id, optional_id, read, status, text};
use crate::protocol::kinds::MENU_BACKGROUND;
use crate::protocol::{Contribution, MENU_DROPDOWN, Menu, Offers, Takeover};
use crate::runtime::nodes;
use filemar_plugin_api::abi::{
    self, FmMenu, FmMenuEntry, FmProfile, FmStatus, FmStr, FmStrList, MENU_DEPTH_MAX, PROFILE_ITEMS_MAX, SURFACE_ROOTS,
    TAKEOVERS_MAX,
};
use std::ffi::c_void;

/// The id of the plugin's menu `parent` names (empty: none); `NOT_FOUND` when no such menu is registered.
///
/// # Safety
/// The string must be valid for the call.
pub(super) unsafe fn parent(ctx: &HostContext, parent: FmStr) -> Result<String, FmStatus> {
    // SAFETY: forwarded.
    let parent = unsafe { optional_id(parent)? };
    if !parent.is_empty() && !is_menu(ctx, parent) {
        return Err(FmStatus::NOT_FOUND);
    }
    Ok(parent.to_owned())
}

fn is_menu(ctx: &HostContext, id: &str) -> bool {
    matches!(ctx.registry().get(id), Some(Contribution::Menu(_)))
}

/// How many menus deep `parent` lies (1: a menu without a parent), or `None` when the walk from it reaches `id`
/// (a loop).
fn depth(ctx: &HostContext, id: &str, parent: &str) -> Option<usize> {
    let registry = ctx.registry();
    let mut at = parent.to_owned();
    let mut depth = 0;
    while !at.is_empty() {
        if at == id || depth > MENU_DEPTH_MAX {
            return None;
        }
        depth += 1;
        at = match registry.get(&at) {
            Some(Contribution::Menu(m)) => m.parent.clone(),
            _ => String::new(),
        };
    }
    Some(depth)
}

pub(super) unsafe extern "C" fn register_menu(host: *mut c_void, menu: *const FmMenu) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, m) = (context(host), read(menu)?);
            let menu_id = id(m.id)?;
            let parent = parent(ctx, m.parent)?;
            // The menu itself counts too: its entries lie one deeper than its parent.
            if depth(ctx, menu_id, &parent).is_none_or(|d| d + 1 > MENU_DEPTH_MAX) {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let menu = Menu { id: menu_id.to_owned(), title: text(m.title)?.to_owned(), parent };
            ctx.register_or_replace(Contribution::Menu(menu), |c| matches!(c, Contribution::Menu(_)))
        })()
    })
}

pub(super) unsafe extern "C" fn register_dropdown_item(host: *mut c_void, item: *const FmMenuEntry) -> FmStatus {
    // SAFETY: as `register_menu`.
    status(unsafe {
        (|| {
            let (ctx, e) = (context(host), read(item)?);
            if optional_id(e.parent)?.is_empty() {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            super::per_place::plain_entry(ctx, &e, MENU_DROPDOWN)
        })()
    })
}

/// What the profile `p` offers around its levels; `NOT_FOUND` when one of its takeovers runs no command of the
/// plugin or one of its items is not registered as an item of its kind (a surface: one for the plugin's roots).
///
/// # Safety
/// The lists and the takeovers must be valid for the call.
pub(super) unsafe fn offers(ctx: &HostContext, p: &FmProfile) -> Result<Offers, FmStatus> {
    let list = |l: FmStrList| {
        // SAFETY: forwarded.
        unsafe { nodes::texts(l, PROFILE_ITEMS_MAX) }.map_err(|_| FmStatus::INVALID_ARGUMENT)
    };
    let (commands, buttons) = (list(p.commands)?, list(p.buttons)?);
    let (menu_bar_items, background_items) = (list(p.menu_bar_items)?, list(p.background_items)?);
    let (status_items, surfaces) = (list(p.status_items)?, list(p.surfaces)?);
    if p.takeover_count > TAKEOVERS_MAX {
        return Err(FmStatus::INVALID_ARGUMENT);
    }
    // SAFETY: forwarded; the elements are walked by their size.
    let raw = unsafe { abi::elements(p.takeovers, p.takeover_count) }.ok_or(FmStatus::INVALID_ARGUMENT)?;
    let mut takeovers = Vec::with_capacity(raw.len());
    for t in raw {
        // SAFETY: forwarded.
        let (command, run, title) = unsafe { (text(t.command)?, id(t.run)?, text(t.title)?) };
        if command.is_empty() {
            return Err(FmStatus::INVALID_ARGUMENT);
        }
        let (command, run, title) = (command.to_owned(), run.to_owned(), title.to_owned());
        takeovers.push(Takeover { command, run, title });
    }
    {
        let registry = ctx.registry();
        let all =
            |ids: &[String], kind: fn(&Contribution) -> bool| ids.iter().all(|i| registry.get(i).is_some_and(kind));
        let ok = takeovers.iter().all(|t| registry.is_command(&t.run))
            && all(&buttons, |c| matches!(c, Contribution::Button(b) if b.toolbar.is_empty()))
            && all(&menu_bar_items, |c| matches!(c, Contribution::MenuBarItem { .. }))
            && all(
                &background_items,
                |c| matches!(c, Contribution::MenuItem { targets, .. } if *targets == MENU_BACKGROUND),
            )
            && all(&status_items, |c| matches!(c, Contribution::StatusItem(_)))
            && all(&surfaces, |c| matches!(c, Contribution::Surface(s) if s.targets & SURFACE_ROOTS != 0));
        if !ok {
            return Err(FmStatus::NOT_FOUND);
        }
    }
    Ok(Offers { commands, takeovers, buttons, menu_bar_items, background_items, status_items, surfaces })
}
