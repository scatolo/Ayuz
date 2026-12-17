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

use std::path::Path;
use std::time::Duration;

use gtk4 as gtk;
use relm4::adw;
use relm4::adw::prelude::*;
use relm4::prelude::*;
use rust_i18n::t;

use crate::services::{commands, dbus};
use crate::sys_paths;

const UINPUT_UDEV_FIX_CMD: &str = "echo 'KERNEL==\"uinput\", MODE=\"0660\", GROUP=\"input\", OPTIONS+=\"static_node=uinput\"' | sudo tee /etc/udev/rules.d/99-ayuz-uinput.rules && sudo udevadm control --reload-rules && sudo udevadm trigger /dev/uinput";
const CPU_TMPFILES_FIX_CMD: &str = "echo 'z /sys/devices/system/cpu/intel_pstate/max_perf_pct 0664 root input -' | sudo tee /etc/tmpfiles.d/ayuz-cpu-tuning.conf && sudo systemd-tmpfiles --create /etc/tmpfiles.d/ayuz-cpu-tuning.conf";

#[zbus::proxy(
    interface = "net.hadess.SensorProxy",
    default_service = "net.hadess.SensorProxy",
    default_path = "/net/hadess/SensorProxy"
)]
trait SensorProxyCheck {
    #[zbus(property)]
    fn has_ambient_light(&self) -> zbus::Result<bool>;
}

async fn check_sensor_proxy_available() -> bool {
    let conn = match zbus::Connection::system().await {
        Ok(c) => c,
        Err(_) => return false,
    };
    if let Ok(proxy) = SensorProxyCheckProxy::new(&conn).await {
        proxy.has_ambient_light().await.is_ok()
    } else {
        false
    }
}

/// Raw probe results gathered off the GTK main thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticProbe {
    pub asusd_available: bool,
    pub power_profiles_available: bool,
    pub tuned_installed: bool,
    pub has_input_group: bool,
    pub can_read_input_events: bool,
    pub uinput_writable: bool,
    pub intel_pstate_max_perf_present: bool,
    pub intel_pstate_max_perf_writable: bool,
    pub wpctl_installed: bool,
    pub playerctl_installed: bool,
    pub easyeffects_installed: bool,
    pub sensor_proxy_dbus_available: bool,
    pub monitor_sensor_installed: bool,
    pub wpctl_install_cmd: String,
    pub playerctl_install_cmd: String,
    pub easyeffects_install_cmd: String,
    pub sensor_proxy_install_cmd: String,
}

/// Privacy-safe system environment metadata included in copied diagnostic reports.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DiagnosticEnvInfo {
    pub app_version: String,
    pub product_name: String,
    pub board_name: String,
    pub bios_version: String,
    pub kernel: String,
    pub os_name: String,
    pub desktop: String,
    pub session_type: String,
}

/// Extracts `PRETTY_NAME` from `/etc/os-release` content.
pub fn parse_os_release_pretty_name(raw: &str) -> Option<String> {
    for line in raw.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("PRETTY_NAME=") {
            let cleaned = val.trim().trim_matches('"').trim_matches('\'');
            if !cleaned.is_empty() {
                return Some(cleaned.to_string());
            }
        }
    }
    None
}

fn read_sys_trimmed(path: &str) -> String {
    std::fs::read_to_string(path)
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown".to_string())
}

fn collect_env_info() -> DiagnosticEnvInfo {
    let os_name = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|s| parse_os_release_pretty_name(&s))
        .unwrap_or_else(|| "Linux".to_string());

    DiagnosticEnvInfo {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        product_name: read_sys_trimmed(sys_paths::SYS_PRODUCT_NAME),
        board_name: read_sys_trimmed(sys_paths::SYS_BOARD_NAME),
        bios_version: read_sys_trimmed(sys_paths::SYS_BIOS_VERSION),
        kernel: read_sys_trimmed("/proc/sys/kernel/osrelease"),
        os_name,
        desktop: std::env::var("XDG_CURRENT_DESKTOP")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Unknown".to_string()),
        session_type: std::env::var("XDG_SESSION_TYPE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Unknown".to_string()),
    }
}

