//! The Finder's tags: the extended attribute `com.apple.metadata:_kMDItemUserTags`, a property list of names, each
//! with the number of its color on a second line. Reading takes the attribute itself, as that is fast for whole
//! folders; writing goes through the system, which gives each name the color the Finder knows it by. Symbolic links
//! are followed.

use super::file_url;
use super::plist::Plist;
use filemar_core::tags::{ItemTags, TagStore};
use filemar_fs::path::LocalPath;
use filemar_fs::tags::TagName;
use objc2::rc::autoreleasepool;
use objc2_foundation::{NSArray, NSString, NSURLTagNamesKey};
use rustix::io::Errno;
use std::io;

const ATTRIBUTE: &str = "com.apple.metadata:_kMDItemUserTags";
/// Room for the usual value; a longer one is read again into room for its size.
const SMALL: usize = 512;

pub(super) struct FinderTags;

impl TagStore for FinderTags {
    fn read(&self, path: &LocalPath) -> io::Result<ItemTags> {
        Ok(ItemTags::of(stored_names(path)?.iter().filter_map(|name| TagName::parse(name).ok())))
    }

    /// Finder tags filemar has no name for (one with a comma in it) stay on the item.
    fn write(&self, path: &LocalPath, tags: &ItemTags) -> io::Result<()> {
        let mut names = stored_names(path)?;
        names.retain(|name| TagName::parse(name).is_err());
        names.extend(tags.names().map(|name| name.as_str().to_owned()));
        let target = std::fs::canonicalize(path.as_path())?;
        autoreleasepool(|_| {
            let names: Vec<_> = names.iter().map(|name| NSString::from_str(name)).collect();
            let names = NSArray::from_retained_slice(&names);
            // SAFETY: the value of this key is an array of strings.
            unsafe { file_url::of(&target)?.setResourceValue_forKey_error(Some(&names), NSURLTagNamesKey) }
                .map_err(|e| file_url::failure(&e))
        })
    }
}

/// The names of the tags on `path` as the Finder wrote them, without their colors.
fn stored_names(path: &LocalPath) -> io::Result<Vec<String>> {
    let Some(value) = attribute(path)? else { return Ok(Vec::new()) };
    let list = Plist::parse(&value);
    let entries = list.as_ref().map_or(&[][..], Plist::items).iter().filter_map(Plist::text);
    Ok(entries.map(|entry| entry.lines().next().unwrap_or_default().to_owned()).collect())
}

fn attribute(path: &LocalPath) -> io::Result<Option<Vec<u8>>> {
    let mut value = vec![0u8; SMALL];
    loop {
        match rustix::fs::getxattr(path.as_path(), ATTRIBUTE, &mut value[..]) {
            Ok(n) => {
                value.truncate(n);
                return Ok(Some(value));
            }
            Err(Errno::RANGE) => {
                // Without room the call tells the size. It may have grown since: the loop asks again.
                let size = rustix::fs::getxattr(path.as_path(), ATTRIBUTE, &mut [0u8; 0][..])?;
                value.resize(size.max(value.len() * 2), 0);
            }
            Err(Errno::NOATTR) => return Ok(None),
            // A file system without attributes has nothing to show.
            Err(Errno::NOTSUP) => return Ok(None),
            Err(e) => return Err(e.into()),
        }
    }
}
