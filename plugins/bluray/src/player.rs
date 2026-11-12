//! The players: finding mpv and VLC (`PATH`, Flatpak exports, on Windows also the usual install folders) and
//! starting them on a disc.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Player {
    Mpv,
    Vlc,
}

/// What the drive holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disc {
    BluRay,
    Dvd,
}

impl Disc {
    /// A Blu-ray has a `BDMV` folder at its root, a video DVD a `VIDEO_TS` folder.
    pub fn of(drive: &Path) -> Option<Disc> {
        let has = |names: [&str; 2]| names.iter().any(|n| drive.join(n).is_dir());
        if has(["BDMV", "bdmv"]) {
            Some(Disc::BluRay)
        } else if has(["VIDEO_TS", "video_ts"]) {
            Some(Disc::Dvd)
        } else {
            None
        }
    }
}

impl Player {
    pub const ALL: [Player; 2] = [Player::Mpv, Player::Vlc];

    pub fn command(self) -> &'static str {
        match self {
            Player::Mpv => "play-mpv",
            Player::Vlc => "play-vlc",
        }
    }

    /// Id of the drive menu entry (ids of commands and other contributions share one name space).
    pub fn menu_item(self) -> &'static str {
        match self {
            Player::Mpv => "play-mpv-menu",
            Player::Vlc => "play-vlc-menu",
        }
    }

    /// The command's title (the host translates it).
    pub fn title(self) -> &'static str {
        match self {
            Player::Mpv => "Play with mpv",
            Player::Vlc => "Play with VLC",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Player::Mpv => "mpv",
            Player::Vlc => "VLC",
        }
    }

    /// Program names in `PATH` (the Flatpak export too).
    fn programs(self) -> &'static [&'static str] {
        match self {
            Player::Mpv => &["mpv", "io.mpv.Mpv"],
            Player::Vlc => &["vlc", "org.videolan.VLC"],
        }
    }

    /// Install folders below Program Files / the user's programs (Windows).
    fn install_dir(self) -> &'static str {
        match self {
            Player::Mpv => "mpv",
            Player::Vlc => r"VideoLAN\VLC",
        }
    }

    /// The arguments that play `disc` from `drive` (a mount point or `D:\`).
    pub fn args(self, disc: Disc, drive: &str) -> Vec<String> {
        // VLC wants forward slashes in its URLs on Windows too (`bluray:///D:/`).
        let url_path = if cfg!(windows) { drive.replace('\\', "/") } else { drive.to_owned() };
        match (self, disc) {
            (Player::Mpv, Disc::BluRay) => vec!["bd://".into(), format!("--bluray-device={drive}")],
            (Player::Mpv, Disc::Dvd) => vec!["dvd://".into(), format!("--dvd-device={drive}")],
            (Player::Vlc, Disc::BluRay) => vec![format!("bluray://{}", url_encode(&slash_first(&url_path)))],
            (Player::Vlc, Disc::Dvd) => vec![format!("dvd://{}", url_encode(&slash_first(&url_path)))],
        }
    }
}

/// `/run/media/disc` stays, `D:/` becomes `/D:/` (a URL path starts with a slash).
fn slash_first(path: &str) -> String {
    if path.starts_with('/') { path.to_owned() } else { format!("/{path}") }
}

/// `path` as the path of a URL: bytes other than letters, digits, `/`, `:` and the few marks a URL path keeps are
/// percent-encoded (a space, `#`, `%`, `?`, non-ASCII letters of a mount point).
fn url_encode(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for &b in path.as_bytes() {
        if b.is_ascii_alphanumeric() || b"/:-._~!$&'()*+,;=@".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The player's program, if it is installed.
pub fn find(player: Player) -> Option<PathBuf> {
    let exe = |name: &str| if cfg!(windows) { format!("{name}.exe") } else { name.to_owned() };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    if cfg!(windows) {
        for base in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(base) = std::env::var_os(base) {
                dirs.push(PathBuf::from(base).join(player.install_dir()));
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Programs").join(player.install_dir()));
        }
    }
    dirs.iter()
        .flat_map(|dir| player.programs().iter().map(move |name| dir.join(exe(name))))
        .find(|candidate| candidate.is_file())
}

/// Starts `program` on the disc in `drive`; the player runs on its own.
pub fn start(player: Player, program: &Path, disc: Disc, drive: &str) -> io::Result<Child> {
    Command::new(program)
        .args(player.args(disc, drive))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpv_gets_the_drive_as_device() {
        let args = Player::Mpv.args(Disc::BluRay, "/run/media/me/MOVIE");
        assert_eq!(args, ["bd://", "--bluray-device=/run/media/me/MOVIE"]);
    }

    #[test]
    fn vlc_gets_a_url() {
        assert_eq!(Player::Vlc.args(Disc::Dvd, "/media/dvd"), ["dvd:///media/dvd"]);
    }

    #[test]
    fn vlc_urls_are_percent_encoded() {
        let args = Player::Vlc.args(Disc::BluRay, "/run/media/me/My Movie #1 (Ü)");
        assert_eq!(args, ["bluray:///run/media/me/My%20Movie%20%231%20(%C3%9C)"]);
        // mpv takes the device as a plain path.
        assert_eq!(Player::Mpv.args(Disc::Dvd, "/m/a b")[1], "--dvd-device=/m/a b");
    }

    #[test]
    fn drive_letters_get_a_leading_slash() {
        assert_eq!(slash_first("D:/"), "/D:/");
    }

    #[test]
    fn disc_kind_from_its_folders() {
        let dir = std::env::temp_dir().join(format!("filemar-bluray-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("BDMV")).unwrap();
        assert_eq!(Disc::of(&dir), Some(Disc::BluRay));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Disc::of(&dir), None);
    }
}
