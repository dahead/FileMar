//! The Appearance page's floating mode: the switch, the material and the sliders of its strengths.

use super::dialog::SettingsDialog;
use super::rows::Rows;
use super::setting_id::AppSetting;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::widgets::bounded::Bounded;
use crate::widgets::slider::{Slider, SliderEvent};
use filemar_core::settings::{
    Floating, FloatingGlow, FloatingHeight, FloatingMaterial, Parallax, Rounding, SeeThrough, Settings,
};
use filemar_i18n::{t, tf, tn};
use gpui::{AppContext as _, Context, Entity, Subscription};

/// The step between the percentages offered.
const PERCENT_STEP: i64 = 5;

fn percent(n: u32) -> String {
    tf!("format.percent", n)
}

fn pixels(n: u32) -> String {
    tn!("prefs.pixels", n)
}

/// A strength as its slider edits it: its range, the step and its wording.
macro_rules! bounded {
    ($name:ident, $step:expr, $text:expr) => {
        impl Bounded for $name {
            const MIN: i64 = $name::MIN as i64;
            const MAX: i64 = $name::MAX as i64;
            const STEP: i64 = $step;

            fn from_number(n: i64) -> Self {
                $name::new(u32::try_from(n).unwrap_or($name::MIN))
            }

            fn number(self) -> i64 {
                i64::from(self.get())
            }

            fn text(self) -> String {
                $text(self.get())
            }
        }
    };
}

bounded!(FloatingHeight, PERCENT_STEP, percent);
bounded!(FloatingGlow, PERCENT_STEP, percent);
bounded!(SeeThrough, PERCENT_STEP, percent);
bounded!(Parallax, PERCENT_STEP, percent);
bounded!(Rounding, 1, pixels);

/// A slider with what stores its value.
struct Strength<T> {
    slider: Entity<Slider<T>>,
    _stores: Subscription,
}

impl<T: Bounded> Strength<T> {
    fn new(value: T, set: fn(&mut Floating, T), cx: &mut Context<SettingsDialog>) -> Self {
        let slider = cx.new(|cx| Slider::new(value, cx));
        let stores = cx.subscribe(&slider, move |_, _, e: &SliderEvent<T>, cx| {
            if let SliderEvent::Committed(value) = *e {
                SettingsStore::update(cx, |s| set(&mut s.floating, value));
            }
        });
        Strength { slider, _stores: stores }
    }

    /// The row of the slider, at `value`.
    fn row(&self, r: &mut Rows, label: &str, help: &str, value: T, cx: &mut Context<SettingsDialog>) {
        self.slider.update(cx, |slider, cx| slider.set_value(value, cx));
        if r.visible(&[label, help, t("cmd.floating_mode")]) {
            r.setting(label, help, self.slider.clone());
        }
    }
}

/// The sliders of the mode's strengths; they save when released.
pub(crate) struct FloatingSliders {
    height: Strength<FloatingHeight>,
    glow: Strength<FloatingGlow>,
    see_through: Strength<SeeThrough>,
    parallax: Strength<Parallax>,
    rounding: Strength<Rounding>,
}

impl FloatingSliders {
    fn new(now: Floating, cx: &mut Context<SettingsDialog>) -> Self {
        FloatingSliders {
            height: Strength::new(now.height, |f, v| f.height = v, cx),
            glow: Strength::new(now.glow, |f, v| f.glow = v, cx),
            see_through: Strength::new(now.see_through, |f, v| f.see_through = v, cx),
            parallax: Strength::new(now.parallax, |f, v| f.parallax = v, cx),
            rounding: Strength::new(now.rounding, |f, v| f.rounding = v, cx),
        }
    }
}

pub(crate) fn section(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    let now = s.floating;
    r.section(t("cmd.floating_mode"));
    let command = Command::get(Cmd::FloatingMode);
    r.toggle(AppSetting::FloatingMode, command.text(), t("prefs.floating_help"), now.on, |s, v| s.floating.on = v);
    r.choice(
        AppSetting::FloatingMaterial,
        t("prefs.floating_material"),
        "",
        now.material,
        |s, v: FloatingMaterial| s.floating.material = v,
        cx,
    );
    let sliders = d.parts_mut().fields.floating.get_or_insert_with(|| FloatingSliders::new(now, cx));
    sliders.height.row(r, t("prefs.floating_height"), "", now.height, cx);
    sliders.glow.row(r, t("prefs.floating_glow"), "", now.glow, cx);
    sliders.see_through.row(
        r,
        t("prefs.floating_see_through"),
        t("prefs.floating_see_through_help"),
        now.see_through,
        cx,
    );
    sliders.parallax.row(r, t("prefs.floating_parallax"), t("prefs.floating_parallax_help"), now.parallax, cx);
    sliders.rounding.row(r, t("prefs.floating_rounding"), "", now.rounding, cx);
}