/// Formats a privacy-safe multi-line plain-text diagnostic report for bug reports.
pub fn format_diagnostic_report(env: &DiagnosticEnvInfo, items: &[DiagnosticItem]) -> String {
    let mut out = String::new();
    out.push_str(&format!("Ayuz Diagnostic Report (v{})\n", env.app_version));
    out.push_str(&format!("Product: {} ({})\n", env.product_name, env.board_name));
    out.push_str(&format!("BIOS: {}\n", env.bios_version));
    out.push_str(&format!("OS: {}\n", env.os_name));
    out.push_str(&format!("Kernel: {}\n", env.kernel));
    out.push_str(&format!("Desktop: {} ({})\n", env.desktop, env.session_type));
    out.push_str("\nChecks:\n");
    for item in items {
        let badge = if item.ok { "OK" } else { "WARN" };
        out.push_str(&format!("- [{badge}] {}: {}\n", item.title, item.status_text));
    }
    out
}

/// UI-ready row data for a single diagnostic check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticItem {
    pub id: &'static str,
    pub title: String,
    pub status_text: String,
    pub ok: bool,
    pub fix_command: Option<String>,
}

/// Converts raw system probe flags into localized diagnostic rows and exact fix commands.
pub fn build_diagnostic_items(probe: &DiagnosticProbe) -> Vec<DiagnosticItem> {
    let mut items = Vec::with_capacity(9);

    items.push(DiagnosticItem {
        id: "asusd",
        title: t!("diagnostics_item_asusd").to_string(),
        status_text: if probe.asusd_available {
            t!("diagnostics_status_active").to_string()
        } else {
            t!("diagnostics_status_asusd_inactive").to_string()
        },
        ok: probe.asusd_available,
        fix_command: (!probe.asusd_available)
            .then(|| "sudo systemctl enable --now asusd".to_string()),
    });

    let pp_fix = if probe.tuned_installed {
        "sudo systemctl enable --now tuned-ppd"
    } else {
        "sudo systemctl enable --now power-profiles-daemon"
    };
    items.push(DiagnosticItem {
        id: "power-profiles",
        title: t!("diagnostics_item_power_profiles").to_string(),
        status_text: if probe.power_profiles_available {
            t!("diagnostics_status_active").to_string()
        } else {
            t!("diagnostics_status_power_profiles_inactive").to_string()
        },
        ok: probe.power_profiles_available,
        fix_command: (!probe.power_profiles_available).then(|| pp_fix.to_string()),
    });

    let input_ok = probe.has_input_group && probe.can_read_input_events;
    let (input_status, input_fix) = if input_ok {
        (t!("diagnostics_status_ready").to_string(), None)
    } else if probe.has_input_group {
        (
            t!("diagnostics_status_input_relogin").to_string(),
            Some("sudo usermod -aG input $USER".to_string()),
        )
    } else {
        (
            t!("diagnostics_status_input_missing").to_string(),
            Some("sudo usermod -aG input $USER".to_string()),
        )
    };
    items.push(DiagnosticItem {
        id: "input",
        title: t!("diagnostics_item_input").to_string(),
        status_text: input_status,
        ok: input_ok,
        fix_command: input_fix,
    });

    items.push(DiagnosticItem {
        id: "uinput",
        title: t!("diagnostics_item_uinput").to_string(),
        status_text: if probe.uinput_writable {
            t!("diagnostics_status_writable").to_string()
        } else {
            t!("diagnostics_status_uinput_denied").to_string()
        },
        ok: probe.uinput_writable,
        fix_command: (!probe.uinput_writable).then(|| UINPUT_UDEV_FIX_CMD.to_string()),
    });

    if probe.intel_pstate_max_perf_present {
        items.push(DiagnosticItem {
            id: "cpu-max-perf",
            title: t!("diagnostics_item_cpu_max_perf").to_string(),
            status_text: if probe.intel_pstate_max_perf_writable {
                t!("diagnostics_status_writable").to_string()
            } else {
                t!("diagnostics_status_cpu_max_perf_denied").to_string()
            },
            ok: probe.intel_pstate_max_perf_writable,
            fix_command: (!probe.intel_pstate_max_perf_writable)
                .then(|| CPU_TMPFILES_FIX_CMD.to_string()),
        });
    }

    items.push(DiagnosticItem {
        id: "wpctl",
        title: t!("diagnostics_item_wpctl").to_string(),
        status_text: if probe.wpctl_installed {
            t!("diagnostics_status_installed").to_string()
        } else {
            t!("diagnostics_status_missing").to_string()
        },
        ok: probe.wpctl_installed,
        fix_command: (!probe.wpctl_installed).then(|| probe.wpctl_install_cmd.clone()),
    });

    items.push(DiagnosticItem {
        id: "playerctl",
        title: t!("diagnostics_item_playerctl").to_string(),
        status_text: if probe.playerctl_installed {
            t!("diagnostics_status_installed").to_string()
        } else {
            t!("diagnostics_status_missing").to_string()
        },
        ok: probe.playerctl_installed,
        fix_command: (!probe.playerctl_installed).then(|| probe.playerctl_install_cmd.clone()),
    });

    items.push(DiagnosticItem {
        id: "easyeffects",
        title: t!("diagnostics_item_easyeffects").to_string(),
        status_text: if probe.easyeffects_installed {
            t!("diagnostics_status_installed").to_string()
        } else {
            t!("diagnostics_status_missing").to_string()
        },
        ok: probe.easyeffects_installed,
        fix_command: (!probe.easyeffects_installed)
            .then(|| probe.easyeffects_install_cmd.clone()),
    });

    let (sensor_status, sensor_fix) = if probe.sensor_proxy_dbus_available {
        (t!("diagnostics_status_active").to_string(), None)
    } else if probe.monitor_sensor_installed {
        (
            t!("diagnostics_status_service_inactive").to_string(),
            Some("sudo systemctl enable --now iio-sensor-proxy".to_string()),
        )
    } else {
        (
            t!("diagnostics_status_missing").to_string(),
            Some(probe.sensor_proxy_install_cmd.clone()),
        )
    };
    items.push(DiagnosticItem {
        id: "iio-sensor-proxy",
        title: t!("diagnostics_item_sensor_proxy").to_string(),
        status_text: sensor_status,
        ok: probe.sensor_proxy_dbus_available,
        fix_command: sensor_fix,
    });

    items
}

