//! API 0.9's surfaces: registering what a plugin shows itself – a view, a page of the preview pane or a pane of the
//! navigation pane, holding nodes, controls or a canvas – and keeping the controls of a widget surface up to date.

use super::form::has_value;
use super::{HostContext, context, id, optional_id, read, status, text};
use crate::protocol::{Action, Contribution, FormField, Surface, SurfaceContent};
use filemar_core::secret::Secret;
use filemar_plugin_api::abi::{
    CANVAS_FLAGS_ALL, CANVAS_HOVER, CONTROL_CHOICE, FmCanvasContent, FmNodeContent, FmStatus, FmStr, FmSurface,
    FmWidgetContent, NODES_LIST, NODES_TREE, SURFACE_CANVAS, SURFACE_CONTROLS_MAX, SURFACE_NAVIGATION_PANE,
    SURFACE_NODES, SURFACE_TARGETS_ALL, SURFACE_VIEW, SURFACE_WIDGETS,
};
use std::ffi::c_void;

/// Reads what a surface holds: the node's path with an existing profile, or the controls.
///
/// # Safety
/// `details` must point to the struct of `content`, valid for the call with everything it points to.
unsafe fn content(ctx: &HostContext, content: u32, details: *const c_void) -> Result<SurfaceContent, FmStatus> {
    // SAFETY: forwarded; `read` refuses null and checks `size`.
    unsafe {
        match content {
            SURFACE_NODES => {
                let n = read(details.cast::<FmNodeContent>())?;
                if !matches!(n.layout, NODES_LIST | NODES_TREE) {
                    return Err(FmStatus::INVALID_ARGUMENT);
                }
                let (root, chain) = super::node::address(ctx, &raw const n.node)?;
                let profile = optional_id(n.profile)?;
                if !profile.is_empty() && !matches!(ctx.registry().get(profile), Some(Contribution::Profile(_))) {
                    return Err(FmStatus::NOT_FOUND);
                }
                let chain: Vec<&str> = chain.iter().map(String::as_str).collect();
                Ok(SurfaceContent::Nodes {
                    node: filemar_core::chain::path(&ctx.id, &root, &chain),
                    profile: profile.to_owned(),
                    tree: n.layout == NODES_TREE,
                })
            }
            SURFACE_WIDGETS => {
                let w = read(details.cast::<FmWidgetContent>())?;
                if w.control_count > SURFACE_CONTROLS_MAX {
                    return Err(FmStatus::INVALID_ARGUMENT);
                }
                // A kind or flag this version does not know is an argument it cannot take here.
                let controls = super::form::read_controls(w.controls, w.control_count, true)
                    .map_err(|e| if e == FmStatus::UNSUPPORTED { FmStatus::INVALID_ARGUMENT } else { e })?;
                Ok(SurfaceContent::Widgets(controls))
            }
            SURFACE_CANVAS => {
                let c = read(details.cast::<FmCanvasContent>())?;
                if c.flags & !CANVAS_FLAGS_ALL != 0 {
                    return Err(FmStatus::INVALID_ARGUMENT);
                }
                Ok(SurfaceContent::Canvas { hover: c.flags & CANVAS_HOVER != 0 })
            }
            _ => Err(FmStatus::INVALID_ARGUMENT),
        }
    }
}

pub(super) unsafe extern "C" fn register_surface(host: *mut c_void, surface: *const FmSurface) -> FmStatus {
    // SAFETY: our pointer and a struct valid for the call (ABI contract); `size` is checked by `read`.
    status(unsafe {
        (|| {
            let (ctx, s) = (context(host), read(surface)?);
            // Its events come as structs of 0.9.
            if ctx.api_minor < 9 {
                return Err(FmStatus::UNSUPPORTED);
            }
            if !(SURFACE_VIEW..=SURFACE_NAVIGATION_PANE).contains(&s.place)
                || s.targets == 0
                || s.targets & !SURFACE_TARGETS_ALL != 0
            {
                return Err(FmStatus::INVALID_ARGUMENT);
            }
            let icon = optional_id(s.icon)?;
            if !icon.is_empty() && !ctx.registry().is_icon(icon) {
                return Err(FmStatus::NOT_FOUND);
            }
            let surface = Surface {
                id: id(s.id)?.to_owned(),
                title: text(s.title)?.to_owned(),
                icon: icon.to_owned(),
                place: s.place,
                targets: s.targets,
                content: content(ctx, s.content, s.details)?,
            };
            super::canvas::forget_images(ctx, &surface.id);
            ctx.register_or_replace(Contribution::Surface(surface), |c| matches!(c, Contribution::Surface(_)))
        })()
    })
}

/// The ids of a widget surface's control: `NOT_FOUND` when the plugin has no widget surface `surface` with a
/// control `control`; `INVALID_ARGUMENT` when `check` refuses the control (no value, or a value it cannot take).
///
/// # Safety
/// The strings must be valid for the call.
unsafe fn control(
    ctx: &HostContext,
    surface: FmStr,
    control: FmStr,
    check: impl FnOnce(&FormField) -> bool,
) -> Result<(String, String), FmStatus> {
    // SAFETY: forwarded.
    let (surface, control) = unsafe { (id(surface)?, id(control)?) };
    let registry = ctx.registry();
    let Some(Contribution::Surface(Surface { content: SurfaceContent::Widgets(controls), .. })) = registry.get(surface)
    else {
        return Err(FmStatus::NOT_FOUND);
    };
    let field = controls.iter().find(|c| !c.id.is_empty() && c.id == control).ok_or(FmStatus::NOT_FOUND)?;
    if !check(field) {
        return Err(FmStatus::INVALID_ARGUMENT);
    }
    Ok((surface.to_owned(), control.to_owned()))
}

pub(super) unsafe extern "C" fn surface_set_value(
    host: *mut c_void,
    surface: FmStr,
    control: FmStr,
    value: FmStr,
) -> FmStatus {
    // SAFETY: our pointer and borrowed strings (ABI contract).
    status(unsafe {
        (|| {
            let (ctx, value) = (context(host), text(value)?);
            // A drop-down takes only a value it offers.
            let fits = |c: &FormField| {
                has_value(c.kind) && (c.kind != CONTROL_CHOICE || c.choices.iter().any(|(v, _)| v == value))
            };
            let (surface, control) = self::control(ctx, surface, control, fits)?;
            ctx.act(Action::SurfaceValue { surface, control, value: Secret::from(value) });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn surface_set_enabled(
    host: *mut c_void,
    surface: FmStr,
    control: FmStr,
    enabled: u32,
) -> FmStatus {
    // SAFETY: as `surface_set_value`.
    status(unsafe {
        (|| {
            let ctx = context(host);
            let (surface, control) = self::control(ctx, surface, control, |_| true)?;
            ctx.act(Action::SurfaceEnabled { surface, control, enabled: enabled != 0 });
            Ok(())
        })()
    })
}

pub(super) unsafe extern "C" fn surface_set_error(
    host: *mut c_void,
    surface: FmStr,
    control: FmStr,
    error: FmStr,
) -> FmStatus {
    // SAFETY: as `surface_set_value`.
    status(unsafe {
        (|| {
            let (ctx, error) = (context(host), text(error)?);
            let (surface, control) = self::control(ctx, surface, control, |c| has_value(c.kind))?;
            ctx.act(Action::SurfaceError { surface, control, text: error.to_owned() });
            Ok(())
        })()
    })
}
