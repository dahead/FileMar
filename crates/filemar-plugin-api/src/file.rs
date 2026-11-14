//! Requests about files in the Rust SDK (API 0.9, [`crate::abi::file`]): one type per request, each with the
//! answer it takes.
//!
//! A plugin answers a request from its method of [`crate::Plugin`] ([`crate::Answer::Now`]) or later, from any
//! thread, with the host's answer function of that request ([`crate::Answer::Later`], e.g.
//! [`crate::Host::answer_image`]). [`crate::Answer::Refused`] leaves the file to filemar.

use crate::Document;
use crate::abi::{self, FmIconRequest, FmPreviewRequest, FmPropertiesRequest, FmSaveRequest, FmThumbnailRequest};
use crate::abi::{FmStr, FmViewerRequest};

/// The icon of the file type `extension` ([`crate::Plugin::icon`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconRequest<'a> {
    pub job: u64,
    /// Id of the provider.
    pub provider: &'a str,
    /// Lowercase, without the dot.
    pub extension: &'a str,
    /// The size filemar draws at, in pixels.
    pub pixels: u32,
}

/// The thumbnail of the file `path` ([`crate::Plugin::thumbnail`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThumbnailRequest<'a> {
    pub job: u64,
    pub provider: &'a str,
    pub path: &'a str,
    /// The size filemar draws at, in pixels.
    pub pixels: u32,
}

/// The preview of the file or folder `path` ([`crate::Plugin::preview`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewRequest<'a> {
    pub job: u64,
    pub provider: &'a str,
    pub path: &'a str,
}

/// The rows of the provider's Properties section for the item `path` ([`crate::Plugin::properties`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertiesRequest<'a> {
    pub job: u64,
    pub provider: &'a str,
    /// The item on the shown page.
    pub path: &'a str,
    /// Every item the dialog shows, `path` among them.
    pub paths: Vec<&'a str>,
}

/// What the tab of the file `path` shows ([`crate::Plugin::viewer`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewerRequest<'a> {
    pub job: u64,
    pub provider: &'a str,
    pub path: &'a str,
    /// The tab shows the file already and the user reloads it; false: the tab opens.
    pub refresh: bool,
}

/// Writes `text`, edited in the tab of the file `path`, to that file ([`crate::Plugin::save`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRequest<'a> {
    pub job: u64,
    pub provider: &'a str,
    pub path: &'a str,
    pub text: &'a str,
}

/// An image: an icon, a thumbnail or a preview ([`crate::Host::answer_image`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Image {
    /// 1 to [`abi::IMAGE_MAX_SIZE`].
    pub width: u32,
    pub height: u32,
    /// Straight RGBA, `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// The text of a file for its tab ([`crate::Host::answer_text`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Text {
    /// At most [`abi::TEXT_MAX_BYTES`].
    pub text: String,
    /// The user may switch the text to editing and save it ([`crate::Plugin::save`]).
    pub editable: bool,
    /// Shown in the tab's bar (e.g. `"UTF-8"`).
    pub caption: String,
}

/// What [`crate::Plugin::preview`] answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    Image(Image),
    /// A document; `caption` is shown under the item's name (e.g. `"12 pages"`).
    Document {
        document: Document,
        caption: String,
    },
}

/// What [`crate::Plugin::viewer`] answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TabContent {
    Text(Text),
    /// A read-only document; `caption` is shown in the tab's bar.
    Document {
        document: Document,
        caption: String,
    },
}

/// # Safety
/// `raw` must be null or point to a request of the type, everything it points to readable for the call.
unsafe fn read<T: abi::Growable>(raw: *const T) -> Option<T> {
    // SAFETY: forwarded.
    unsafe { abi::read_struct(raw) }
}

/// # Safety
/// `s` must be valid for `'a`.
unsafe fn text<'a>(s: FmStr) -> Option<&'a str> {
    // SAFETY: forwarded.
    unsafe { s.as_str() }.ok()
}

impl<'a> IconRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose strings live for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmIconRequest) -> Option<IconRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(IconRequest {
                job: r.job,
                provider: text(r.provider)?,
                extension: text(r.extension)?,
                pixels: r.pixels,
            })
        }
    }
}

impl<'a> ThumbnailRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose strings live for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmThumbnailRequest) -> Option<ThumbnailRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(ThumbnailRequest { job: r.job, provider: text(r.provider)?, path: text(r.path)?, pixels: r.pixels })
        }
    }
}

impl<'a> PreviewRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose strings live for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmPreviewRequest) -> Option<PreviewRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(PreviewRequest { job: r.job, provider: text(r.provider)?, path: text(r.path)? })
        }
    }
}

impl<'a> PropertiesRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose strings live for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmPropertiesRequest) -> Option<PropertiesRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            let paths = r.paths.as_slice().iter().filter_map(|&p| text(p)).collect();
            Some(PropertiesRequest { job: r.job, provider: text(r.provider)?, path: text(r.path)?, paths })
        }
    }
}

impl<'a> ViewerRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose strings live for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmViewerRequest) -> Option<ViewerRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(ViewerRequest {
                job: r.job,
                provider: text(r.provider)?,
                path: text(r.path)?,
                refresh: r.refresh != 0,
            })
        }
    }
}

impl<'a> SaveRequest<'a> {
    /// # Safety
    /// `raw` must be null or point to a valid request whose strings live for `'a`.
    pub(crate) unsafe fn from_abi(raw: *const FmSaveRequest) -> Option<SaveRequest<'a>> {
        // SAFETY: forwarded.
        unsafe {
            let r = read(raw)?;
            Some(SaveRequest { job: r.job, provider: text(r.provider)?, path: text(r.path)?, text: text(r.text)? })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::FmStrList;

    #[test]
    fn a_properties_request_carries_its_item_and_every_item_of_the_dialog() {
        let paths = [FmStr::new("/a/x.md"), FmStr::new("/a/y.md")];
        let raw = FmPropertiesRequest {
            size: size_of::<FmPropertiesRequest>(),
            job: 9,
            provider: FmStr::new("facts"),
            path: FmStr::new("/a/y.md"),
            paths: FmStrList::new(&paths),
        };
        // SAFETY: `raw` and what it points to live for the test.
        let request = unsafe { PropertiesRequest::from_abi(&raw) }.unwrap();
        assert_eq!((request.job, request.provider, request.path), (9, "facts", "/a/y.md"));
        assert_eq!(request.paths, ["/a/x.md", "/a/y.md"]);
        // SAFETY: a null pointer.
        assert!(unsafe { PropertiesRequest::from_abi(std::ptr::null()) }.is_none());
    }

    #[test]
    fn a_save_request_carries_its_text_and_a_viewer_request_its_reason() {
        let raw = FmSaveRequest {
            size: size_of::<FmSaveRequest>(),
            job: 4,
            provider: FmStr::new("text"),
            path: FmStr::new("/a.txt"),
            text: FmStr::new("new"),
        };
        // SAFETY: as above.
        let request = unsafe { SaveRequest::from_abi(&raw) }.unwrap();
        assert_eq!((request.job, request.provider, request.path, request.text), (4, "text", "/a.txt", "new"));
        let raw = FmViewerRequest {
            size: size_of::<FmViewerRequest>(),
            job: 5,
            provider: FmStr::new("text"),
            path: FmStr::new("/a.txt"),
            refresh: 1,
        };
        // SAFETY: as above.
        assert!(unsafe { ViewerRequest::from_abi(&raw) }.unwrap().refresh);
    }
}
