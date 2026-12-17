# ASUS Zenbook 14 OLED (UX3405CA) & Fedora 44 / 45 GNOME Wayland Support

Technical reference for the `scatolo/Ayuz` fork (`1.4.0`), documenting how Ayuz adapts to **ASUS Zenbook 14 OLED (UX3405CA)** on **Fedora 44 / 45 · GNOME (Wayland)** (GNOME 48–51) and how automated releases are built.

---

## 1. Feature & Compatibility Matrix (UX3405CA · Fedora 44 / 45 GNOME Wayland)

| Page | Feature | Status on UX3405CA / Fedora 44–45 GNOME | Backend / Notes |
| --- | --- | --- | --- |
| **Home** | Device info & telemetry | Supported | Dynamic sysfs discovery in `src/sys_paths.rs` (battery + ETA, CPU temp, RAM, zero-fork `libc::statvfs` disk usage, and `acpi_fan` + `asus` fan RPM); serial reveal uses `pkexec cat` |
| **Home** | Profiles | Supported | Persisted in `~/.config/ayuz/config.json`; optional AC/Battery automatic profile switching (`power_auto.rs`) |
| **Display** | Refresh Rate (60 / 120 Hz) | Supported | Per-profile & live `2880×1800` refresh rate switching via `org.gnome.Mutter.DisplayConfig` (`gnome_display.rs`) |
| **Display** | OLED Flicker-Free Dimming | Disabled (KDE only) | Requires KDE + `kscreen-doctor` |
| **Display** | Color Gamut | **Excluded from scope** (KDE only) | Requires KDE + `kscreen-doctor`; intentionally not ported to GNOME |
| **Display** | Target Mode | Disabled (KDE only) | Requires KWin `diminactive` + `kwriteconfig6` / `qdbus` |
| **Display** | OLED Pixel Refresh | Disabled (KDE only) | Uses KDE `kwriteconfig6` (`powermanagementprofilesrc`) |
| **Display** | Panel Auto-Hide & Transparency | Disabled (KDE / COSMIC only) | Uses KDE `qdbus` (`org.kde.plasmashell`) or `cosmic_panel.rs` |
| **Display** | GNOME OLED Care (Screen Blank, Adaptive Brightness, Idle Dim) | Supported | Controls GNOME `idle-delay`, `ambient-enabled`, and `idle-dim` via `gsettings` |
| **Keyboard** | Keyboard Backlight Level (`0–3`) | Supported | Manual live slider + per-profile preset via `org.freedesktop.UPower.KbdBacklight` (`backlight_level.rs`), synced with `Fn+F4` |
| **Keyboard** | Auto Backlight | Optional | Requires `iio-sensor-proxy` (`net.hadess.SensorProxy`); checks `logind` lock state |
| **Keyboard** | Backlight Idle | Optional | Uses `org.gnome.Mutter.IdleMonitor` on GNOME Wayland (or `swayidle` on other compositors) + UPower `KbdBacklight` |
| **Keyboard** | FN Key Mode | Optional (Fedora `grubby`) | Checks `grubby`; updates `asus_wmi.fnlock_default` via `pkexec grubby` (reboot required) |
| **Keyboard** | FN+F Fan Hotkey & OSD | Optional | Requires `asusd` + `input` group; `fan_hotkey.rs` listens for keycodes `204`, `425`, `467`, `482`; `fan_osd.rs` falls back from `gtk4-layer-shell` to an undecorated `gtk::Window` on GNOME Wayland |
| **Aura** | RGB Keyboard Lighting | Hardware-dependent | Probes `xyz.ljones.Aura` via `asusd` `ObjectManager`; shows info banner if no Aura RGB device is exposed |
| **AniMatrix** | Lid LED Matrix | Grayed out (ROG only) | Checks `/sys/class/dmi/id/board_name` for ROG AniMatrix models (`GA401*`, `GA402*`, `GU604V`, `G635L`, `G835L`) |
| **Touchpad** | Touchpad Toggle | Supported | `gsettings set org.gnome.desktop.peripherals.touchpad send-events` (`touchpad_ctl.rs`), 10s safety revert |
| **Touchpad** | Smart Gestures | Supported | Requires `playerctl` on `$PATH` (UI gate in `gestures.rs`) + `input` group; uses `wpctl` (PipeWire) and GNOME D-Bus brightness |
| **Touchpad** | While Typing | Supported | `disable_gestures` requires `input` group (`typing_watch.rs`); `disable_touchpad` also uses `gsettings` (`touchpad_ctl.rs`) |
| **Touchpad** | NumberPad | **SKU-dependent** | Maintainer's UX3405CA SKU has no physical/digital NumberPad LEDs; `UX3405` DMI override (`UX3405MA_5X4` 5×4) applies if LED hardware is present |
| **Audio** | Volume, Boost & Mic Mute | Supported | Reads/sets `@DEFAULT_AUDIO_SINK@` (0–150%) and `@DEFAULT_AUDIO_SOURCE@` (synced with `platform::micmute` F9 LED) via `wpctl`; `pactl subscribe` or visibility-gated `wpctl` polling when `pactl` is absent |
| **Audio** | Sound Profiles | Optional | Requires `easyeffects`; auto-detects EasyEffects 7.x (`~/.config/easyeffects/output` + `--gapplication-service` on Fedora 44) vs 8.x (`$XDG_DATA_HOME/easyeffects/output` / `~/.local/share/easyeffects/output` + `--service-mode` on Fedora 45) |
| **System** | Battery Care, ETA & Persistent 24h Full Charge | Supported / Optional | Charge limit (`60%`/`80%`/`100%`) requires `asusd`; wall-clock 24h full-charge deadline persists across suspend/restart in `config.json`; battery ETA & health read sysfs directly |
| **System** | Fan Profiles, Live RPM & Intel `max_perf_pct` | Optional / Supported | Fan modes require `asusd` (`xyz.ljones.Platform`, 2-way synced with `tuned-ppd`); live fan RPM reads `acpi_fan` + `asus`; per-profile Intel P-State `max_perf_pct` uses `systemd-tmpfiles` (`input` group) |
| **System** | ASUS Firmware Attributes & Diagnostics | Supported | Dynamic read/write discovery via `xyz.ljones.AsusArmoury` (`armoury.rs`) and live dependency/permission checks + copyable report (`diagnostics.rs`) |
| **System** | Deep Sleep (`s2idle` / `deep`) | Firmware-dependent | Reads `/sys/power/mem_sleep` directly (enabled only if `deep` is advertised); writes via `pkexec tee` |
| **System** | GPU Mode / APU Mem | Optional / Hardware-dependent | `supergfxd` (`org.supergfxctl.Daemon`) / `asusd` (`xyz.ljones.AsusArmoury`) |

