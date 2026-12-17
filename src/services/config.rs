// Ayuz - Unofficial Control Center for Asus Laptops
// Copyright (C) 2026 Guido Philipp
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see https://www.gnu.org/licenses/.

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;

use super::migration::LegacyAppConfig;

fn default_language() -> String {
    "en".to_string()
}
fn default_profile_icon() -> String {
    "computer-symbolic".to_string()
}
fn default_volume() -> f64 {
    100.0
}
fn default_aura_brightness() -> u32 {
    2
}
fn default_aura_colour_r() -> u8 {
    166
}
fn default_aura_speed() -> String {
    "Med".to_string()
}
fn default_aura_direction() -> String {
    "Right".to_string()
}
fn default_animatrix_enable() -> bool {
    true
}
fn default_animatrix_brightness() -> u32 {
    2
}
fn default_animatrix_builtins() -> bool {
    true
}
fn default_animatrix_boot_anim() -> String {
    "GlitchConstruction".to_string()
}
fn default_animatrix_awake_anim() -> String {
    "BinaryBannerScroll".to_string()
}
fn default_animatrix_sleep_anim() -> String {
    "BannerSwipe".to_string()
}
fn default_animatrix_shutdown_anim() -> String {
    "GlitchOut".to_string()
}
fn default_true() -> bool {
    true
}
fn default_typing_delay_ms() -> u32 {
    1000
}

fn generate_profile_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:x}{:04x}", t.as_secs(), t.subsec_millis())
}

