//! Custom commands that are batch files (`code` is `code.cmd`): `cmd.exe` reads the line filemar builds
//! (`command_line::windows_line`) before the program behind the batch file splits it again. The program here is this
//! test binary itself: started with the helper test's name, it writes the arguments that follow to a file.

use super::shell::launch;
use std::fs;
use std::time::{Duration, Instant};

/// The full name of [`argv_dump`] as the test harness knows it.
const DUMP_TEST: &str = "windows::shell_tests::argv_dump";
const DUMP_VAR: &str = "FILEMAR_ARGV_DUMP";

/// A helper, not a test: the batch file of [`batch_file_arguments_arrive_unchanged`] runs it with the arguments it
/// got after the helper's name, and it writes them to the file in `FILEMAR_ARGV_DUMP`, one per line.
#[test]
#[ignore = "helper, started by batch_file_arguments_arrive_unchanged"]
fn argv_dump() {
    let Some(out) = std::env::var_os(DUMP_VAR) else { return };
    let args: Vec<String> = std::env::args().collect();
    let start = args.iter().position(|a| a == DUMP_TEST).expect("the helper's name is among the arguments") + 1;
    let out = std::path::PathBuf::from(out);
    let part = out.with_extension("part");
    fs::write(&part, args[start..].join("\n")).unwrap();
    fs::rename(part, out).unwrap();
}

#[test]
fn batch_file_arguments_arrive_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let exe = std::env::current_exe().unwrap();
    let out = dir.path().join("argv.txt");
    // UTF-8 for the lines that follow (the program's path may have any letter); `%%` is one `%` in a batch file.
    // Arguments starting with "-" would be read by the test harness, so none of them does.
    let batch = dir.path().join("forward & args.cmd");
    let text = format!(
        "@chcp 65001 >nul\r\n@set \"{DUMP_VAR}=%~dp0argv.txt\"\r\n@\"{}\" --exact --ignored --nocapture {DUMP_TEST} %*\r\n",
        exe.display().to_string().replace('%', "%%"),
    );
    fs::write(&batch, text).unwrap();
    let args = [
        "plain",
        "with space",
        "R&D",
        "50%",
        "%PATH%",
        "%cd%x",
        "say \"hi\"",
        "a|b<c>d",
        "^caret",
        "(paren)",
        r"C:\trailing\",
        r#"back\"slash"#,
        "Grüße",
        "",
    ]
    .map(String::from);
    launch(batch.to_str().unwrap(), &args, dir.path(), false).unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    let got = loop {
        if let Ok(text) = fs::read_to_string(&out) {
            break text;
        }
        assert!(Instant::now() < end, "the batch file did not run (no {})", out.display());
        std::thread::sleep(Duration::from_millis(200));
    };
    let got: Vec<&str> = got.split('\n').collect();
    assert_eq!(got, args, "each argument arrives as it was given");
}