---

## 2. UX3405CA Port Implementation Details

### 2.1 Dynamic Sysfs Telemetry (`src/sys_paths.rs`, `src/components/home.rs`)

- **Battery discovery & ETA**: `find_battery_capacity_paths()` scans `/sys/class/power_supply/*` (sorted) for entries whose `type` file equals `Battery` (case-insensitive) and includes a `capacity` file, ignoring `Mains` and `USB` supplies and averaging across discovered batteries (`aggregate_battery_percentage()`). `parse_battery_dir()` computes discharge/charge-to-limit ETA (`time_remaining_mins`) from `energy_now` / `energy_full` / `power_now` (with `charge_*`/`current_now` fallback) and `charge_control_end_threshold`.
- **Disk & Mic-Mute LED telemetry**: `read_root_disk_usage_percent()` queries `libc::statvfs` directly (no `df` subprocess forks), and `read_micmute_led_state()` reads `/sys/class/leds/platform::micmute/brightness` alongside `wpctl`.
- **CPU temperature discovery**: `find_cpu_temp_path()` scans `/sys/class/hwmon/*` (sorted) for `name` matching `coretemp` (Intel Core Ultra on UX3405CA), `k10temp`, `zenpower`, or containing `cpu`. It prefers `temp1_input`, falls back to the first `temp*_input`, and finally falls back to `/sys/class/thermal/thermal_zone0/temp`.
- **Fan RPM discovery**: `read_fan_rpm_telemetry()` scans `/sys/class/hwmon/*` (sorted) for `asus` / `asus_custom_fan_curve` / `asus-nb-wmi` and `acpi_fan`. Disabled secondary channels (`fan2_input == 0` with `pwm2_enable == "0"`) on single-fan SKUs like UX3405CA are ignored, and `acpi_fan` (`PNP0C0B:00`) overrides the primary fan with 1-RPM precision when reporting `> 0`.

### 2.2 Smart Gestures on GNOME Wayland (`src/services/edge_gestures.rs`, `src/services/gnome_brightness.rs`)

- **Edge-zone exit cancellation**: Once classified into `LeftEdge`, `RightEdge`, or `TopEdge`, dragging the finger back into the center of the touchpad past `EDGE_EXIT_HYSTERESIS` cancels the gesture into `GestureState::Other`, preventing normal cursor movement that starts near an edge from triggering volume or brightness changes across the pad.

