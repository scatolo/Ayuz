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

use std::cell::Cell;
use std::rc::Rc;

use futures_util::StreamExt;
use gtk4 as gtk;
use relm4::adw;
use relm4::adw::prelude::*;
use relm4::prelude::*;
use rust_i18n::t;

use super::kbd_dbus::KbdBacklightProxy;
use crate::services::config::AppConfig;

/// Clamps a keyboard backlight brightness level to `0..=max_brightness.max(1)`.
pub fn clamp_kbd_brightness(val: i32, max_brightness: i32) -> i32 {
    val.clamp(0, max_brightness.max(1))
}

/// Builds sorted, deduplicated profile preset choices starting with `None` ("Keep current").
pub fn build_kbd_level_presets(max_brightness: i32, saved: Option<i32>) -> Vec<Option<i32>> {
    let max_b = max_brightness.max(1);
    let mut levels: Vec<i32> = if max_b <= 4 {
        (0..=max_b).collect()
    } else {
        vec![
            0,
            (max_b * 25 + 50) / 100,
            (max_b * 50 + 50) / 100,
            (max_b * 75 + 50) / 100,
            max_b,
        ]
    };

    if let Some(raw) = saved {
        let clamped = clamp_kbd_brightness(raw, max_b);
        if !levels.contains(&clamped) {
            levels.push(clamped);
        }
    }

    levels.sort_unstable();
    levels.dedup();

    let mut out = Vec::with_capacity(1 + levels.len());
    out.push(None);
    out.extend(levels.into_iter().map(Some));
    out
}

/// Formats a live keyboard backlight level for display next to the slider.
pub fn format_kbd_level_label(level: i32, max_brightness: i32) -> String {
    let max_b = max_brightness.max(1);
    let clamped = clamp_kbd_brightness(level, max_b);
    if clamped == 0 {
        return t!("kbd_level_off").to_string();
    }
    if max_b == 3 {
        return match clamped {
            1 => t!("kbd_level_low").to_string(),
            2 => t!("kbd_level_medium").to_string(),
            _ => t!("kbd_level_high").to_string(),
        };
    }
    if max_b == 1 {
        return t!("kbd_level_high").to_string();
    }
    format!("{clamped} / {max_b}")
}

/// Formats a keyboard backlight profile preset label for the `ComboRow`.
pub fn format_kbd_preset_label(preset: Option<i32>, max_brightness: i32) -> String {
    match preset {
        None => t!("kbd_level_keep_current").to_string(),
        Some(v) => {
            let max_b = max_brightness.max(1);
            let clamped = clamp_kbd_brightness(v, max_b);
            if max_b == 3 {
                format!("{} ({clamped})", format_kbd_level_label(clamped, max_b))
            } else {
                format_kbd_level_label(clamped, max_b)
            }
        }
    }
}

async fn write_kbd_brightness(level: i32) -> Result<i32, String> {
    let conn = zbus::Connection::system()
        .await
        .map_err(|e| t!("error_kbd_backlight_write", error = e.to_string()).to_string())?;
    let proxy = KbdBacklightProxy::new(&conn)
        .await
        .map_err(|e| t!("error_kbd_backlight_write", error = e.to_string()).to_string())?;
    proxy
        .set_brightness(level)
        .await
        .map_err(|e| t!("error_kbd_backlight_write", error = e.to_string()).to_string())?;
    Ok(level)
}

/// State for the manual and per-profile keyboard backlight level component (`UPower.KbdBacklight`).
pub struct BacklightLevelModel {
    available: bool,
    max_brightness: i32,
    current_level: i32,
    selected_preset: Option<i32>,
    presets: Vec<Option<i32>>,
    scale: gtk::Scale,
    preset_combo: adw::ComboRow,
    suppress_signals: Rc<Cell<bool>>,
}

#[derive(Debug)]
pub enum BacklightLevelMsg {
    SetLiveLevel(i32),
    SelectPresetIndex(u32),
    LoadProfile(Option<i32>),
    Refresh,
}

#[derive(Debug)]
pub enum BacklightLevelCommandOutput {
    Initialized {
        available: bool,
        max_brightness: i32,
        current_level: i32,
    },
    ExternalBrightnessChanged(i32),
    LevelApplied(i32),
    WriteFailed {
        error: String,
        revert_level: i32,
    },
}

