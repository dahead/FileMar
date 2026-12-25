# maynard
filemar's fork of [GPUI](https://github.com/zed-industries/gpui), the UI framework from Zed, under the
Apache License 2.0. These are the 27 crates filemar builds on, copied unchanged from maynard
commit `718c17b5db09` by `make sync-maynard`. maynard is GPUI's repository with filemar's own commits on
top: changes are made and committed there, then copied here again, never edited in this folder.
The `Cargo.toml` here is a small workspace of its own (excluded from filemar's), so the crates'
shared `workspace = true` settings resolve as in GPUI.
