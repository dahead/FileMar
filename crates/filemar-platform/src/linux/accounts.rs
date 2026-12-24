//! User and group names from `/etc/passwd` and `/etc/group`; accounts only known to a directory service show their
//! number.

use crate::unix::details::Accounts;
use filemar_fs::listing::Owner;

pub(super) struct AccountFiles;

impl Accounts for AccountFiles {
    fn user(&self, uid: u32) -> Owner {
        owner_of("/etc/passwd", uid)
    }

    fn group(&self, gid: u32) -> Owner {
        owner_of("/etc/group", gid)
    }
}

/// The user or group `id` by its name in a passwd/group style file (`name:x:id:…`), or by number.
fn owner_of(file: &str, id: u32) -> Owner {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    find_name(&text, id).map_or(Owner::Id(id), |name| Owner::Name(name.to_owned()))
}

fn find_name(text: &str, id: u32) -> Option<&str> {
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let wanted = fields.nth(1)?.parse::<u32>().ok()?;
        (wanted == id).then_some(name)
    })
}