async fn run_probe() -> (DiagnosticProbe, DiagnosticEnvInfo) {
    let (
        asusd_available,
        power_profiles_available,
        sensor_proxy_dbus_available,
        wpctl_installed,
        playerctl_installed,
        easyeffects_installed,
        monitor_sensor_installed,
        tuned_installed,
    ) = tokio::join!(
        async {
            tokio::time::timeout(Duration::from_secs(3), dbus::check_asusd_available())
                .await
                .unwrap_or(false)
        },
        async {
            tokio::time::timeout(
                Duration::from_secs(3),
                dbus::check_power_profiles_available(),
            )
            .await
            .unwrap_or(false)
        },
        async {
            tokio::time::timeout(Duration::from_secs(3), check_sensor_proxy_available())
                .await
                .unwrap_or(false)
        },
        commands::which_exists("wpctl"),
        commands::which_exists("playerctl"),
        commands::which_exists("easyeffects"),
        commands::which_exists("monitor-sensor"),
        commands::which_exists("tuned-adm"),
    );

    tokio::task::spawn_blocking(move || {
        let probe = DiagnosticProbe {
            asusd_available,
            power_profiles_available,
            tuned_installed,
            has_input_group: sys_paths::has_input_group(),
            can_read_input_events: sys_paths::can_read_any_input_event(),
            uinput_writable: sys_paths::is_path_writable(Path::new(sys_paths::DEV_UINPUT)),
            intel_pstate_max_perf_present: Path::new(sys_paths::SYS_INTEL_MAX_PERF_PCT).exists(),
            intel_pstate_max_perf_writable: sys_paths::is_path_writable(Path::new(
                sys_paths::SYS_INTEL_MAX_PERF_PCT,
            )),
            wpctl_installed,
            playerctl_installed,
            easyeffects_installed,
            sensor_proxy_dbus_available,
            monitor_sensor_installed,
            wpctl_install_cmd: sys_paths::package_install_command(
                "wireplumber",
                "wireplumber",
                "wireplumber",
            ),
            playerctl_install_cmd: sys_paths::package_install_command(
                "playerctl",
                "playerctl",
                "playerctl",
            ),
            easyeffects_install_cmd: sys_paths::package_install_command(
                "easyeffects",
                "easyeffects",
                "easyeffects",
            ),
            sensor_proxy_install_cmd: sys_paths::package_install_command(
                "iio-sensor-proxy",
                "iio-sensor-proxy",
                "iio-sensor-proxy",
            ),
        };
        let env = collect_env_info();
        (probe, env)
    })
    .await
    .unwrap_or((
        DiagnosticProbe {
            asusd_available,
            power_profiles_available,
            tuned_installed,
            has_input_group: false,
            can_read_input_events: false,
            uinput_writable: false,
            intel_pstate_max_perf_present: false,
            intel_pstate_max_perf_writable: false,
            wpctl_installed,
            playerctl_installed,
            easyeffects_installed,
            sensor_proxy_dbus_available,
            monitor_sensor_installed,
            wpctl_install_cmd: "sudo dnf install -y wireplumber".to_string(),
            playerctl_install_cmd: "sudo dnf install -y playerctl".to_string(),
            easyeffects_install_cmd: "sudo dnf install -y easyeffects".to_string(),
            sensor_proxy_install_cmd: "sudo dnf install -y iio-sensor-proxy".to_string(),
        },
        DiagnosticEnvInfo::default(),
    ))
}

