//! The Cloud section of the navigation pane: the sync clients' folders without the providers and accounts the
//! user hid (`Settings.cloud`), grouped per account and sorted by name. OneDrive's organizations come grouped from
//! the platform (an organization folder with its libraries below); an account of another client with several
//! folders gets a row of its own when its folders share a parent folder (that row opens it), else its folders stand
//! side by side. The account is in each row's tooltip.

use super::row::{CloudTag, PairState, Row, RowAction, RowTarget, Sources, plain_row};
use filemar_core::cloud::{CloudId, CloudProvider};
use filemar_core::navigation::SidebarSection as Section;
use filemar_core::settings::Settings;
use filemar_fs::path::{LocalPath, Place};
use std::path::Path;

/// One row per rsync pair (local folder missing: dimmed; not entered yet: a click edits the pair).
pub(super) fn pair_rows(settings: &Settings, sources: &Sources) -> Vec<Row> {
    let missing = &sources.net.missing_folders;
    let row = |pair: &filemar_core::cloud::SyncPair| {
        let target = match &pair.local {
            Some(local) => RowTarget::Place(Place::Folder(local.clone())),
            None => RowTarget::Action(RowAction::EditPair(pair.id)),
        };
        let (from, to) = pair.route();
        let state = PairState {
            id: pair.id,
            busy: sources.running.contains(&pair.id),
            last: sources.runs.get(&pair.id).cloned(),
            sides: format!("{from} → {to}"),
        };
        let mut row = plain_row(Section::Cloud, pair.title().into(), target);
        row.state.dim = pair.local.as_ref().is_some_and(|local| missing.iter().any(|m| m == local.as_path()));
        row.icon = Some(filemar_platform::PlaceIcon::Cloud(CloudProvider::Rsync));
        row.cloud = Some(Box::new(CloudTag {
            provider: CloudProvider::Rsync,
            id: CloudId::Rsync(pair.id),
            account: pair.remote.as_ref().map(ToString::to_string),
            pair: Some(state),
        }));
        row
    };
    settings.tools.cloud.rsync.pairs.iter().map(row).collect()
}

/// The shown cloud rows, grouped and sorted.
pub(super) fn arrange(rows: Vec<Row>, settings: &Settings, home: Option<&Path>) -> Vec<Row> {
    let shown = |r: &Row| r.cloud.as_ref().is_none_or(|c| settings.tools.cloud.is_shown(c.provider, Some(&c.id)));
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
        let folders: Option<Vec<&LocalPath>> = members.iter().map(|&j| blocks[j][0].local_folder()).collect();
        let parent = folders.and_then(|folders| common_parent(folders.into_iter()));
        let parent = parent.filter(|p| p.parent().is_some() && home != Some(p.as_path()));
        let (Some(parent), true) = (parent, members.len() >= 2) else {
            out.push(blocks[i].clone());
            continue;
        };
        let first = &blocks[i][0];
        let account = first.cloud.as_ref().and_then(|c| c.account.clone()).unwrap_or_default();
        let target = RowTarget::Place(Place::Folder(parent));
        let head = Row { name: account.into(), target, indent: 0, ..first.clone() };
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
fn common_parent<'a>(mut paths: impl Iterator<Item = &'a LocalPath>) -> Option<LocalPath> {
    let mut common = paths.next()?.folder()?;
    for path in paths {
        while !path.starts_with(&common) || *path == common {
            common = common.folder()?;
        }
    }
    Some(common)
}
