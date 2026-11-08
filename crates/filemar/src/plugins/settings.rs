//! The plugins' settings (API 0.3): what they registered (kind, title, choices, default) for their settings page,
//! and their values – the plugins' defaults, or what the user (or the plugin itself) set, kept in filemar's
//! settings (`plugin_settings`).

use filemar_core::settings::Settings;
use filemar_plugin_host::client::Setting;

/// A setting of a running plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginSetting {
    pub plugin: String,
    pub setting: Setting,
}

#[derive(Default)]
pub struct SettingDefs {
    defs: Vec<PluginSetting>,
}

impl SettingDefs {
    pub fn add(&mut self, plugin: &str, setting: Setting) {
        self.defs.retain(|d| !(d.plugin == plugin && d.setting.id == setting.id));
        self.defs.push(PluginSetting { plugin: plugin.to_owned(), setting });
    }

    pub fn withdraw(&mut self, plugin: &str, ids: &[String]) {
        self.defs.retain(|d| !(d.plugin == plugin && ids.contains(&d.setting.id)));
    }

    pub fn remove_plugin(&mut self, plugin: &str) {
        self.defs.retain(|d| d.plugin != plugin);
    }

    pub fn clear(&mut self) {
        self.defs.clear();
    }

    /// The settings of `plugin`, in the order it registered them.
    pub fn of<'a>(&'a self, plugin: &'a str) -> impl Iterator<Item = &'a Setting> {
        self.defs.iter().filter(move |d| d.plugin == plugin).map(|d| &d.setting)
    }

    /// Whether `plugin` has a settings page.
    pub fn has(&self, plugin: &str) -> bool {
        self.defs.iter().any(|d| d.plugin == plugin)
    }
}

/// The value of `setting` of `plugin`: what was set, else its default.
pub fn value<'a>(settings: &'a Settings, plugin: &str, setting: &'a Setting) -> &'a str {
    settings.plugin_settings.get(plugin).and_then(|m| m.get(&setting.id)).map_or(&setting.default, String::as_str)
}

/// The values of `plugin`'s settings that were set: (id, value), for loading it.
pub fn stored(settings: &Settings, plugin: &str) -> Vec<(String, String)> {
    settings
        .plugin_settings
        .get(plugin)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

/// Stores a value; true if it changed.
pub fn store(settings: &mut Settings, plugin: &str, id: &str, value: &str) -> bool {
    let values = settings.plugin_settings.entry(plugin.to_owned()).or_default();
    if values.get(id).map(String::as_str) == Some(value) {
        return false;
    }
    values.insert(id.to_owned(), value.to_owned());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_fall_back_to_the_default() {
        let setting = Setting { id: "name".into(), default: "World".into(), ..Setting::default() };
        let mut settings = Settings::default();
        assert_eq!(value(&settings, "p", &setting), "World");
        assert!(store(&mut settings, "p", "name", "Ann") && !store(&mut settings, "p", "name", "Ann"));
        assert_eq!(value(&settings, "p", &setting), "Ann");
        assert_eq!(stored(&settings, "p"), [("name".to_owned(), "Ann".to_owned())]);
    }
}
