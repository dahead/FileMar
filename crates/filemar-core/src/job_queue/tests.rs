use super::*;

const CASE: PathCase = PathCase::Sensitive;

fn mounts() -> Vec<PathBuf> {
    vec![PathBuf::from("/"), PathBuf::from("/mnt/usb"), PathBuf::from("/home")]
}

fn key(path: &str) -> String {
    drive_key(Path::new(path), &mounts(), CASE)
}

/// The drive key of the mount point `path` as this system writes it (`\mnt\usb` on Windows).
fn k(path: &str) -> String {
    CASE.path_key(Path::new(path))
}

fn d(keys: &[&str]) -> Vec<String> {
    keys.iter().map(|k| (*k).to_owned()).collect()
}

#[test]
fn drive_key_takes_the_longest_mount_point() {
    assert_eq!(key("/mnt/usb/photos/a.jpg"), k("/mnt/usb"));
}

#[test]
fn drive_key_of_a_path_under_the_root_mount_is_the_root() {
    assert_eq!(key("/var/tmp"), k("/"));
}

#[test]
fn drive_key_without_a_known_mount_is_the_root() {
    assert_eq!(drive_key(Path::new("/data/x"), &[], CASE), k("/"));
}

#[test]
fn drive_key_does_not_match_a_mount_point_by_name_prefix() {
    assert_eq!(key("/mnt/usb2/x"), k("/"));
}

#[test]
fn drive_key_of_a_server_path_is_the_server() {
    assert_eq!(key("sftp://me@host:2222/srv/a"), "sftp://me@host:2222");
}

#[test]
fn drive_key_ignores_case_where_paths_do() {
    let mounts = vec![PathBuf::from("/Media/Disk")];
    let want = PathCase::Insensitive.path_key(Path::new("/media/disk"));
    assert_eq!(drive_key(Path::new("/media/disk/a"), &mounts, PathCase::Insensitive), want);
}

#[test]
fn drives_lists_each_drive_once_in_order() {
    let paths = [Path::new("/home/a"), Path::new("/mnt/usb/b"), Path::new("/home/c")];
    assert_eq!(drives(paths, &mounts(), CASE), vec![k("/home"), k("/mnt/usb")]);
}

#[test]
fn a_move_within_one_drive_does_not_queue() {
    assert!(!JobKind::Move.queues(&d(&["/home"])));
}

#[test]
fn a_move_across_drives_queues() {
    assert!(JobKind::Move.queues(&d(&["/home", "/mnt/usb"])));
}

#[test]
fn copies_queue_and_trash_does_not() {
    assert!(JobKind::Copy.queues(&d(&["/home"])) && !JobKind::Trash.queues(&d(&["/home"])));
}

#[test]
fn small_means_both_limits_kept() {
    assert!(is_small(SMALL_BYTES, SMALL_ITEMS) && !is_small(SMALL_BYTES + 1, 1) && !is_small(1, SMALL_ITEMS + 1));
}

fn entry(state: QueueState, drives: &[String]) -> QueueEntry<'_> {
    QueueEntry { state, drives }
}

#[test]
fn a_waiting_job_on_a_free_drive_starts() {
    let (a, b) = (d(&["/home"]), d(&["/mnt/usb"]));
    let v = plan(&[entry(QueueState::Running, &a), entry(QueueState::Waiting, &b)]);
    assert_eq!(v, vec![None, Some(Verdict::Start)]);
}

#[test]
fn a_waiting_job_waits_behind_the_running_job_on_its_drive() {
    let (a, b) = (d(&["/home"]), d(&["/mnt/usb", "/home"]));
    let v = plan(&[entry(QueueState::Running, &a), entry(QueueState::Waiting, &b)]);
    assert_eq!(v[1], Some(Verdict::Behind(0)));
}

#[test]
fn a_later_job_waits_behind_an_earlier_waiting_one() {
    let a = d(&["/home"]);
    let v = plan(&[entry(QueueState::Running, &a), entry(QueueState::Waiting, &a), entry(QueueState::Waiting, &a)]);
    assert_eq!(v[2], Some(Verdict::Behind(1)));
}

#[test]
fn of_two_waiting_jobs_on_a_free_drive_only_the_first_starts() {
    let a = d(&["/home"]);
    let v = plan(&[entry(QueueState::Waiting, &a), entry(QueueState::Waiting, &a)]);
    assert_eq!(v, vec![Some(Verdict::Start), Some(Verdict::Behind(0))]);
}

#[test]
fn a_running_job_later_in_the_order_still_blocks() {
    let a = d(&["/home"]);
    let v = plan(&[entry(QueueState::Waiting, &a), entry(QueueState::Running, &a)]);
    assert_eq!(v[0], Some(Verdict::Behind(1)));
}

#[test]
fn a_paused_job_frees_its_drives() {
    let a = d(&["/home"]);
    let v = plan(&[entry(QueueState::Paused, &a), entry(QueueState::Waiting, &a)]);
    assert_eq!(v[1], Some(Verdict::Start));
}

#[test]
fn a_held_job_neither_starts_nor_blocks() {
    let a = d(&["/home"]);
    let v = plan(&[entry(QueueState::Held, &a), entry(QueueState::Waiting, &a)]);
    assert_eq!(v, vec![None, Some(Verdict::Start)]);
}

#[test]
fn a_finished_job_does_not_block() {
    let a = d(&["/home"]);
    let v = plan(&[entry(QueueState::Finished, &a), entry(QueueState::Waiting, &a)]);
    assert_eq!(v[1], Some(Verdict::Start));
}

#[test]
fn a_job_without_drives_starts() {
    let (a, none) = (d(&["/home"]), d(&[]));
    let v = plan(&[entry(QueueState::Running, &a), entry(QueueState::Waiting, &none)]);
    assert_eq!(v[1], Some(Verdict::Start));
}

#[test]
fn small_totals_counts_a_small_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("small");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("a"), [0u8; 10]).unwrap();
    let totals = small_totals(&[dir], &|| false);
    assert_eq!(totals, Some((10, 2)));
}

#[test]
fn small_totals_gives_up_on_too_many_items() {
    let tmp = tempfile::tempdir().unwrap();
    for i in 0..=SMALL_ITEMS {
        std::fs::write(tmp.path().join(i.to_string()), []).unwrap();
    }
    let totals = small_totals(&[tmp.path().to_path_buf()], &|| false);
    assert_eq!(totals, None);
}
