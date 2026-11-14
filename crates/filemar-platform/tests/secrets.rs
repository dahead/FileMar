//! Stored secrets against the real credential store of this session (Windows Credential Manager, Linux Secret
//! Service). Ignored by default: it writes to the user's store (and removes the entry again). Run it by hand:
//! `cargo test -p filemar-platform --test secrets -- --ignored`.

const NAME: &str = "filemar test entry (removed by the test)";

#[test]
#[ignore = "writes to the user's credential store"]
fn a_secret_is_stored_read_and_removed() {
    let platform = filemar_platform::current();
    platform.secret_set(NAME, "first").expect("store");
    platform.secret_set(NAME, "s3cret ü").expect("replace");
    let read = platform.secret_get(NAME).expect("read");
    assert_eq!(read.as_deref(), Some("s3cret ü"));
    platform.secret_delete(NAME).expect("remove");
    assert_eq!(platform.secret_get(NAME).expect("read again"), None);
    platform.secret_delete(NAME).expect("removing what is gone is no error");
}