pub struct DiagnosticsModel {
    items: Vec<DiagnosticItem>,
    rows: Vec<adw::ActionRow>,
    report_text: String,
    refreshing: bool,
}

#[derive(Debug)]
pub enum DiagnosticsMsg {
    Refresh,
    CopyReport,
}

#[derive(Debug)]
pub enum DiagnosticsOutput {
    Toast(String),
}

#[derive(Debug)]
pub enum DiagnosticsCommandOutput {
    Probed {
        items: Vec<DiagnosticItem>,
        env_info: DiagnosticEnvInfo,
    },
}

impl DiagnosticsModel {
    fn rebuild_rows(&mut self, root: &adw::PreferencesGroup, sender: &ComponentSender<Self>) {
        for row in self.rows.drain(..) {
            root.remove(&row);
        }

        for item in &self.items {
            let row = adw::ActionRow::new();
            row.set_title(&gtk::glib::markup_escape_text(&item.title));

            let subtitle = match &item.fix_command {
                Some(cmd) => format!("{} — {}", item.status_text, cmd),
                None => item.status_text.clone(),
            };
            row.set_subtitle(&gtk::glib::markup_escape_text(&subtitle));

            let status_icon = gtk::Image::from_icon_name(if item.ok {
                "emblem-ok-symbolic"
            } else {
                "dialog-warning-symbolic"
            });
            status_icon.set_valign(gtk::Align::Center);
            if item.ok {
                status_icon.add_css_class("success");
            } else {
                status_icon.add_css_class("warning");
            }
            row.add_prefix(&status_icon);

            if let Some(cmd) = item.fix_command.clone() {
                let copy_btn = gtk::Button::from_icon_name("edit-copy-symbolic");
                copy_btn.add_css_class("flat");
                copy_btn.set_valign(gtk::Align::Center);
                copy_btn.set_tooltip_text(Some(&t!("diagnostics_copy_tooltip")));
                let sender_c = sender.clone();
                copy_btn.connect_clicked(move |btn| {
                    btn.clipboard().set_text(&cmd);
                    let _ = sender_c.output(DiagnosticsOutput::Toast(
                        t!("diagnostics_copied_toast").to_string(),
                    ));
                });
                row.add_suffix(&copy_btn);
            }

            root.add(&row);
            self.rows.push(row);
        }
    }

    fn spawn_probe(sender: &ComponentSender<Self>) {
        sender.command(|out, shutdown| {
            shutdown
                .register(async move {
                    let (probe, env_info) = run_probe().await;
                    let items = build_diagnostic_items(&probe);
                    out.emit(DiagnosticsCommandOutput::Probed { items, env_info });
                })
                .drop_on_shutdown()
        });
    }
}

#[relm4::component(pub)]
impl Component for DiagnosticsModel {
    type Init = ();
    type Input = DiagnosticsMsg;
    type Output = DiagnosticsOutput;
    type CommandOutput = DiagnosticsCommandOutput;

    view! {
        #[root]
        adw::PreferencesGroup {
            set_title: &gtk::glib::markup_escape_text(&t!("diagnostics_group_title")),
            set_description: Some(&t!("diagnostics_group_desc")),

            #[wrap(Some)]
            set_header_suffix = &gtk::Box {
                set_orientation: gtk::Orientation::Horizontal,
                set_spacing: 4,
                set_valign: gtk::Align::Center,

                append = &gtk::Button {
                    set_icon_name: "edit-copy-symbolic",
                    add_css_class: "flat",
                    set_tooltip_text: Some(&t!("diagnostics_copy_report_tooltip")),
                    #[watch]
                    set_sensitive: !model.items.is_empty(),
                    connect_clicked => DiagnosticsMsg::CopyReport,
                },

                append = &gtk::Button {
                    set_icon_name: "view-refresh-symbolic",
                    add_css_class: "flat",
                    set_tooltip_text: Some(&t!("diagnostics_refresh_tooltip")),
                    #[watch]
                    set_sensitive: !model.refreshing,
                    connect_clicked => DiagnosticsMsg::Refresh,
                },
            },
        }
    }

