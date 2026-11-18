//! The Cloud section of the navigation pane: the sync clients' folders without the providers and accounts the
//! user hid (`Settings.cloud`), grouped per account and sorted by name. OneDrive's organizations come grouped from
//! the platform (an organization folder with its libraries below); an account of another client with several
//! folders gets a row of its own when its folders share a parent folder (that row opens it), else its folders stand
//! side by side. The account is in each row's tooltip.

use super::Row;
use filemar_core::cloud::{CloudId, CloudProvider};
use filemar_core::settings::Settings;
use std::path::{Path, PathBuf};

/// What a cloud row stands for (hiding, its tooltip, the rsync pair's actions).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudTag {
    pub provider: CloudProvider,
    pub id: CloudId,
    /// The account (`alice@cloud.example.com`) or, for an rsync pair, the remote side.
    pub account: Option<String>,
    /// An rsync pair: whether it runs, and its last run.
    pub pair: Option<PairState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairState {
    pub id: String,
    pub busy: bool,
    pub last: Option<filemar_core::cloud::SyncRun>,
    /// Both sides, as the tooltip shows them (`/home/me/site → me@web:/srv/site`).
    pub sides: String,
}

/// One row per rsync pair (local folder missing: dimmed).
pub fn pair_rows(settings: &Settings, sources: &super::Sources) -> Vec<Row> {
    let missing = &sources.net.missing_folders;
    let row = |pair: &filemar_core::cloud::SyncPair| {
        let path = PathBuf::from(&pair.local);
        let (from, to) = match pair.direction {
            filemar_core::cloud::Direction::Upload => (&pair.local, &pair.remote),
            filemar_core::cloud::Direction::Download => (&pair.remote, &pair.local),
        };
        let state = PairState {
            id: pair.id.clone(),
            busy: crate::sync::is_running(&pair.id),
            last: sources.runs.get(&pair.id).cloned(),
            sides: format!("{from} → {to}"),
        };
        let mut row = super::plain_row(super::Section::Cloud, pair.title().into(), path);
        row.dim = missing.contains(&row.path);
        row.place = Some(filemar_platform::PlaceIcon::Cloud(CloudProvider::Rsync));
        row.cloud = Some(Box::new(CloudTag {
            provider: CloudProvider::Rsync,
            id: CloudId::rsync(&pair.id),
            account: Some(pair.remote.clone()),
            pair: Some(state),
        }));
        row
    };
    settings.cloud.rsync.pairs.iter().map(row).collect()
}

/// The shown cloud rows, grouped and sorted.
pub fn arrange(rows: Vec<Row>, settings: &Settings, home: Option<&Path>) -> Vec<Row> {
    let shown = |r: &Row| r.cloud.as_ref().is_none_or(|c| settings.cloud.is_shown(c.provider, Some(&c.id)));
    // Blocks: a top row and the rows indented below it (OneDrive's organization and its libraries).
    let mut blocks: Vec<Vec<Row>> = Vec::new();
    for row in rows.into_iter().filter(shown) {
        match blocks.last_mut() {
            Some(block) if row.indent > 0 => block.push(row),
            _ => blocks.push(vec![row]),
        }
    }
    let blocks = group_accounts(blocks, home);
    let mut blocks = blocks;
    blocks.sort_by_cached_key(|b| {
        let rsync = b[0].cloud.as_ref().is_some_and(|c| c.provider == CloudProvider::Rsync);
        (rsync, b[0].name.to_lowercase())
    });
    blocks.into_iter().flatten().collect()
}