impl BacklightLevelModel {
    fn sync_scale(&self) {
        self.suppress_signals.set(true);
        self.scale.set_range(0.0, self.max_brightness.max(1) as f64);
        self.scale.set_value(self.current_level as f64);
        self.suppress_signals.set(false);
    }

    fn rebuild_preset_combo(&self) {
        let labels: Vec<String> = self
            .presets
            .iter()
            .map(|&p| format_kbd_preset_label(p, self.max_brightness))
            .collect();
        let str_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let selected_idx = self
            .selected_preset
            .and_then(|target| {
                let clamped = clamp_kbd_brightness(target, self.max_brightness);
                self.presets.iter().position(|&p| p == Some(clamped))
            })
            .unwrap_or(0) as u32;

        self.suppress_signals.set(true);
        self.preset_combo
            .set_model(Some(&gtk::StringList::new(&str_refs)));
        self.preset_combo.set_selected(selected_idx);
        self.suppress_signals.set(false);
    }
}

#[relm4::component(pub)]
impl Component for BacklightLevelModel {
    type Init = ();
    type Input = BacklightLevelMsg;
    type Output = String;
    type CommandOutput = BacklightLevelCommandOutput;

    view! {
        adw::PreferencesGroup {
            set_title: &t!("kbd_level_group_title"),
            set_description: Some(&t!("kbd_level_group_desc")),

            #[template]
            add = &crate::components::widgets::DaemonWarningLabel {
                #[watch]
                set_visible: !model.available,
                set_label: &t!("kbd_level_unavailable_warning"),
            },

            add = &adw::ActionRow {
                set_title: &t!("kbd_level_brightness_title"),
                set_subtitle: &t!("kbd_level_brightness_subtitle"),

                add_suffix = &model.scale.clone() -> gtk::Scale {
                    #[watch]
                    set_sensitive: model.available,
                },

                add_suffix = &gtk::Label {
                    #[watch]
                    set_label: &format_kbd_level_label(model.current_level, model.max_brightness),
                    add_css_class: "dim-label",
                    set_valign: gtk::Align::Center,
                    set_width_chars: 7,
                    set_xalign: 1.0,
                },
            },

            add = &model.preset_combo.clone() -> adw::ComboRow {
                set_title: &t!("kbd_level_preset_title"),
                set_subtitle: &t!("kbd_level_preset_subtitle"),
                #[watch]
                set_sensitive: model.available,
            },
        }
    }

    fn init(
        _init: Self::Init,
        _root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let saved_preset = AppConfig::load().active_profile().kbd_brightness;
        let suppress_signals = Rc::new(Cell::new(false));

        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 3.0, 1.0);
        scale.set_digits(0);
        scale.set_round_digits(0);
        scale.set_increments(1.0, 1.0);
        scale.set_width_request(160);
        scale.set_valign(gtk::Align::Center);
        {
            let sender = sender.clone();
            let suppress = suppress_signals.clone();
            scale.connect_value_changed(move |s| {
                if suppress.get() {
                    return;
                }
                sender.input(BacklightLevelMsg::SetLiveLevel(s.value().round() as i32));
            });
        }

        let preset_combo = adw::ComboRow::new();
        {
            let sender = sender.clone();
            let suppress = suppress_signals.clone();
            preset_combo.connect_selected_notify(move |row| {
                if suppress.get() {
                    return;
                }
                sender.input(BacklightLevelMsg::SelectPresetIndex(row.selected()));
            });
        }

        let presets = build_kbd_level_presets(3, saved_preset);
        let model = BacklightLevelModel {
            available: false,
            max_brightness: 3,
            current_level: 0,
            selected_preset: saved_preset.map(|v| clamp_kbd_brightness(v, 3)),
            presets,
            scale,
            preset_combo,
            suppress_signals,
        };
        model.sync_scale();
        model.rebuild_preset_combo();

        let widgets = view_output!();

