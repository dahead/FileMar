//! filemar's part of every popup menu (`gpui_popup_menu`'s [`MenuHost`]): the palette's colors, the menu sizes of
//! `theme::metrics`, shortcuts worded in the UI language as [`KeyboardShortcut::label`] words them, and filemar's
//! own [`Tooltip`]; and filemar's pictures as menu icons ([`mode_icon`], [`glyph_icon`]).

use super::Tooltip;
use crate::toolbar::{Glyph, glyphs};
use filemar_core::keys::KeyboardShortcut;
use filemar_ui_base::keys::{Pressed as _, keyboard};
use filemar_ui_base::surface::{Ground, Pick, Role, State};
use filemar_ui_base::theme::{self, metrics as m, mix};
use filemar_view::registry::ModeIcon;
use gpui::{AnyView, App, IntoElement as _, Keystroke, SharedString, Window, px};
use gpui_popup_menu::{MenuColors, MenuHost, MenuIcon, MenuMetrics};

/// The host of filemar's popup menus.
pub(crate) struct AppMenus;

impl MenuHost for AppMenus {
    fn colors(&self, window: &Window, cx: &App) -> MenuColors {
        let p = theme::palette(theme::chosen(cx), window, cx);
        let menu = p.surface(Role::Menu, State::Rest);
        let row = p.surface(Role::Row(Ground::Popup, Pick::Marked), State::Rest);
        MenuColors {
            surface: menu.color_on(p.popup).into(),
            border: menu.edge().unwrap_or(p.divider).into(),
            divider: p.divider.into(),
            text: p.text.into(),
            secondary_text: p.text_secondary.into(),
            disabled_text: p.text_tertiary.into(),
            accent: p.accent.into(),
            highlight: row.color_on(p.popup).into(),
            current: mix(p.popup, p.text, 0.05).into(),
            button: mix(p.popup, p.text, 0.08).into(),
            button_highlight: mix(p.popup, p.text, 0.2).into(),
        }
    }

    fn metrics(&self) -> MenuMetrics {
        MenuMetrics {
            row_height: px(m::MENU_ITEM_HEIGHT),
            min_width: px(m::MENU_MIN_WIDTH),
            indent: px(m::MENU_INDENT),
            radius: px(m::RADIUS_OVERLAY as f32),
            row_radius: px(m::RADIUS_CONTROL as f32),
            icon_size: px(m::MENU_ICON_SIZE),
            text_size: px(m::FONT_BODY),
            small_text_size: px(m::FONT_SMALL),
            hover_delay: m::MENU_HOVER_DELAY,
        }
    }

    /// A keystroke filemar never binds (one with the Windows key) keeps GPUI's wording.
    fn shortcut(&self, keystroke: &Keystroke, cx: &App) -> SharedString {
        match KeyboardShortcut::of(keystroke) {
            Some(shortcut) => shortcut.label(keyboard()).into(),
            None => keystroke.display(cx.platform_info().os).to_string().into(),
        }
    }

    fn tooltip(&self, text: SharedString, window: &mut Window, cx: &mut App) -> AnyView {
        Tooltip::text(text)(window, cx)
    }
}

/// A view mode's line art, the one the View button shows while the mode is the list's.
pub(crate) fn mode_icon(icon: ModeIcon) -> MenuIcon {
    MenuIcon::new(move |color| {
        filemar_ui_base::pen::icon(m::MENU_ICON_SIZE, color, move |pen| icon.paint(pen)).into_any_element()
    })
}

/// A toolbar glyph, as a row of choices shows the most used commands.
pub(crate) fn glyph_icon(glyph: Glyph) -> MenuIcon {
    MenuIcon::new(move |color| glyphs::icon(glyph, color, false).into_any_element())
}
