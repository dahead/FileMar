//! Structs that grow: every struct passed by pointer and every array element (API 0.6) starts with its `size`, the
//! `size_of` of the side that wrote it. A writer built for a later version hands over larger structs (the fields
//! this version knows come first, the rest is skipped); a writer built for an older version – down to
//! [`super::API_MINOR_MIN`] – hands over smaller ones, and the fields it does not know read as zero. An array is
//! walked by its elements' `size`, not by the reader's own `size_of`.

use super::*;
use std::mem::MaybeUninit;

/// A struct of the ABI that starts with its `size` and may grow at its end.
///
/// # Safety
/// The type is `#[repr(C)]` and starts with `size: usize`. Every field past [`Growable::MIN_SIZE`] is valid when
/// all its bytes are zero (integers, raw pointers, [`FmStr`], [`FmStrList`], `Option` of a function pointer, …),
/// and zero means what the struct meant before the field existed.
pub unsafe trait Growable: Copy {
    /// The struct's size in API `API_MAJOR.API_MINOR_MIN`, the oldest version the host runs: smaller ones are
    /// refused. A field added later raises `size_of` but not this: set it to `offset_of!` the first new field.
    const MIN_SIZE: usize = size_of::<Self>();
}

/// Copies a struct written with `size` bytes: `None` when that is less than [`Growable::MIN_SIZE`]; the fields past
/// `size` are zero.
///
/// # Safety
/// `ptr` must point to `min(size, size_of::<T>())` readable bytes that hold the struct's first fields.
pub unsafe fn read_sized<T: Growable>(ptr: *const T, size: usize) -> Option<T> {
    // SAFETY: forwarded; the size is checked.
    (size >= T::MIN_SIZE).then(|| unsafe { copy_sized(ptr, size) })
}

/// Copies a struct passed by pointer, sized by its leading `size`: `None` for a null pointer or one smaller than
/// [`Growable::MIN_SIZE`]; the fields past its `size` are zero.
///
/// # Safety
/// `ptr` must be null or point to `size` readable bytes (at most `size_of::<T>()` of them are read) that start with
/// a `usize` size.
pub unsafe fn read_struct<T: Growable>(ptr: *const T) -> Option<T> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the caller guarantees a leading `usize` and `size` readable bytes.
    unsafe { read_sized(ptr, ptr.cast::<usize>().read_unaligned()) }
}

/// # Safety
/// As [`read_sized`], and `size >= T::MIN_SIZE`.
unsafe fn copy_sized<T: Growable>(ptr: *const T, size: usize) -> T {
    if size >= size_of::<T>() {
        // SAFETY: a whole `T` is readable (caller).
        return unsafe { ptr.read_unaligned() };
    }
    let mut out = MaybeUninit::<T>::zeroed();
    // SAFETY: `size` readable bytes (caller) go into the larger `T`; the bytes past them stay zero, which is valid
    // for the fields past `MIN_SIZE` (`Growable`'s contract).
    unsafe {
        std::ptr::copy_nonoverlapping(ptr.cast::<u8>(), out.as_mut_ptr().cast::<u8>(), size);
        out.assume_init()
    }
}

/// The elements of an array whose elements start with their `size`, copied one by one; `None` when the elements
/// are smaller than [`Growable::MIN_SIZE`]. The fields past an element's `size` are zero.
///
/// # Safety
/// `ptr` must be null or point to `count` elements that all have the `size` of the first, readable while the
/// iterator is used.
pub unsafe fn elements<'a, T: Growable + 'a>(
    ptr: *const T,
    count: usize,
) -> Option<impl ExactSizeIterator<Item = T> + 'a> {
    let (base, stride) = if ptr.is_null() || count == 0 {
        (std::ptr::null(), 0)
    } else {
        // SAFETY: the caller guarantees a readable first element, which starts with a `usize`.
        let stride = unsafe { ptr.cast::<usize>().read_unaligned() };
        if stride < T::MIN_SIZE {
            return None;
        }
        (ptr.cast::<u8>(), stride)
    };
    let count = if base.is_null() { 0 } else { count };
    // SAFETY: element `i` starts `i * stride` bytes after the first and holds `stride >= MIN_SIZE` bytes (checked).
    Some((0..count).map(move |i| unsafe { copy_sized(base.add(i * stride).cast::<T>(), stride) }))
}