        sender.command(move |out, shutdown| {
            shutdown
                .register(async move {
                    let Ok(conn) = zbus::Connection::system().await else {
                        out.emit(BacklightLevelCommandOutput::Initialized {
                            available: false,
                            max_brightness: 3,
                            current_level: 0,
                        });
                        return;
                    };
                    let Ok(proxy) = KbdBacklightProxy::new(&conn).await else {
                        out.emit(BacklightLevelCommandOutput::Initialized {
                            available: false,
                            max_brightness: 3,
                            current_level: 0,
                        });
                        return;
                    };

                    let Ok(max_raw) = proxy.get_max_brightness().await else {
                        out.emit(BacklightLevelCommandOutput::Initialized {
                            available: false,
                            max_brightness: 3,
                            current_level: 0,
                        });
                        return;
                    };
                    let Ok(cur_raw) = proxy.get_brightness().await else {
                        out.emit(BacklightLevelCommandOutput::Initialized {
                            available: false,
                            max_brightness: 3,
                            current_level: 0,
                        });
                        return;
                    };

                    let max_b = max_raw.max(1);
                    let mut cur = clamp_kbd_brightness(cur_raw, max_b);
                    let startup_preset = AppConfig::load()
                        .active_profile()
                        .kbd_brightness
                        .map(|v| clamp_kbd_brightness(v, max_b));

                    if let Some(target) = startup_preset
                        && target != cur
                        && proxy.set_brightness(target).await.is_ok()
                    {
                        cur = target;
                    }

                    out.emit(BacklightLevelCommandOutput::Initialized {
                        available: true,
                        max_brightness: max_b,
                        current_level: cur,
                    });

                    if let Ok(mut stream) = proxy.receive_brightness_changed().await {
                        while let Some(sig) = stream.next().await {
                            if let Ok(args) = sig.args() {
                                out.emit(BacklightLevelCommandOutput::ExternalBrightnessChanged(
                                    clamp_kbd_brightness(args.value, max_b),
                                ));
                            }
                        }
                    }
                })
                .drop_on_shutdown()
        });

