//! German texts, keyed by the US English wording. One file per area of the UI (each below the line limit).

mod basics;
mod commands;
mod dialogs;
mod dialogs2;
mod features;
mod list;
mod list2;
mod places;
mod plugins;
mod port_chrome;
mod port_dialogs;
mod port_list;
mod port_ops;
mod port_preview;
mod port_runner;
mod port_tabs;
mod settings;
mod shell;
mod toolbar;
mod update;

pub(super) static TABLES: &[&[(&str, &str)]] = &[
    commands::TEXTS,
    settings::TEXTS,
    places::TEXTS,
    list::TEXTS,
    list2::TEXTS,
    dialogs::TEXTS,
    dialogs2::TEXTS,
    features::TEXTS,
    shell::TEXTS,
    toolbar::TEXTS,
    update::TEXTS,
    port_list::TEXTS,
    port_tabs::TEXTS,
    port_dialogs::TEXTS,
    port_preview::TEXTS,
    port_chrome::TEXTS,
    port_ops::TEXTS,
    port_runner::TEXTS,
    basics::TEXTS,
    plugins::TEXTS,
];
