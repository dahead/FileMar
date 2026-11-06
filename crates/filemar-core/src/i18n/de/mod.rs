//! German texts, keyed by the US English wording. One file per area of the UI (each below the line limit).

mod commands;
mod dialogs;
mod dialogs2;
mod features;
mod list;
mod list2;
mod settings;
mod shell;
mod toolbar;
mod update;

pub(super) static TABLES: &[&[(&str, &str)]] = &[
    commands::TEXTS,
    settings::TEXTS,
    list::TEXTS,
    list2::TEXTS,
    dialogs::TEXTS,
    dialogs2::TEXTS,
    features::TEXTS,
    shell::TEXTS,
    toolbar::TEXTS,
    update::TEXTS,
];