        ComponentParts { model, widgets }
    }

    fn update(
        &mut self,
        msg: BacklightLevelMsg,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match msg {
            BacklightLevelMsg::SetLiveLevel(raw) => {
                let target = clamp_kbd_brightness(raw, self.max_brightness);
                if !self.available || target == self.current_level {
                    return;
                }
                let prev = self.current_level;
                self.current_level = target;

                sender.command(move |out, shutdown| {
                    shutdown
                        .register(async move {
                            match write_kbd_brightness(target).await {
                                Ok(applied) => {
                                    out.emit(BacklightLevelCommandOutput::LevelApplied(applied));
                                }
                                Err(error) => {
                                    out.emit(BacklightLevelCommandOutput::WriteFailed {
                                        error,
                                        revert_level: prev,
                                    });
                                }
                            }
                        })
                        .drop_on_shutdown()
                });
            }
            BacklightLevelMsg::SelectPresetIndex(idx) => {
                let Some(&new_preset) = self.presets.get(idx as usize) else {
                    return;
                };
                if new_preset == self.selected_preset {
                    return;
                }
                self.selected_preset = new_preset;
                AppConfig::update(|c| c.active_profile_mut().kbd_brightness = new_preset);

                if let Some(target) = new_preset
                    && self.available
                    && target != self.current_level
                {
                    let prev = self.current_level;
                    self.current_level = target;
                    self.sync_scale();
                    sender.command(move |out, shutdown| {
                        shutdown
                            .register(async move {
                                match write_kbd_brightness(target).await {
                                    Ok(applied) => {
                                        out.emit(BacklightLevelCommandOutput::LevelApplied(applied));
                                    }
                                    Err(error) => {
                                        out.emit(BacklightLevelCommandOutput::WriteFailed {
                                            error,
                                            revert_level: prev,
                                        });
                                    }
                                }
                            })
                            .drop_on_shutdown()
                    });
                }
            }
            BacklightLevelMsg::LoadProfile(target) => {
                let normalized = target.map(|v| clamp_kbd_brightness(v, self.max_brightness));
                self.selected_preset = normalized;
                self.presets = build_kbd_level_presets(self.max_brightness, normalized);
                self.rebuild_preset_combo();

                if let Some(level) = normalized
                    && self.available
                    && level != self.current_level
                {
                    let prev = self.current_level;
                    self.current_level = level;
                    self.sync_scale();
                    sender.command(move |out, shutdown| {
                        shutdown
                            .register(async move {
                                match write_kbd_brightness(level).await {
                                    Ok(applied) => {
                                        out.emit(BacklightLevelCommandOutput::LevelApplied(applied));
                                    }
                                    Err(error) => {
                                        out.emit(BacklightLevelCommandOutput::WriteFailed {
                                            error,
                                            revert_level: prev,
                                        });
                                    }
                                }
                            })
                            .drop_on_shutdown()
                    });
                }
            }
            BacklightLevelMsg::Refresh => {
                if !self.available {
                    return;
                }
                let max_b = self.max_brightness;
                sender.command(move |out, shutdown| {
                    shutdown
                        .register(async move {
                            let Ok(conn) = zbus::Connection::system().await else {
                                return;
                            };
                            let Ok(proxy) = KbdBacklightProxy::new(&conn).await else {
                                return;
                            };
                            if let Ok(cur) = proxy.get_brightness().await {
                                out.emit(BacklightLevelCommandOutput::ExternalBrightnessChanged(
                                    clamp_kbd_brightness(cur, max_b),
                                ));
                            }
                        })
                        .drop_on_shutdown()
                });
            }
        }
    }

    fn update_cmd(
        &mut self,
        msg: BacklightLevelCommandOutput,
        sender: ComponentSender<Self>,
        _root: &Self::Root,
    ) {
        match msg {
            BacklightLevelCommandOutput::Initialized {
                available,
                max_brightness,
                current_level,
            } => {
                self.available = available;
                self.max_brightness = max_brightness.max(1);
                self.current_level = clamp_kbd_brightness(current_level, self.max_brightness);
                self.selected_preset = self
                    .selected_preset
                    .map(|v| clamp_kbd_brightness(v, self.max_brightness));
                self.presets = build_kbd_level_presets(self.max_brightness, self.selected_preset);
                self.sync_scale();
                self.rebuild_preset_combo();
            }
            BacklightLevelCommandOutput::ExternalBrightnessChanged(level) => {
                let clamped = clamp_kbd_brightness(level, self.max_brightness);
                if clamped != self.current_level {
                    self.current_level = clamped;
                    self.sync_scale();
                }
            }
            BacklightLevelCommandOutput::LevelApplied(level) => {
                let clamped = clamp_kbd_brightness(level, self.max_brightness);
                if clamped != self.current_level {
                    self.current_level = clamped;
                    self.sync_scale();
                }
            }
            BacklightLevelCommandOutput::WriteFailed {
                error,
                revert_level,
            } => {
                self.current_level = clamp_kbd_brightness(revert_level, self.max_brightness);
                self.sync_scale();
                let _ = sender.output(error);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clamp_kbd_brightness() {
        assert_eq!(clamp_kbd_brightness(-1, 3), 0);
        assert_eq!(clamp_kbd_brightness(0, 3), 0);
        assert_eq!(clamp_kbd_brightness(2, 3), 2);
        assert_eq!(clamp_kbd_brightness(5, 3), 3);
        assert_eq!(clamp_kbd_brightness(2, 0), 1);
    }

    #[test]
    fn test_build_kbd_level_presets() {
        assert_eq!(
            build_kbd_level_presets(3, None),
            vec![None, Some(0), Some(1), Some(2), Some(3)]
        );
        assert_eq!(
            build_kbd_level_presets(1, None),
            vec![None, Some(0), Some(1)]
        );
        assert_eq!(
            build_kbd_level_presets(100, Some(60)),
            vec![None, Some(0), Some(25), Some(50), Some(60), Some(75), Some(100)]
        );
        assert_eq!(
            build_kbd_level_presets(3, Some(10)),
            vec![None, Some(0), Some(1), Some(2), Some(3)]
        );
    }

    #[test]
    fn test_format_kbd_level_and_preset_labels() {
        assert_eq!(format_kbd_level_label(0, 3), t!("kbd_level_off").to_string());
        assert_eq!(format_kbd_level_label(1, 3), t!("kbd_level_low").to_string());
        assert_eq!(
            format_kbd_level_label(2, 3),
            t!("kbd_level_medium").to_string()
        );
        assert_eq!(
            format_kbd_level_label(3, 3),
            t!("kbd_level_high").to_string()
        );
        assert_eq!(format_kbd_level_label(50, 100), "50 / 100");

        assert_eq!(
            format_kbd_preset_label(None, 3),
            t!("kbd_level_keep_current").to_string()
        );
        assert_eq!(
            format_kbd_preset_label(Some(2), 3),
            format!("{} (2)", t!("kbd_level_medium"))
        );
    }
}
