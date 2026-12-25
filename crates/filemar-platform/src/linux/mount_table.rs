//! The mount table (`/proc/self/mountinfo`): one [`Mount`] per line. Reading it asks the kernel alone, never a
//! network server or the program behind a mount.

use std::path::PathBuf;

/// A mounted file system.
pub(crate) struct Mount {
    pub(crate) point: PathBuf,
    /// The file system's type (`ext4`, `nfs4`, `fuse.sshfs`).
    pub(crate) fs: String,
    /// What is mounted, in the file system's own words (`/dev/sda1`, `server:/export`, `remote:folder`).
    pub(crate) source: String,
    /// The whole volume, not a part of it (a bind mount, a btrfs subvolume).
    pub(crate) whole_volume: bool,
}

impl Mount {
    /// The mounts as they are now, in the order they were made.
    pub(crate) fn all() -> Vec<Mount> {
        std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default().lines().filter_map(Mount::parse).collect()
    }

    /// A line of the mount table: `36 35 98:0 /root /point options … - type source options`.
    fn parse(line: &str) -> Option<Mount> {
        let (left, right) = line.split_once(" - ")?;
        let mut left = left.split(' ').skip(3);
        let (root, point) = (left.next()?, left.next()?);
        let mut right = right.split(' ');
        let (fs, source) = (right.next()?, right.next()?);
        Some(Mount {
            point: PathBuf::from(unescape_octal(point)),
            fs: fs.to_owned(),
            source: unescape_octal(source),
            whole_volume: root == "/",
        })
    }
}

/// `\040` style escapes in mountinfo paths.
fn unescape_octal(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let octal =
            bytes.get(i + 1..i + 4).filter(|d| bytes[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        match octal {
            Some(d) => {
                out.push((d[0] - b'0') * 64 + (d[1] - b'0') * 8 + (d[2] - b'0'));
                i += 4;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
