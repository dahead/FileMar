//! Settings → Cloud: which sync clients' folders the navigation pane shows – a switch per provider and one per account
//! below it – or which clients filemar knows when none was found. The rsync part is in the `cloud_rsync` module.

use super::dialog::SettingsDialog;
use super::rows::Rows;
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::network::NetworkMonitor;
use crate::widgets::controls::{help_text, switch};
use filemar_core::cloud::{CloudId, CloudProvider};
use filemar_core::settings::Settings;
use filemar_fs::path::LocalPath;
use filemar_i18n::t;
use filemar_platform::{Location, LocationGroup, LocationKind};
use gpui::{Context, ParentElement as _, SharedString, StatefulInteractiveElement as _, prelude::FluentBuilder as _};

/// One account found: its id, what the user knows it by, and its folders.
struct Account {
    id: CloudId,
    label: String,
    folders: Vec<LocalPath>,
}

pub(super) fn rows(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.cloud_navigation_pane"));
    let found = found(cx);
    let help = t("prefs.cloud_supported_clients");
    if found.is_empty() {
        if r.visible(&[t("prefs.cloud_nothing_found"), help]) {
            let p = r.p();
            r.add(gpui::div().child(t("prefs.cloud_nothing_found")));
            r.add(help_text(help, p));
            r.end_row();
        }
        return;
    }
    for (provider, accounts) in found {
        let title = t(provider.title());
        let labels: Vec<&str> = std::iter::once(title).chain(accounts.iter().map(|a| a.label.as_str())).collect();
        if !r.visible(&labels) {
            continue;
        }
        let provider_shown = !s.tools.cloud.hidden_providers.contains(&provider);
        let id = SharedString::from(format!("cloud-provider-{}", provider.key()));
        let control = switch(id, provider_shown, true, r.p()).on_click(move |_, _, cx| {
            SettingsStore::update(cx, |s| s.tools.cloud.set_provider_hidden(provider, provider_shown));
        });
        r.setting(title, t("prefs.cloud_show_in_pane"), control);
        for account in accounts {
            let shown = !s.tools.cloud.hidden_accounts.contains(&account.id);
            let id = SharedString::from(format!("cloud-account-{}", account.id));
            let key = account.id.clone();
            let control = switch(id, shown && provider_shown, provider_shown, r.p()).when(provider_shown, |d| {
                d.on_click(move |_, _, cx| SettingsStore::update(cx, |s| s.tools.cloud.set_account_hidden(&key, shown)))
            });
            let folders: Vec<String> = account.folders.iter().map(|f| f.to_string_lossy().into_owned()).collect();
            r.setting_under(&account.label, &folders.join("\n"), control);
        }
    }
}

/// The sync clients' accounts found, per provider in the providers' order (rsync pairs are on their own).
fn found(cx: &Context<SettingsDialog>) -> Vec<(CloudProvider, Vec<Account>)> {
    let net = NetworkMonitor::get(cx).snapshot();
    let locations: Vec<&Location> = if net.ready {
        net.cloud.iter().collect()
    } else {
        Discovery::get(cx)
            .locations()
            .get()
            .map(|l| l.iter().filter(|l| l.group == LocationGroup::Cloud).collect())
            .unwrap_or_default()
    };
    let mut result: Vec<(CloudProvider, Vec<Account>)> = Vec::new();
    for provider in CloudProvider::ALL.into_iter().filter(|p| *p != CloudProvider::Rsync) {
        let mut accounts: Vec<Account> = Vec::new();
        for l in locations.iter().filter(|l| l.kind == LocationKind::Cloud(provider)) {
            let Some(entry) = &l.cloud else { continue };
            let id = &entry.id;
            let folder = l.path.clone();
            match accounts.iter_mut().find(|a| a.id == *id) {
                Some(account) => account.folders.push(folder),
                None => {
                    let label =
                        entry.account.clone().filter(|_| l.indent == 0).unwrap_or_else(|| l.label().into_owned());
                    accounts.push(Account { id: id.clone(), label, folders: vec![folder] });
                }
            }
        }
        if !accounts.is_empty() {
            result.push((provider, accounts));
        }
    }
    result
}
