//! The Cloud section of the navigation pane: the sync clients' folders without the providers and accounts the
//! user hid (`Settings.cloud`), then the rsync pairs. The clients' folders are grouped per account and sorted by
//! name. OneDrive's organizations come grouped from the platform (an organization folder with its libraries below);
//! an account of another client with several folders gets a row of its own when its folders share a parent folder
//! (that row opens it), else its folders stand side by side. The account is in each row's tooltip.

use super::row::{PairState, Row, RowKind, RowState, Sources};
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::settings::Settings;
use filemar_fs::path::LocalPath;
use filemar_platform::CloudEntry;
use std::path::Path;

/// One row per shown rsync pair, sorted by name (local folder missing: dimmed; not entered yet: a click edits the
/// pair).
pub(super) fn pair_rows(settings: &Settings, sources: &Sources) -> Vec<Row> {
    let missing = &sources.net.missing_folders;
    let row = |pair: &filemar_core::cloud::SyncPair| {
        let state = PairState {
            id: pair.id,
            busy: sources.running.contains(&pair.id),
            last: sources.runs.get(&pair.id).cloned(),
            route: pair.route(),
        };
        let kind = RowKind::Pair { folder: pair.local.clone(), state: Box::new(state) };
        let mut row = Row::new(Section::Cloud, pair.title().into(), kind);
        row.state.dim = pair.local.as_ref().is_some_and(|local| missing.iter().any(|m| m == local.as_path()));
        row
    };
    let mut rows: Vec<Row> =
        settings.tools.cloud.rsync.pairs.iter().map(row).filter(|r| is_shown(r, settings)).collect();
    rows.sort_by_cached_key(|r| r.name.to_lowercase());
    rows
}

/// Whether the user left the row in the pane.
fn is_shown(row: &Row, settings: &Settings) -> bool {
    row.cloud_entry().is_none_or(|entry| settings.tools.cloud.is_shown(&entry))
}

/// The shown rows of the sync clients' folders, grouped and sorted.
pub(super) fn client_rows(rows: Vec<Row>, settings: &Settings, home: Option<&Path>) -> Vec<Row> {
    // Blocks: a top row and the rows indented below it (OneDrive's organization and its libraries).
    let mut blocks: Vec<Vec<Row>> = Vec::new();
    for row in rows.into_iter().filter(|r| is_shown(r, settings)) {
        match blocks.last_mut() {
            Some(block) if row.indent > 0 => block.push(row),
            _ => blocks.push(vec![row]),
        }
    }
    let mut blocks = group_accounts(blocks, home);
    blocks.sort_by_cached_key(|b| b[0].name.to_lowercase());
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
        let Some((account, name)) = account_of(&blocks[i]) else {
            out.push(blocks[i].clone());
            continue;
        };
        let mut members: Vec<usize> = vec![i];
        for (j, block) in blocks.iter().enumerate().skip(i + 1) {
            if !taken[j] && account_of(block).is_some_and(|(other, _)| other.id == account.id) {
                members.push(j);
            }
        }
        let folders: Option<Vec<&LocalPath>> = members.iter().map(|&j| blocks[j][0].local_folder()).collect();
        let parent = folders.and_then(|folders| common_parent(folders.into_iter()));
        let parent = parent.filter(|p| p.parent().is_some() && home != Some(p.as_path()));
        let (Some(parent), true) = (parent, members.len() >= 2) else {
            out.push(blocks[i].clone());
            continue;
        };
        let first = &blocks[i][0];
        let kind = RowKind::Cloud { folder: parent, account: Box::new(account.clone()) };
        // The common folder is none of the mounts below it.
        let head = Row { name: name.to_owned().into(), kind, indent: 0, state: RowState::default(), ..first.clone() };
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

/// The account of a block that may be grouped, and its name: a single row of a provider that groups accounts.
fn account_of(block: &[Row]) -> Option<(&CloudEntry, &str)> {
    match block {
        [Row { kind: RowKind::Cloud { account, .. }, .. }] if account.id.provider().groups_accounts() => {
            account.account.as_deref().map(|name| (&**account, name))
        }
        _ => None,
    }
}

/// The deepest folder holding all `paths` (none of them itself).
fn common_parent<'a>(mut paths: impl Iterator<Item = &'a LocalPath>) -> Option<LocalPath> {
    let mut common = paths.next()?.folder()?;
    for path in paths {
        while !path.starts_with(&common) || *path == common {
            common = common.folder()?;
        }
    }
    Some(common)
}