/// A named hardware + software preset that can be switched at runtime.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default = "default_profile_icon")]
    pub icon: String,

    // Display
    pub fan_profile: u32,
    pub oled_dc_dimming: u32,
    pub target_mode_active: bool,
    pub color_profile_index: u32,
    pub oled_care_pixel_refresh: bool,
    pub oled_care_panel_autohide: bool,
    pub oled_care_transparency: bool,
    #[serde(default)]
    pub display_refresh_hz: Option<u32>,
    #[serde(default)]
    pub gnome_screen_blank_secs: Option<u32>,
    #[serde(default)]
    pub gnome_ambient_brightness: Option<bool>,
    #[serde(default)]
    pub gnome_idle_dim: Option<bool>,

    // Audio
    pub audio_profile: u32,
    #[serde(default = "default_volume")]
    pub volume: f64,

    // Keyboard & input
    pub kbd_timeout_mode: u32,
    pub kbd_timeout_battery_ac_index: u32,
    pub kbd_timeout_battery_only_index: u32,
    pub kbd_brighten_active: bool,
    pub kbd_dim_active: bool,
    pub kbd_brighten_threshold: f64,
    pub kbd_dim_threshold: f64,
    /// Optional keyboard backlight level (`None` = keep current, `Some(0..=max)` = apply level).
    #[serde(default)]
    pub kbd_brightness: Option<i32>,
    pub touchpad_active: bool,
    pub input_gestures_active: bool,
    pub input_fn_key_locked: bool,
    #[serde(default)]
    pub numberpad_active: bool,
    /// Suppress touchpad edge gestures while typing.
    #[serde(default)]
    pub typing_disable_gestures: bool,
    /// Disable the whole touchpad while typing.
    #[serde(default)]
    pub typing_disable_touchpad: bool,
    /// Idle time after the last keystroke before gestures/touchpad come back.
    #[serde(default = "default_typing_delay_ms")]
    pub typing_reactivation_delay_ms: u32,

    // System
    pub battery_deep_sleep_active: bool,
    pub gpu_mode: u32,
    pub apu_mem: i32,
    /// Optional Intel P-State `max_perf_pct` ceiling (`None` = system default / 100%).
    #[serde(default)]
    pub cpu_max_perf_pct: Option<u8>,

    // Keyboard RGB (Aura)
    #[serde(default)]
    pub aura_mode: u32,
    #[serde(default = "default_aura_brightness")]
    pub aura_brightness: u32,
    #[serde(default = "default_aura_colour_r")]
    pub aura_colour_r: u8,
    #[serde(default)]
    pub aura_colour_g: u8,
    #[serde(default)]
    pub aura_colour_b: u8,
    #[serde(default)]
    pub aura_zone: u32,
    #[serde(default)]
    pub aura_colour2_r: u8,
    #[serde(default)]
    pub aura_colour2_g: u8,
    #[serde(default)]
    pub aura_colour2_b: u8,
    #[serde(default = "default_aura_speed")]
    pub aura_speed: String,
    #[serde(default = "default_aura_direction")]
    pub aura_direction: String,

    // AniMatrix LED panel
    #[serde(default = "default_animatrix_enable")]
    pub animatrix_enable_display: bool,
    #[serde(default = "default_animatrix_brightness")]
    pub animatrix_brightness: u32,
    #[serde(default = "default_animatrix_builtins")]
    pub animatrix_builtins_enabled: bool,
    #[serde(default = "default_animatrix_boot_anim")]
    pub animatrix_boot_anim: String,
    #[serde(default = "default_animatrix_awake_anim")]
    pub animatrix_awake_anim: String,
    #[serde(default = "default_animatrix_sleep_anim")]
    pub animatrix_sleep_anim: String,
    #[serde(default = "default_animatrix_shutdown_anim")]
    pub animatrix_shutdown_anim: String,
    #[serde(default)]
    pub animatrix_off_when_unplugged: bool,
    #[serde(default)]
    pub animatrix_off_when_suspended: bool,
    #[serde(default)]
    pub animatrix_off_when_lid_closed: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Default".to_string(),
            icon: "computer-symbolic".to_string(),
            fan_profile: 0,
            oled_dc_dimming: 100,
            target_mode_active: false,
            color_profile_index: 0,
            oled_care_pixel_refresh: false,
            oled_care_panel_autohide: false,
            oled_care_transparency: false,
            display_refresh_hz: None,
            gnome_screen_blank_secs: None,
            gnome_ambient_brightness: None,
            gnome_idle_dim: None,
            audio_profile: 0,
            volume: 100.0,
            kbd_timeout_mode: 0,
            kbd_timeout_battery_ac_index: 0,
            kbd_timeout_battery_only_index: 0,
            kbd_brighten_active: false,
            kbd_dim_active: false,
            kbd_brighten_threshold: 12.0,
            kbd_dim_threshold: 35.0,
            kbd_brightness: None,
            touchpad_active: true,
            input_gestures_active: false,
            input_fn_key_locked: false,
            numberpad_active: false,
            typing_disable_gestures: false,
            typing_disable_touchpad: false,
            typing_reactivation_delay_ms: default_typing_delay_ms(),
            battery_deep_sleep_active: false,
            gpu_mode: 0,
            apu_mem: 0,
            cpu_max_perf_pct: None,
            aura_mode: 0,
            aura_brightness: 2,
            aura_colour_r: 166,
            aura_colour_g: 0,
            aura_colour_b: 0,
            aura_zone: 0,
            aura_colour2_r: 0,
            aura_colour2_g: 0,
            aura_colour2_b: 0,
            aura_speed: "Med".to_string(),
            aura_direction: "Right".to_string(),
            animatrix_enable_display: true,
            animatrix_brightness: 2,
            animatrix_builtins_enabled: true,
            animatrix_boot_anim: "GlitchConstruction".to_string(),
            animatrix_awake_anim: "BinaryBannerScroll".to_string(),
            animatrix_sleep_anim: "BannerSwipe".to_string(),
            animatrix_shutdown_anim: "GlitchOut".to_string(),
            animatrix_off_when_unplugged: false,
            animatrix_off_when_suspended: false,
            animatrix_off_when_lid_closed: false,
        }
    }
}

/// Persistent application configuration stored as JSON at `~/.config/ayuz/config.json`.
#[derive(Serialize, Deserialize, Clone)]
pub struct AppConfig {
    // ── Global (non-profile) settings ────────────────────────────────────────
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub skip_legacy_migration: bool,
    #[serde(default = "default_true", alias = "show_fan_osd")]
    pub fan_osd_enabled: bool,
    #[serde(default = "default_true")]
    pub fan_hotkey_enabled: bool,
    #[serde(default)]
    pub hide_unsupported_hardware: bool,
    #[serde(default)]
    pub power_auto_switch_enabled: bool,
    #[serde(default)]
    pub ac_profile_id: Option<String>,
    #[serde(default)]
    pub battery_profile_id: Option<String>,
    /// Unix epoch timestamp (seconds) until temporary 100% full-charge mode expires.
    #[serde(default)]
    pub full_charge_until_epoch: Option<u64>,
    /// Saved non-100% charge limit to restore when temporary 100% full-charge mode expires.
    #[serde(default)]
    pub full_charge_restore_limit: Option<u8>,

