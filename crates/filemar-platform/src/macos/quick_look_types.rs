//! The file types Quick Look shows on this Mac: those its generators and the preview extensions of the installed
//! applications name in their property lists. macOS has no call that answers for one file.

use super::icons::content_type;
use super::plist::Plist;
use crate::unix::bounded_child::output_within;
use filemar_fs::listing::Ext;
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::NSString;
use objc2_uniform_type_identifiers::UTType;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

/// Where the system and older programs keep generators.
const GENERATOR_FOLDERS: [&str; 2] = ["/System/Library/QuickLook", "/Library/QuickLook"];
const GENERATOR: &str = "qlgenerator";
/// The tool that knows the installed extensions.
const PLUGINKIT: &str = "/usr/bin/pluginkit";
/// The kind of extension that shows previews.
const PREVIEW_EXTENSION: &str = "com.apple.quicklook.preview";
/// What the tool puts before an extension the user switched off, and before one a newer copy replaces.
const UNUSED_MARKS: [char; 2] = ['-', '='];
/// How long the tool may take, and the most it may write.
const LIST_TIME: Duration = Duration::from_secs(5);
const LIST_BYTES: usize = 1 << 20;
/// The property list of a generator or an extension.
const INFO: &str = "Contents/Info.plist";
/// Types filemar shows as text itself, with colors, search and zoom.
const TEXT_TYPES: [&str; 3] = ["public.plain-text", "public.xml", "public.json"];

/// The types Quick Look shows, and those of them left to filemar.
struct ShownTypes {
    shown: Vec<Retained<UTType>>,
    text: Vec<Retained<UTType>>,
}

/// Whether Quick Look shows the file at `path` better than filemar does. Runs a program the first time: call it from
/// a worker.
pub(super) fn shows(path: &Path) -> bool {
    // Read once: which types there are changes only when an application is installed.
    static TYPES: OnceLock<ShownTypes> = OnceLock::new();
    let Some(ext) = Ext::of_path(path) else { return false };
    autoreleasepool(|_| TYPES.get_or_init(ShownTypes::installed).has(&content_type(Some(&ext))))
}

impl ShownTypes {
    fn installed() -> ShownTypes {
        let generators = generators().into_iter().flat_map(|bundle| generator_types(&bundle));
        let extensions = extensions().into_iter().flat_map(|bundle| extension_types(&bundle));
        ShownTypes {
            shown: generators.chain(extensions).filter_map(|name| named(&name)).collect(),
            text: TEXT_TYPES.into_iter().filter_map(named).collect(),
        }
    }

    fn has(&self, ty: &UTType) -> bool {
        let is_one_of = |types: &[Retained<UTType>]| types.iter().any(|known| ty.conformsToType(known));
        is_one_of(&self.shown) && !is_one_of(&self.text)
    }
}

/// The type called `name`; `None` when no program on this Mac declares it.
fn named(name: &str) -> Option<Retained<UTType>> {
    UTType::typeWithIdentifier(&NSString::from_str(name))
}

fn generators() -> Vec<PathBuf> {
    let folders = GENERATOR_FOLDERS.iter().filter_map(|folder| std::fs::read_dir(folder).ok());
    let entries = folders.flatten().filter_map(|entry| Some(entry.ok()?.path()));
    entries.filter(|path| path.extension().is_some_and(|ext| ext == GENERATOR)).collect()
}

/// The preview extensions in use; none when the tool fails.
fn extensions() -> Vec<PathBuf> {
    let mut command = Command::new(PLUGINKIT);
    command.args(["-m", "-v", "-p", PREVIEW_EXTENSION]);
    let listed = output_within(command, LIST_TIME, LIST_BYTES).ok().flatten().unwrap_or_default();
    String::from_utf8_lossy(&listed).lines().filter_map(extension_path).collect()
}

/// The folder a line of the tool's list names after its last tab; `None` for an extension not in use and for the
/// count at the end.
fn extension_path(line: &str) -> Option<PathBuf> {
    let (facts, path) = line.rsplit_once('\t')?;
    (!facts.starts_with(UNUSED_MARKS)).then(|| PathBuf::from(path))
}

fn info(bundle: &Path) -> Option<Plist> {
    Plist::parse(&std::fs::read(bundle.join(INFO)).ok()?)
}

fn generator_types(bundle: &Path) -> Vec<String> {
    let Some(info) = info(bundle) else { return Vec::new() };
    let documents = info.get("CFBundleDocumentTypes").map(Plist::items).unwrap_or_default();
    documents.iter().filter_map(|document| document.get("LSItemContentTypes")).flat_map(names).collect()
}

fn extension_types(bundle: &Path) -> Vec<String> {
    let types = info(bundle).and_then(|info| {
        let attributes = info.get("NSExtension")?.get("NSExtensionAttributes")?;
        Some(names(attributes.get("QLSupportedContentTypes")?).collect())
    });
    types.unwrap_or_default()
}

/// The texts in `list`.
fn names(list: &Plist) -> impl Iterator<Item = String> + use<'_> {
    list.items().iter().filter_map(|name| Some(name.text()?.to_owned()))
}