    fn init(
        _init: Self::Init,
        _root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        let model = DiagnosticsModel {
            items: Vec::new(),
            rows: Vec::new(),
            report_text: String::new(),
            refreshing: true,
        };
        let widgets = view_output!();
        Self::spawn_probe(&sender);
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: DiagnosticsMsg, sender: ComponentSender<Self>, root: &Self::Root) {
        match msg {
            DiagnosticsMsg::Refresh => {
                if self.refreshing {
                    return;
                }
                self.refreshing = true;
                Self::spawn_probe(&sender);
            }
            DiagnosticsMsg::CopyReport => {
                if !self.report_text.is_empty() {
                    root.clipboard().set_text(&self.report_text);
                    let _ = sender.output(DiagnosticsOutput::Toast(
                        t!("diagnostics_report_copied_toast").to_string(),
                    ));
                }
            }
        }
    }

    fn update_cmd(
        &mut self,
        msg: DiagnosticsCommandOutput,
        sender: ComponentSender<Self>,
        root: &Self::Root,
    ) {
        match msg {
            DiagnosticsCommandOutput::Probed { items, env_info } => {
                self.refreshing = false;
                self.report_text = format_diagnostic_report(&env_info, &items);
                self.items = items;
                self.rebuild_rows(root, &sender);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_diagnostic_items_all_ok_has_no_fix_commands() {
        let probe = DiagnosticProbe {
            asusd_available: true,
            power_profiles_available: true,
            tuned_installed: true,
            has_input_group: true,
            can_read_input_events: true,
            uinput_writable: true,
            intel_pstate_max_perf_present: true,
            intel_pstate_max_perf_writable: true,
            wpctl_installed: true,
            playerctl_installed: true,
            easyeffects_installed: true,
            sensor_proxy_dbus_available: true,
            monitor_sensor_installed: true,
            wpctl_install_cmd: "sudo dnf install -y wireplumber".to_string(),
            playerctl_install_cmd: "sudo dnf install -y playerctl".to_string(),
            easyeffects_install_cmd: "sudo dnf install -y easyeffects".to_string(),
            sensor_proxy_install_cmd: "sudo dnf install -y iio-sensor-proxy".to_string(),
        };
        let items = build_diagnostic_items(&probe);
        assert_eq!(items.len(), 9);
        assert!(items.iter().all(|item| item.ok && item.fix_command.is_none()));
    }

    #[test]
    fn test_build_diagnostic_items_omits_cpu_max_perf_when_absent() {
        let probe = DiagnosticProbe {
            asusd_available: true,
            power_profiles_available: true,
            tuned_installed: false,
            has_input_group: true,
            can_read_input_events: true,
            uinput_writable: true,
            intel_pstate_max_perf_present: false,
            intel_pstate_max_perf_writable: false,
            wpctl_installed: true,
            playerctl_installed: true,
            easyeffects_installed: true,
            sensor_proxy_dbus_available: true,
            monitor_sensor_installed: true,
            wpctl_install_cmd: "sudo dnf install -y wireplumber".to_string(),
            playerctl_install_cmd: "sudo dnf install -y playerctl".to_string(),
            easyeffects_install_cmd: "sudo dnf install -y easyeffects".to_string(),
            sensor_proxy_install_cmd: "sudo dnf install -y iio-sensor-proxy".to_string(),
        };
        let items = build_diagnostic_items(&probe);
        assert_eq!(items.len(), 8);
        assert!(items.iter().all(|item| item.id != "cpu-max-perf"));
    }

    #[test]
    fn test_build_diagnostic_items_reports_exact_fix_commands() {
        let probe = DiagnosticProbe {
            asusd_available: false,
            power_profiles_available: false,
            tuned_installed: true,
            has_input_group: true,
            can_read_input_events: false,
            uinput_writable: false,
            intel_pstate_max_perf_present: true,
            intel_pstate_max_perf_writable: false,
            wpctl_installed: false,
            playerctl_installed: false,
            easyeffects_installed: false,
            sensor_proxy_dbus_available: false,
            monitor_sensor_installed: true,
            wpctl_install_cmd: "sudo dnf install -y wireplumber".to_string(),
            playerctl_install_cmd: "sudo dnf install -y playerctl".to_string(),
            easyeffects_install_cmd: "sudo dnf install -y easyeffects".to_string(),
            sensor_proxy_install_cmd: "sudo dnf install -y iio-sensor-proxy".to_string(),
        };
        let items = build_diagnostic_items(&probe);
        assert_eq!(items.len(), 9);
        assert!(items.iter().all(|item| !item.ok));

        assert_eq!(
            items[0].fix_command.as_deref(),
            Some("sudo systemctl enable --now asusd")
        );
        assert_eq!(
            items[1].fix_command.as_deref(),
            Some("sudo systemctl enable --now tuned-ppd")
        );
        assert_eq!(
            items[2].fix_command.as_deref(),
            Some("sudo usermod -aG input $USER")
        );
        assert_eq!(
            items[3].fix_command.as_deref(),
            Some(UINPUT_UDEV_FIX_CMD)
        );
        assert_eq!(
            items[4].fix_command.as_deref(),
            Some(CPU_TMPFILES_FIX_CMD)
        );
        assert_eq!(
            items[5].fix_command.as_deref(),
            Some("sudo dnf install -y wireplumber")
        );
        assert_eq!(
            items[6].fix_command.as_deref(),
            Some("sudo dnf install -y playerctl")
        );
        assert_eq!(
            items[7].fix_command.as_deref(),
            Some("sudo dnf install -y easyeffects")
        );
        assert_eq!(
            items[8].fix_command.as_deref(),
            Some("sudo systemctl enable --now iio-sensor-proxy")
        );
    }

    #[test]
    fn test_build_diagnostic_items_requires_input_group_even_if_some_event_readable() {
        let probe = DiagnosticProbe {
            asusd_available: true,
            power_profiles_available: true,
            tuned_installed: false,
            has_input_group: false,
            can_read_input_events: true,
            uinput_writable: true,
            intel_pstate_max_perf_present: false,
            intel_pstate_max_perf_writable: false,
            wpctl_installed: true,
            playerctl_installed: true,
            easyeffects_installed: true,
            sensor_proxy_dbus_available: true,
            monitor_sensor_installed: true,
            wpctl_install_cmd: "sudo dnf install -y wireplumber".to_string(),
            playerctl_install_cmd: "sudo dnf install -y playerctl".to_string(),
            easyeffects_install_cmd: "sudo dnf install -y easyeffects".to_string(),
            sensor_proxy_install_cmd: "sudo dnf install -y iio-sensor-proxy".to_string(),
        };
        let items = build_diagnostic_items(&probe);
        let input_item = items.iter().find(|i| i.id == "input").unwrap();
        assert!(!input_item.ok);
        assert_eq!(
            input_item.fix_command.as_deref(),
            Some("sudo usermod -aG input $USER")
        );
    }

    #[test]
    fn test_parse_os_release_pretty_name_and_report() {
        assert_eq!(
            parse_os_release_pretty_name("NAME=\"Fedora Linux\"\nPRETTY_NAME=\"Fedora Linux 45\"\n"),
            Some("Fedora Linux 45".to_string())
        );
        assert_eq!(parse_os_release_pretty_name("ID=fedora\n"), None);

        let env = DiagnosticEnvInfo {
            app_version: "1.4.0".to_string(),
            product_name: "ASUS Zenbook 14 UX3405CA".to_string(),
            board_name: "UX3405CA".to_string(),
            bios_version: "UX3405CA.316".to_string(),
            kernel: "7.3.9-300.fc45.x86_64".to_string(),
            os_name: "Fedora Linux 45".to_string(),
            desktop: "GNOME".to_string(),
            session_type: "wayland".to_string(),
        };
        let items = vec![
            DiagnosticItem {
                id: "asusd",
                title: "asusd Daemon".to_string(),
                status_text: "Active and reachable".to_string(),
                ok: true,
                fix_command: None,
            },
            DiagnosticItem {
                id: "wpctl",
                title: "wpctl".to_string(),
                status_text: "Not installed".to_string(),
                ok: false,
                fix_command: Some("sudo dnf install -y wireplumber".to_string()),
            },
        ];

        let report = format_diagnostic_report(&env, &items);
        assert!(report.contains("Ayuz Diagnostic Report (v1.4.0)"));
        assert!(report.contains("Product: ASUS Zenbook 14 UX3405CA (UX3405CA)"));
        assert!(report.contains("- [OK] asusd Daemon: Active and reachable"));
        assert!(report.contains("- [WARN] wpctl: Not installed"));
    }
}
