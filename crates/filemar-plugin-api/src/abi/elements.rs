//! Arrays of structs (API 0.6): every element starts with its `size`, like the structs passed by pointer, and an
//! array is walked by that size – the `size_of` of the side that wrote it. A writer built for a later version may
//! hand over larger elements (the fields this version knows come first); smaller ones are refused.

/// The elements of an array whose elements start with their `size`, copied one by one; `None` when the elements
/// are smaller than `T`.
///
/// # Safety
/// `ptr` must be null or point to `count` elements that all have the `size` of the first, readable while the
/// iterator is used.
pub unsafe fn elements<'a, T: Copy + 'a>(ptr: *const T, count: usize) -> Option<impl ExactSizeIterator<Item = T> + 'a> {
    let (base, stride) = if ptr.is_null() || count == 0 {
        (std::ptr::null(), 0)
    } else {
        // SAFETY: the caller guarantees a readable first element, which starts with a `usize`.
        let stride = unsafe { ptr.cast::<usize>().read_unaligned() };
        if stride < size_of::<T>() {
            return None;
        }
        (ptr.cast::<u8>(), stride)
    };
    let count = if base.is_null() { 0 } else { count };
    // SAFETY: element `i` starts `i * stride` bytes after the first and holds at least a `T` (checked above).
    Some((0..count).map(move |i| unsafe { base.add(i * stride).cast::<T>().read_unaligned() }))
}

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

    #[test]
    fn larger_elements_are_walked_by_their_size() {
        let new = [1, 2, 3].map(|a| New { size: size_of::<New>(), a, b: 99 });
        // SAFETY: `new` holds 3 elements; `New` starts like `Old`.
        let read: Vec<Old> = unsafe { elements(new.as_ptr().cast::<Old>(), new.len()) }.unwrap().collect();
        assert_eq!(read.iter().map(|o| o.a).collect::<Vec<_>>(), [1, 2, 3]);
    }

    #[test]
    fn smaller_elements_are_refused_and_empty_arrays_are_empty() {
        let old = [Old { size: size_of::<Old>(), a: 1 }; 2];
        // SAFETY: as above; the size check stops before anything past an `Old` is read.
        assert!(unsafe { elements(old.as_ptr().cast::<New>(), old.len()) }.is_none());
        // SAFETY: a null pointer is an empty array.
        assert_eq!(unsafe { elements(std::ptr::null::<Old>(), 5) }.unwrap().len(), 0);
    }
}