macro_rules! growable {
    ($($t:ty),* $(,)?) => {
        // SAFETY: all `#[repr(C)]`, starting with `size: usize`; none has grown since `API_MINOR_MIN`.
        $(unsafe impl Growable for $t {})*
    };
}

/// Structs that grew after `API_MINOR_MIN` (0.8): their size in 0.8 is the offset of their first new field.
macro_rules! grown {
    ($($t:ty => $first_new:ident),* $(,)?) => {
        // SAFETY: `#[repr(C)]`, starting with `size: usize`; the fields from `$first_new` on are pointers, integers,
        // floats and `FmStr` / `FmStrList` (all valid as zero), and zero means what the struct meant in 0.8.
        $(unsafe impl Growable for $t {
            const MIN_SIZE: usize = std::mem::offset_of!($t, $first_new);
        })*
    };
}

grown!(
    FmPluginApi => children,
    FmIcon => dark,
    FmDocLine => image,
    FmButton => menu,
    FmMenuBarItem => parent,
);

growable!(
    FmAppEvent,
    FmCanvasButtonEvent,
    FmCanvasClip,
    FmCanvasColor,
    FmCanvasContent,
    FmCanvasFocusEvent,
    FmCanvasHit,
    FmCanvasIcon,
    FmCanvasImage,
    FmCanvasItem,
    FmCanvasKeyEvent,
    FmCanvasLine,
    FmCanvasMotionEvent,
    FmCanvasMoveEvent,
    FmCanvasOpacity,
    FmCanvasPolygon,
    FmCanvasRect,
    FmCanvasSizeEvent,
    FmCanvasText,
    FmCanvasTransform,
    FmCanvasVisibilityEvent,
    FmCanvasWheelEvent,
    FmDisplayList,
    FmCompress,
    FmCopyAs,
    FmCreate,
    FmDialogChangedEvent,
    FmDriveMenuItem,
    FmFileMenuItem,
    FmFileTypes,
    FmMenuEntry,
    FmNodeMenuItem,
    FmNodeSection,
    FmNodeContent,
    FmSurface,
    FmSurfaceButtonEvent,
    FmSurfaceChangedEvent,
    FmSurfaceHiddenEvent,
    FmSurfaceSelectionEvent,
    FmSurfaceShownEvent,
    FmWidgetContent,
    FmPreviewProvider,
    FmPropertiesProvider,
    FmDialogEvent,
    FmExtract,
    FmFolderEvent,
    FmItemMark,
    FmItemValue,
    FmJobEndedEvent,
    FmJobEvent,
    FmJobProgressEvent,
    FmJobStart,
    FmLanguageEvent,
    FmLink,
    FmNodeReleasedEvent,
    FmOperationOptions,
    FmRemove,
    FmRename,
    FmRestore,
    FmSelectItems,
    FmSelectPattern,
    FmSelectionEvent,
    FmSetAttributes,
    FmSettingEvent,
    FmTabEvent,
    FmTransfer,
    FmActivateRequest,
    FmAddress,
    FmCreateRequest,
    FmDeleteRequest,
    FmRenameRequest,
    FmSearchRequest,
    FmTransferRequest,
    FmDocument,
    FmIconRequest,
    FmImage,
    FmPreviewRequest,
    FmPropertiesRequest,
    FmSaveRequest,
    FmText,
    FmThumbnailRequest,
    FmViewerRequest,
    FmChildrenRequest,
    FmDescribeRequest,
    FmDescription,
    FmField,
    FmNode,
    FmNodeChanges,
    FmNodeListInfo,
    FmNodeType,
    FmReadRequest,
    FmResolveRequest,
    FmRoot,
    FmStatRequest,
    FmValue,
    FmWriteRequest,
    FmClipboard,
    FmColumn,
    FmCommand,
    FmCommandInfo,
    FmDocSpan,
    FmFileOperation,
    FmFolderData,
    FmControl,
    FmControlChoices,
    FmControlRange,
    FmDialog,
    FmEvent,
    FmForm,
    FmHostApi,
    FmInvocation,
    FmItem,
    FmListInfo,
    FmListRef,
    FmMark,
    FmMenu,
    FmMenuItem,
    FmNavigate,
    FmProfile,
    FmProvideRequest,
    FmProvided,
    FmProvider,
    FmRow,
    FmSearch,
    FmSelect,
    FmSelectionInfo,
    FmSetting,
    FmSidebarEntry,
    FmSidebarSection,
    FmStatusItem,
    FmTabAction,
    FmTakeover,
    FmTabInfo,
    FmTheme,
    FmToolbar,
    FmTrashItem,
    FmVirtualFolder,
    FmWindowInfo,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Old {
        size: usize,
        a: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct New {
        size: usize,
        a: u32,
        b: u64,
    }

    /// `New` that runs with writers built before `b` existed.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Grown {
        size: usize,
        a: u32,
        b: u64,
    }

    // SAFETY: `#[repr(C)]` with a leading size; `Grown::b` is an integer.
    unsafe impl Growable for Old {}
    // SAFETY: as above.
    unsafe impl Growable for New {}
    // SAFETY: as above.
    unsafe impl Growable for Grown {
        const MIN_SIZE: usize = std::mem::offset_of!(Grown, b);
    }

    #[test]
    fn larger_elements_are_walked_by_their_size() {
        let new = [1, 2, 3].map(|a| New { size: size_of::<New>(), a, b: 99 });
        // SAFETY: `new` holds 3 elements; `New` starts like `Old`.
        let read: Vec<Old> = unsafe { elements(new.as_ptr().cast::<Old>(), new.len()) }.unwrap().collect();
        assert_eq!(read.iter().map(|o| o.a).collect::<Vec<_>>(), [1, 2, 3]);
    }

    #[test]
    fn elements_smaller_than_the_min_size_are_refused_and_empty_arrays_are_empty() {
        let old = [Old { size: size_of::<Old>(), a: 1 }; 2];
        // SAFETY: as above; the size check stops before anything past an `Old` is read.
        assert!(unsafe { elements(old.as_ptr().cast::<New>(), old.len()) }.is_none());
        // SAFETY: a null pointer is an empty array.
        assert_eq!(unsafe { elements(std::ptr::null::<Old>(), 5) }.unwrap().len(), 0);
    }

    #[test]
    fn older_elements_read_their_new_fields_as_zero() {
        let old = [1, 2].map(|a| Old { size: size_of::<Old>(), a });
        // SAFETY: `old` holds 2 elements of `size` bytes each; only those are read.
        let read: Vec<Grown> = unsafe { elements(old.as_ptr().cast::<Grown>(), old.len()) }.unwrap().collect();
        assert_eq!(
            read.iter().map(|g| (g.size, g.a, g.b)).collect::<Vec<_>>(),
            [(size_of::<Old>(), 1, 0), (size_of::<Old>(), 2, 0)]
        );
    }

    #[test]
    fn an_older_struct_reads_its_new_fields_as_zero_and_a_too_small_one_is_refused() {
        let old = Old { size: size_of::<Old>(), a: 7 };
        // SAFETY: `old` is `size` readable bytes starting with its size.
        let grown = unsafe { read_struct((&raw const old).cast::<Grown>()) }.unwrap();
        assert_eq!((grown.a, grown.b), (7, 0));
        // SAFETY: as above.
        assert!(unsafe { read_struct((&raw const old).cast::<New>()) }.is_none());
        // SAFETY: a null pointer.
        assert!(unsafe { read_struct(std::ptr::null::<Grown>()) }.is_none());
    }
}
