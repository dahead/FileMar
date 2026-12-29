//! About page: the program's logo, name, version, build number, platform and renderer, and where the running copy of
//! the program lies, with a button that opens its folder.

use super::rows::Rows;
use crate::action_error::Action;
use crate::program_version::ProgramVersion;
use crate::widgets::button;
use crate::widgets::controls::heading;
use filemar_i18n::t;
use filemar_ui_base::theme::metrics as m;
use gpui::{
    FontWeight, Image, ImageFormat, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, img, px,
};
use std::sync::{Arc, LazyLock};

/// The program icon at 256 px (the Mahr on its folder), shown large at the top of the page.
const LOGO_PNG: &[u8] = include_bytes!("../../../../assets/linux/filemar.png");

/// Edge length of the logo on the page.
const LOGO_SIZE: f32 = 112.0;

/// The logo as a GPUI image, made once: the image is identified by a hash of its bytes, which would otherwise be worked
/// out again in every frame the page is drawn. Owned by this page, never changed.
static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::PNG, LOGO_PNG.to_vec())));

pub(super) fn rows(r: &mut Rows, renderer: &str) {
    let p = r.p();
    let name = filemar_core::APP_NAME;
    let ProgramVersion { release: version, build } = ProgramVersion::RUNNING;
    if r.visible(&[name, version, t("prefs.fast_lightweight_file_manager")]) {
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M))
                .pb(px(m::SETTINGS_SPACE_M))
                .child(img(LOGO.clone()).flex_none().size(px(LOGO_SIZE)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(heading(name, m::FONT_HEADING + 6.0, p))
                        .child(div().text_color(p.text_secondary).child(t("prefs.fast_lightweight_file_manager"))),
                ),
        );
    }
    let platform = filemar_platform::current();
    r.section(t("prefs.version"));
    fact(r, t("prefs.version"), version);
    if let Some(build) = build {
        fact(r, t("prefs.build"), build.as_str());
    }
    fact(r, t("prefs.platform"), platform.name());
    fact(r, t("prefs.renderer"), renderer);
    program_rows(r);
}

/// Where the copy of the program that runs lies, with a button that opens its folder: the copy the system starts for
/// folders or at login may be another one than the one the user put somewhere.
fn program_rows(r: &mut Rows) {
    let Ok(program) = std::env::current_exe() else { return };
    let Some(folder) = program.parent().map(filemar_fs::path::LocalPath::from_system) else { return };
    let p = r.p();
    r.section(t("prefs.program_file"));
    let shown = program.to_string_lossy().into_owned();
    let label = t("prefs.open_program_folder");
    if r.visible(&[label, &shown]) {
        let open = button("open-program-folder", label, p).on_click(move |_, _, _| {
            let (platform, folder) = (filemar_platform::current(), folder.clone());
            // Opening may start another program: keep it off the UI thread.
            filemar_ui_base::worker::spawn("open-program-folder", move || {
                if let Err(e) = platform.launcher().open(&folder, None) {
                    filemar_ui_base::notice::failure(Action::Open(folder.into_path_buf()).failed(e));
                }
            });
        });
        r.setting(&shown, "", open);
    }
}

/// A label with its value on the right.
fn fact(r: &mut Rows, label: &str, value: &str) {
    if r.visible(&[label, value]) {
        // Half of the row each, so a long value (the renderer) wraps instead of squeezing the label.
        let value = div().flex_1().min_w_0().text_right().font_weight(FontWeight::SEMIBOLD).child(value.to_owned());
        r.setting(label, "", value);
    }
}
