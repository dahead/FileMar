//! "Use filemar as default file manager (OS-wide)": folders, drives and This PC (e.g. its desktop icon) open in
//! filemar on double-click. Only below `HKCU\Software\Classes` (no administrator rights, undone at any time); the
//! previous default verb is kept and restored. Other virtual folders (Control Panel, Recycle Bin) stay with Explorer.

use super::registry;
use std::io;
use std::path::Path;
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

const VERB: &str = "filemar";
const PREVIOUS: &str = "filemarPrevious";
/// Registry classes and the argument filemar gets for each (This PC's parsing name `::{CLSID}`, which
/// `filemar_core::launch` resolves).
fn classes() -> [(String, String); 3] {
    let this_pc = filemar_core::launch::THIS_PC_CLSID;
    [
        ("Directory".to_owned(), "\"%1\"".to_owned()),
        ("Drive".to_owned(), "\"%1\"".to_owned()),
        (format!(r"CLSID\{this_pc}"), format!("\"::{this_pc}\"")),
    ]
}

fn shell_key(class: &str) -> String {
    format!(r"Software\Classes\{class}\shell")
}

/// Enabled and pointing to `exe` (a moved program counts as off, so turning it on registers it again).
pub(super) fn is_default(exe: &Path) -> bool {
    let exe = exe.to_string_lossy().to_lowercase();
    classes().iter().all(|(class, _)| {
        let key = shell_key(class);
        let command = registry::user_string(&format!(r"{key}\{VERB}\command"), "");
        registry::user_string(&key, "").as_deref() == Some(VERB)
            && command.is_some_and(|c| c.to_lowercase().contains(&exe))
    })
}

pub(super) fn set(exe: Option<&Path>) -> io::Result<()> {
    for (class, arg) in classes() {
        let key = shell_key(&class);
        let current = registry::user_string(&key, "");
        match exe {
            Some(exe) => {
                if current.as_deref() != Some(VERB) {
                    registry::set_user_string(&key, PREVIOUS, current.as_deref().unwrap_or(""))?;
                }
                registry::set_user_string(&key, "", VERB)?;
                let verb = format!(r"{key}\{VERB}");
                registry::set_user_string(&verb, "", filemar_i18n::t("platform.open_filemar"))?;
                registry::set_user_string(&verb, "Icon", &format!("\"{}\",0", exe.display()))?;
                registry::set_user_string(&format!(r"{verb}\command"), "", &format!("\"{}\" {arg}", exe.display()))?;
            }
            None => {
                if current.as_deref() == Some(VERB) {
                    match registry::user_string(&key, PREVIOUS).filter(|p| !p.is_empty()) {
                        Some(previous) => registry::set_user_string(&key, "", &previous)?,
                        None => registry::delete_user_value(&key, "")?,
                    }
                }
                registry::delete_user_value(&key, PREVIOUS)?;
                registry::delete_user_tree(&format!(r"{key}\{VERB}"))?;
            }
        }
    }
    // SAFETY: a notification without items.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}
