//! filemar's part of every popup menu (`gpui_popup_menu`'s [`MenuHost`]): the palette's colors, the menu sizes of
//! `theme::metrics`, shortcuts worded in the UI language as [`KeyboardShortcut::label`] words them, and filemar's
//! own [`Tooltip`]; and filemar's pictures as menu icons ([`mode_icon`], [`glyph_icon`]).

use super::Tooltip;
use crate::toolbar::{Glyph, glyphs};
use filemar_core::keys::KeyboardShortcut;
use filemar_ui_base::keys::{Pressed as _, keyboard};
use filemar_ui_base::theme::look::{ArrowForm, Part, State};
use filemar_ui_base::theme::{self, metrics as m, mix};
use filemar_view::registry::ModeIcon;
use gpui::{AnyView, App, BoxShadow, IntoElement as _, Keystroke, SharedString, Window, px};
use gpui_popup_menu::{MenuColors, MenuHost, MenuIcon, MenuMarks, MenuMetrics};

/// The host of filemar's popup menus.
pub(crate) struct AppMenus;

impl MenuHost for AppMenus {
    fn colors(&self, window: &Window, cx: &App) -> MenuColors {
        let p = theme::palette(theme::chosen(cx), window, cx);
        let highlight = p.surface(Part::MenuEntry, State::Hovered);
        MenuColors {
            surface: p.popup.into(),
            border: if p.look.sizes().menu.framed {
                p.surface(Part::Popup, State::Rest).border
            } else {
                mix(p.divider, p.text, 0.2)
            }
            .into(),
            divider: p.divider_on(p.popup).into(),
            divider_light: p.surface(Part::Separator, State::Rest).bevel.map(|bevel| bevel.light.into()),
            text: p.text.into(),
            secondary_text: p.text_secondary.into(),
            disabled_text: p.disabled_on(p.popup).into(),
            accent: p.accent.into(),
            highlight: highlight.solid_or(p.popup),
            highlight_border: Some(highlight.border).filter(|line| line.a > 0.0).map(Into::into),
            highlight_text: highlight.ink.map(Into::into),
            current: mix(p.popup, p.text, 0.05).into(),
            button: p.surface(Part::MenuButton, State::Rest).solid_or(p.popup),
            button_highlight: p.surface(Part::MenuButton, State::Hovered).solid_or(p.popup),
        }
    }

    fn shadows(&self, window: &Window, cx: &App) -> Option<Vec<BoxShadow>> {
        let p = theme::palette(theme::chosen(cx), window, cx);
        p.look.sizes().menu.framed.then(|| p.surface(Part::Popup, State::Rest).shadows)
    }

    fn button_shadows(&self, highlighted: bool, window: &Window, cx: &App) -> Vec<BoxShadow> {
        let p = theme::palette(theme::chosen(cx), window, cx);
        p.surface(Part::MenuButton, if highlighted { State::Hovered } else { State::Rest }).shadows
    }

    fn metrics(&self, window: &Window, cx: &App) -> MenuMetrics {
        let p = theme::palette(theme::chosen(cx), window, cx);
        let form = p.look.sizes().menu;
        MenuMetrics {
            row_height: px(m::MENU_ITEM_HEIGHT),
            min_width: px(m::MENU_MIN_WIDTH),
            indent: px(m::MENU_INDENT),
            row_margin: px(form.row_margin),
            divider_margin: px(form.divider_margin),
            radius: px(p.overlay_radius()),
            row_radius: px(p.control_radius()),
            marks: match p.look.sizes().arrows {
                ArrowForm::Lines => MenuMarks::Light,
                ArrowForm::Solid => MenuMarks::Solid,
            },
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
