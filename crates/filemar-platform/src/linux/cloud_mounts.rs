//! Cloud storage that a program mounts as a file system: rclone, onedriver, google-drive-ocamlfuse and pCloud Drive.
//! Only the mount table and rclone's configuration are read, never the mounts themselves, which wait for a server.

use super::mount_table::Mount;
use super::xdg;
use crate::common::cloud_sources::CloudSource;
use crate::types::{CloudEntry, CloudId, CloudProvider, Location, NetworkSource};
use filemar_core::cloud::{RcloneConfig, RcloneRemote};
use filemar_fs::path::LocalPath;

/// A program that mounts cloud storage.
#[derive(Clone, Copy)]
pub(super) enum MountProgram {
    /// Mounts all kinds of storage, servers among them.
    Rclone,
    OneDriver,
    GoogleDriveOcamlfuse,
    PCloudDrive,
}

impl MountProgram {
    /// The program behind file systems of the type `fs`.
    pub(super) fn of_file_system(fs: &str) -> Option<MountProgram> {
        match fs {
            "fuse.rclone" => Some(MountProgram::Rclone),
            "fuse.onedriver" => Some(MountProgram::OneDriver),
            "fuse.google-drive-ocamlfuse" => Some(MountProgram::GoogleDriveOcamlfuse),
            "fuse.pcloud" => Some(MountProgram::PCloudDrive),
            _ => None,
        }
    }

    /// The account behind `mount`; `None` if it is no cloud storage as far as `rclone` knows.
    fn account(self, mount: &Mount, rclone: &RcloneConfig) -> Option<CloudEntry> {
        // These programs name no account; each mount point has its own.
        let by_mount_point = |provider| {
            let account = Some(mount.point.to_string_lossy().into_owned());
            CloudEntry { id: CloudId::Account { provider, account }, account: None }
        };
        match self {
            MountProgram::Rclone => {
                let remote = RcloneRemote::of_path(&mount.source)?;
                let account = Some(remote.to_string());
                let id = CloudId::Account { provider: rclone.provider(&remote)?, account: account.clone() };
                Some(CloudEntry { id, account })
            }
            MountProgram::OneDriver => Some(by_mount_point(CloudProvider::OneDrive)),
            MountProgram::GoogleDriveOcamlfuse => Some(by_mount_point(CloudProvider::GoogleDrive)),
            MountProgram::PCloudDrive => Some(by_mount_point(CloudProvider::Other)),
        }
    }
}

/// The mounted cloud storage.
pub(super) struct CloudMounts;

impl CloudSource for CloudMounts {
    fn folders(&self) -> Vec<Location> {
        cloud_mounts(&Mount::all())
    }
}

/// The cloud storage among `mounts`, without folders of it that are mounted once more.
pub(super) fn cloud_mounts(mounts: &[Mount]) -> Vec<Location> {
    let programs: Vec<(&Mount, MountProgram)> = mounts
        .iter()
        .filter(|m| m.whole_volume)
        .filter_map(|m| Some((m, MountProgram::of_file_system(&m.fs)?)))
        .collect();
    if programs.is_empty() {
        return Vec::new();
    }
    let rclone = rclone_config();
    let location = |(mount, program): (&Mount, MountProgram)| {
        let entry = program.account(mount, &rclone)?;
        let name = mount.point.file_name()?.to_string_lossy().into_owned();
        let network = Some(NetworkSource::Mount(mount.source.clone()));
        Some(Location { network, ..Location::cloud(name, LocalPath::from_system(&mount.point), entry) })
    };
    programs.into_iter().filter_map(location).collect()
}

/// rclone's configuration: the first file there is, in rclone's order.
fn rclone_config() -> RcloneConfig {
    let files = [xdg::config_home().join("rclone/rclone.conf"), xdg::home().join(".rclone.conf")];
    files.iter().find_map(|f| std::fs::read_to_string(f).ok()).map(|t| RcloneConfig::parse(&t)).unwrap_or_default()
}
