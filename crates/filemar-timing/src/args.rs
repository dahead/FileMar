//! Command line options: `--name value` and `--name value value ..`.

/// The value after option `name`, if given.
pub(crate) fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// The values after option `name` up to the next option.
pub(crate) fn values<'a>(args: &'a [String], name: &str) -> Vec<&'a str> {
    let Some(start) = args.iter().position(|a| a == name) else { return Vec::new() };
    args[start + 1..].iter().take_while(|a| !a.starts_with("--")).map(String::as_str).collect()
}
