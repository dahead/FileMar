# maynard

filemar's fork of GPUI, the UI framework of [Zed](https://github.com/zed-industries/zed), under the
Apache License 2.0. These are the 23 crates filemar builds on, copied unchanged from maynard
commit `267fc53440b6` by `scripts/sync-maynard.sh`. maynard keeps Zed's full history: changes are
made and committed there, then copied here by running the script again, never edited in this folder.

The `Cargo.toml` here is a small workspace of its own (excluded from filemar's), so the crates'
shared `workspace = true` settings resolve as in Zed.