- **Left edge (Volume)**: `adjust_volume()` checks `/usr/bin/wpctl` (or `wpctl` on `$PATH`) via `OnceLock` and uses PipeWire (`wpctl set-mute` / `set-volume @DEFAULT_AUDIO_SINK@ 5%+/-`), falling back to `pactl`.
- **Right edge (Screen Brightness)**: When `is_gnome_desktop()` is true, `gnome_brightness::adjust_brightness_relative(delta)` runs on the session D-Bus:
  1. Tries `org.gnome.SettingsDaemon.Power.Screen` (`StepUp` / `StepDown`, then `Brightness` property).
  2. Falls back to `org.gnome.Mutter.DisplayConfig` (`Backlight` property + `SetBacklight(serial, connector, next)`), which handles GNOME 47+ Wayland (including Fedora 44 / 45). `calculate_next_backlight()` computes a proportional step across the hardware span (e.g., `4..496` on UX3405CA) with a minimum 1-unit change when `delta_percent != 0`.
  3. Falls back to `brightnessctl set 5%+/-` if D-Bus calls fail.
- **Top edge (Media)**: Calls `playerctl previous` / `playerctl next`.
- **UI gating (`src/components/touchpad/gestures.rs`)**: `brightnessctl_available` is treated as satisfied when `is_gnome_desktop() || is_kde_desktop() || which_exists("brightnessctl")`, so GNOME Wayland users do not need `brightnessctl` installed to enable Smart Gestures (only `playerctl` is checked as a CLI dependency, plus the `input` group at runtime to read `/dev/input/event*`).

### 2.3 NumberPad & Touchpad-Only UX3405CA SKUs (`src/services/numberpad.rs`, `src/services/numberpad_layouts.rs`)

- `numberpad_layouts::for_product()` matches DMI `product_name` substrings (`"UX3405"`, `"UM3402"`, `"B3302"`) to `UX3405MA_5X4` (5 columns × 4 rows, stacked `Backspace` in rows 0–1 col 4, `Shift+5` macro for `%`), defaulting all other laptops to `UNIVERSAL_4X4`.
- Some UX3405CA SKUs have a standard touchpad **without** physical or digital NumberPad LED hardware, even though the `ASUP*` touchpad controller appears on an I2C bus in `/proc/bus/input/devices`.
  - On touchpad-only SKUs, users only need `sudo usermod -aG input $USER` for **Smart Gestures** and **While Typing**.
  - Neither `i2c-dev` nor the `i2c` group is needed unless the touchpad physically includes the LED NumberPad grid; any `/dev/i2c-*` warning on the NumberPad row is harmless and does not affect gestures or palm rejection.

---

## 3. Automated CI & Packaging Pipeline (`.github/workflows/release.yml`)

Every push to `main`, push of a `v*` tag, or manual `workflow_dispatch` runs:

1. **`prepare`**: Reads `package.version` from `Cargo.toml` (or strips `v` from tag ref), sets `tag=v<version>`, and determines `should_release`:
   - On tag push: always releases.
   - On `main` push: releases if tag `v<version>` does not yet exist on `origin`.
   - On `workflow_dispatch`: releases if `force_release == true`, tag is missing, or GitHub Release is missing.
2. **`check`** (`quay.io/fedora/fedora:44` and `quay.io/fedora/fedora:45` matrix): Installs GTK4/Libadwaita/LayerShell/D-Bus devel packages + Rust stable (`clippy`) and runs:
   - `cargo test --locked`
   - `cargo clippy --all-targets --locked`
3. **Package builds** (gated on `should_release == 'true'` and `check`):
   - `build-rpm` (`quay.io/fedora/fedora:44` and `quay.io/fedora/fedora:45` matrix): Installs `rpm-build` so `cargo-generate-rpm` uses `/usr/lib/rpm/find-requires` (direct `DT_NEEDED` dependencies instead of transitive `ldd` fallback), runs `cargo build --release --locked`, `strip -s target/release/ayuz`, `cargo generate-rpm -s "version = \"${PKG_VERSION//-/+}\"" -s "release = \"1.fc${FEDORA_VERSION}\""`, and verifies via `rpm -qpR` that `libcbor` is absent from `Requires`.
   - `build-deb` (`ubuntu:26.04`): `cargo build --release --locked`, `cargo deb --no-build --deb-version "${PKG_VERSION//-/+}-1"`
   - `build-appimage` (`ubuntu:26.04`): `cargo build --release --locked`, `VERSION="${PKG_VERSION}" ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 cargo appimage`
4. **`release`**: Downloads all four artifacts (`fc44` RPM, `fc45` RPM, DEB, AppImage) and creates/updates the GitHub Release and tag via `softprops/action-gh-release@v2`.