/// Single folders of one account (not OneDrive, which comes grouped) that share a parent folder go below a row of
/// that folder named after the account.
fn group_accounts(blocks: Vec<Vec<Row>>, home: Option<&Path>) -> Vec<Vec<Row>> {
    let mut out: Vec<Vec<Row>> = Vec::with_capacity(blocks.len());
    let mut taken = vec![false; blocks.len()];
    for i in 0..blocks.len() {
        if taken[i] {
            continue;
        }
        taken[i] = true;
        let groupable = |b: &[Row]| {
            b.len() == 1
                && b[0].cloud.as_ref().is_some_and(|c| {
                    !matches!(c.provider, CloudProvider::OneDrive | CloudProvider::Rsync) && c.account.is_some()
                })
        };
        if !groupable(&blocks[i]) {
            out.push(blocks[i].clone());
            continue;
        }
        let id = blocks[i][0].cloud.as_ref().map(|c| c.id.clone());
        let mut members: Vec<usize> = vec![i];
        for (j, block) in blocks.iter().enumerate().skip(i + 1) {
            if !taken[j] && groupable(block) && block[0].cloud.as_ref().map(|c| &c.id) == id.as_ref() {
                members.push(j);
            }
        }
        let parent = common_parent(members.iter().map(|&j| blocks[j][0].path.as_path()));
        let usable = parent.as_deref().is_some_and(|p| p.parent().is_some() && home != Some(p));
        if members.len() < 2 || !usable {
            out.push(blocks[i].clone());
            continue;
        }
        let first = &blocks[i][0];
        let account = first.cloud.as_ref().and_then(|c| c.account.clone()).unwrap_or_default();
        let head = Row { name: account.into(), path: parent.unwrap_or_default(), indent: 0, ..first.clone() };
        let mut block = vec![head];
        let mut children: Vec<Row> = members
            .iter()
            .map(|&j| {
                taken[j] = true;
                Row { indent: 1, ..blocks[j][0].clone() }
            })
            .collect();
        children.sort_by_cached_key(|r| r.name.to_lowercase());
        block.extend(children);
        out.push(block);
    }
    out
}

/// The deepest folder holding all `paths` (none of them itself).
fn common_parent<'a>(mut paths: impl Iterator<Item = &'a Path>) -> Option<PathBuf> {
    let mut common = paths.next()?.parent()?.to_path_buf();
    for path in paths {
        while !path.starts_with(&common) || path == common {
            common = common.parent()?.to_path_buf();
        }
    }
    Some(common)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, path: &str, provider: CloudProvider, account: &str) -> Row {
        let mut r = super::super::plain_row(super::super::Section::Cloud, name.to_owned().into(), path.into());
        r.cloud = Some(Box::new(CloudTag {
            provider,
            id: CloudId::new(provider.key(), account),
            account: Some(account.to_owned()),
            pair: None,
        }));
        r
    }

    #[test]
    fn accounts_with_several_folders_are_grouped() {
        let rows = vec![
            row("Work", "/home/a/Cloud/Work", CloudProvider::Nextcloud, "a@nc"),
            row("Dropbox", "/home/a/Dropbox", CloudProvider::Dropbox, "Dropbox"),
            row("Photos", "/home/a/Cloud/Photos", CloudProvider::Nextcloud, "a@nc"),
            row("Docs", "/home/a/Docs", CloudProvider::Nextcloud, "b@nc"),
            row("Music", "/home/a/Music", CloudProvider::Nextcloud, "b@nc"),
        ];
        let settings = Settings::default();
        let out = arrange(rows, &settings, Some(Path::new("/home/a")));
        let names: Vec<(&str, u8)> = out.iter().map(|r| (r.name.as_ref(), r.indent)).collect();
        // b@nc's folders share only the home folder: they stay side by side.
        assert_eq!(
            names,
            [("a@nc", 0), ("Photos", 1), ("Work", 1), ("Docs", 0), ("Dropbox", 0), ("Music", 0)],
            "{names:?}"
        );
        assert_eq!(out[0].path, PathBuf::from("/home/a/Cloud"));
    }

    #[test]
    fn hidden_providers_and_accounts_are_left_out() {
        let rows = vec![
            row("Dropbox", "/d", CloudProvider::Dropbox, "Dropbox"),
            row("Nextcloud", "/n", CloudProvider::Nextcloud, "a@nc"),
            row("Pair", "/p", CloudProvider::Rsync, "host:/x"),
            row("Box", "/b", CloudProvider::Box, "Box"),
        ];
        let mut settings = Settings::default();
        settings.cloud.set_provider_hidden(CloudProvider::Dropbox, true);
        settings.cloud.set_account_hidden(&CloudId::new("box", "Box"), true);
        let out = arrange(rows, &settings, None);
        let names: Vec<&str> = out.iter().map(|r| r.name.as_ref()).collect();
        assert_eq!(names, ["Nextcloud", "Pair"], "rsync pairs follow the sync clients");
    }
}