    // ── Profile management ───────────────────────────────────────────────────
    #[serde(default)]
    pub active_profile_id: String,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: default_language(),
            skip_legacy_migration: false,
            fan_osd_enabled: true,
            fan_hotkey_enabled: true,
            hide_unsupported_hardware: false,
            power_auto_switch_enabled: false,
            ac_profile_id: None,
            battery_profile_id: None,
            full_charge_until_epoch: None,
            full_charge_restore_limit: None,
            active_profile_id: String::new(),
            profiles: vec![],
        }
    }
}

impl AppConfig {
    pub fn config_dir() -> Option<std::path::PathBuf> {
        ProjectDirs::from("", "", "ayuz").map(|dirs| dirs.config_dir().to_path_buf())
    }

    fn config_path() -> Option<std::path::PathBuf> {
        Self::config_dir().map(|dir| dir.join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            let mut c = Self::default();
            c.ensure_default_profile();
            return c;
        };
        let mut config: AppConfig = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        config.ensure_default_profile();
        config
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(&path, json);
        }
    }

    pub fn update(f: impl FnOnce(&mut Self)) {
        let mut config = Self::load();
        f(&mut config);
        config.save();
    }

    /// Returns a reference to the currently active profile.
    pub fn active_profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .or_else(|| self.profiles.first())
            .expect("profiles must not be empty after ensure_default_profile")
    }

    /// Returns a mutable reference to the currently active profile.
    pub fn active_profile_mut(&mut self) -> &mut Profile {
        let id = self.active_profile_id.clone();
        if let Some(idx) = self.profiles.iter().position(|p| p.id == id) {
            return &mut self.profiles[idx];
        }
        &mut self.profiles[0]
    }

    /// If `profiles` is empty (first run / upgrade from pre-profile config), creates a
    /// "Default" profile, seeding it from the legacy flat fields if any are present
    /// in the on-disk config, otherwise from [`Profile::default`].
    pub fn ensure_default_profile(&mut self) {
        if !self.profiles.is_empty() {
            return;
        }
        let id = generate_profile_id();
        let mut profile = Profile {
            id: id.clone(),
            name: "Default".to_string(),
            ..Profile::default()
        };
        if let Some(legacy) = LegacyAppConfig::try_load() {
            profile.fan_profile = legacy.fan_profile;
            profile.color_profile_index = legacy.color_profile_index;
            profile.target_mode_active = legacy.target_mode_active;
            profile.oled_care_pixel_refresh = legacy.oled_care_pixel_refresh;
            profile.oled_care_panel_autohide = legacy.oled_care_panel_autohide;
            profile.oled_care_transparency = legacy.oled_care_transparency;
            profile.audio_profile = legacy.audio_profile;
            profile.kbd_brighten_active = legacy.kbd_brighten_active;
            profile.kbd_dim_active = legacy.kbd_dim_active;
            profile.kbd_timeout_mode = legacy.kbd_timeout_mode;
            profile.kbd_timeout_battery_ac_index = legacy.kbd_timeout_battery_ac_index;
            profile.kbd_timeout_battery_only_index = legacy.kbd_timeout_battery_only_index;
            profile.input_gestures_active = legacy.input_gestures_active;
            profile.input_fn_key_locked = legacy.input_fn_key_locked;
            profile.battery_deep_sleep_active = legacy.battery_deep_sleep_active;
            profile.gpu_mode = legacy.gpu_mode;
            profile.apu_mem = legacy.apu_mem;
            if let Some(v) = legacy.oled_dc_dimming {
                profile.oled_dc_dimming = v;
            }
            if let Some(v) = legacy.kbd_brighten_threshold {
                profile.kbd_brighten_threshold = v;
            }
            if let Some(v) = legacy.kbd_dim_threshold {
                profile.kbd_dim_threshold = v;
            }
            if let Some(v) = legacy.touchpad_active {
                profile.touchpad_active = v;
            }
        }
        self.profiles.push(profile);
        self.active_profile_id = id;
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profile_deserializes_without_new_display_fields() {
        let legacy_json = r#"{
            "id": "p1",
            "name": "Legacy",
            "fan_profile": 0,
            "oled_dc_dimming": 100,
            "target_mode_active": false,
            "color_profile_index": 0,
            "oled_care_pixel_refresh": false,
            "oled_care_panel_autohide": false,
            "oled_care_transparency": false,
            "audio_profile": 0,
            "kbd_timeout_mode": 0,
            "kbd_timeout_battery_ac_index": 0,
            "kbd_timeout_battery_only_index": 0,
            "kbd_brighten_active": false,
            "kbd_dim_active": false,
            "kbd_brighten_threshold": 12.0,
            "kbd_dim_threshold": 35.0,
            "touchpad_active": true,
            "input_gestures_active": false,
            "input_fn_key_locked": false,
            "battery_deep_sleep_active": false,
            "gpu_mode": 0,
            "apu_mem": 0
        }"#;

        let profile: Profile = serde_json::from_str(legacy_json).expect("valid legacy profile");
        assert_eq!(profile.display_refresh_hz, None);
        assert_eq!(profile.gnome_screen_blank_secs, None);
        assert_eq!(profile.gnome_ambient_brightness, None);
        assert_eq!(profile.gnome_idle_dim, None);
        assert_eq!(profile.cpu_max_perf_pct, None);
        assert_eq!(profile.kbd_brightness, None);
    }

    #[test]
    fn test_profile_roundtrip_with_display_fields() {
        let profile = Profile {
            id: "eco".to_string(),
            name: "Eco".to_string(),
            display_refresh_hz: Some(60),
            gnome_screen_blank_secs: Some(120),
            gnome_ambient_brightness: Some(true),
            gnome_idle_dim: Some(false),
            cpu_max_perf_pct: Some(65),
            kbd_brightness: Some(2),
            ..Profile::default()
        };

        let serialized = serde_json::to_string(&profile).expect("serialize profile");
        let parsed: Profile = serde_json::from_str(&serialized).expect("deserialize profile");
        assert_eq!(parsed.display_refresh_hz, Some(60));
        assert_eq!(parsed.gnome_screen_blank_secs, Some(120));
        assert_eq!(parsed.gnome_ambient_brightness, Some(true));
        assert_eq!(parsed.gnome_idle_dim, Some(false));
        assert_eq!(parsed.cpu_max_perf_pct, Some(65));
        assert_eq!(parsed.kbd_brightness, Some(2));
    }

    #[test]
    fn test_app_config_deserializes_without_section3_fields() {
        let legacy_json = r#"{
            "language": "en",
            "skip_legacy_migration": true,
            "active_profile_id": "p1",
            "profiles": []
        }"#;

        let cfg: AppConfig = serde_json::from_str(legacy_json).expect("valid legacy app config");
        assert!(!cfg.hide_unsupported_hardware);
        assert!(!cfg.power_auto_switch_enabled);
        assert_eq!(cfg.ac_profile_id, None);
        assert_eq!(cfg.battery_profile_id, None);
        assert_eq!(cfg.full_charge_until_epoch, None);
        assert_eq!(cfg.full_charge_restore_limit, None);
    }

    #[test]
    fn test_app_config_roundtrip_with_section3_fields() {
        let cfg = AppConfig {
            hide_unsupported_hardware: true,
            power_auto_switch_enabled: true,
            ac_profile_id: Some("ac1".to_string()),
            battery_profile_id: Some("bat1".to_string()),
            full_charge_until_epoch: Some(1_800_000_000),
            full_charge_restore_limit: Some(80),
            ..AppConfig::default()
        };

        let serialized = serde_json::to_string(&cfg).expect("serialize app config");
        let parsed: AppConfig = serde_json::from_str(&serialized).expect("deserialize app config");
        assert!(parsed.hide_unsupported_hardware);
        assert!(parsed.power_auto_switch_enabled);
        assert_eq!(parsed.ac_profile_id.as_deref(), Some("ac1"));
        assert_eq!(parsed.battery_profile_id.as_deref(), Some("bat1"));
        assert_eq!(parsed.full_charge_until_epoch, Some(1_800_000_000));
        assert_eq!(parsed.full_charge_restore_limit, Some(80));
    }

    #[test]
    fn test_app_config_deserializes_italian_language() {
        let json = r#"{
            "language": "it",
            "skip_legacy_migration": false,
            "active_profile_id": "p1",
            "profiles": []
        }"#;

        let cfg: AppConfig = serde_json::from_str(json).expect("valid italian app config");
        assert_eq!(cfg.language, "it");
    }
}
