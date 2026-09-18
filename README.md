<h1 align="center">Razer Blade Control</h1>

<p align="center">
  Native Razer Blade firmware, cooling, battery, and display controls for Omarchy
</p>

<p align="center">
  <a href="https://omarchy.org"><img alt="Omarchy 4" src="https://img.shields.io/badge/Omarchy-4.0-8bd450?style=flat-square&labelColor=111111"></a>
  <a href="LICENSE"><img alt="GPL-2.0 license" src="https://img.shields.io/badge/license-GPL--2.0-f5f5f5?style=flat-square&labelColor=111111"></a>
</p>

<p align="center">
  <img src="preview.png" width="430" alt="Razer Blade Control showing firmware power, cooling, display refresh, and battery health controls in the Omarchy bar">
</p>

Razer Blade Control puts the laptop's Blade-specific controls in one Omarchy
panel: firmware power profiles, fan mode, Battery Health Optimizer, internal
display refresh, and optional AC/battery automation.

It deliberately leaves keyboard RGB, keyboard brightness, and lid-logo lighting
to [Polychromatic](https://polychromatic.app/). Blade firmware profiles also
remain independent of Omarchy's operating-system power profile.

## Compatibility

- Razer Blade 15 (2023), USB ID `1532:029e`
- x86_64 Omarchy 4 with Quickshell and `hyprctl`

The udev rule and hardware protocol are restricted to that exact Blade model.
Other Razer laptops are not supported by this release.

## Install

```bash
omarchy pkg add omarchy-razer-blade
omarchy plugin add https://github.com/luxore/omarchy-razer-blade.git --enable --yes
```

The Arch package builds the runtime from the same versioned source and installs
it with the device-specific udev rule. Pacman owns both system files. The
Omarchy plugin remains unprivileged and installs no daemon, service, boot hook,
Polkit policy, or sudoers rule.

The matched USB device also exposes the Blade's internal keyboard interfaces.
The udev rule therefore lets software in the active local session read and
write those hidraw interfaces. This is the access model used by OpenRazer,
narrowed here to one Razer product ID.

## Controls

| Control | Behavior |
| --- | --- |
| Blade performance | Balanced, Gaming, Creator, or Silent firmware profile |
| Cooling | Firmware-managed Auto or a verified 5000 RPM Max setpoint for both zones |
| Internal display | Any native-resolution refresh rate reported by Hyprland |
| Battery health | Battery Health Optimizer on or off, with a 50–80% charge limit |
| Automation | Separate display refresh and Blade profile choices for AC and battery power |

Automation is off by default. When enabled, the loaded panel reconciles the
selected settings at shell startup, after Hyprland reloads its configuration,
and whenever UPower reports a power-source change. External power detection includes USB-C/PD supplies as well as the
barrel adapter, so an offline barrel adapter does not select battery settings
while USB-C power is connected. Peripheral supplies are ignored, and unreadable
or invalid supply state is reported instead of silently selecting battery mode.

Independently of those optional preferences, the loaded panel checks
UPower for an enabled Battery Health Optimizer stuck below its limit on AC,
even while the panel is closed. Recovery runs at most once per minute and only
when the battery reports `Not charging` or `Discharging` more than one point below
the limit. A charging battery is left alone; the one-point tolerance accounts
for gauge rounding.

Recovery disables the limiter for two seconds so the firmware charging loop
can observe the change, then restores and reads back the original limit. It
also checks that the battery actually resumes charging or reaches the limit;
unchanged firmware settings alone do not count as recovery. The plugin runs no
separate background process.

Every hardware mutation is read back immediately. A command fails instead of
reporting success when the firmware does not confirm the requested value.

## CLI

The panel and automation use the same package-managed CLI:

```bash
omarchy-razer-blade status
omarchy-razer-blade set power gaming
omarchy-razer-blade set fan max
omarchy-razer-blade set charge --threshold 80 on
omarchy-razer-blade set refresh 60
omarchy-razer-blade preferences display --enabled on --ac 240 --battery 60
omarchy-razer-blade preferences power --enabled on --ac balanced --battery silent
omarchy-razer-blade reconcile
```

The `status` command returns one JSON document containing device connectivity,
firmware power, fan mode and setpoints, battery health, display modes, live power
source, and automation preferences.

Preferences live in `$XDG_CONFIG_HOME/omarchy-razer-blade/preferences.json`, or
`~/.config/omarchy-razer-blade/preferences.json` when `XDG_CONFIG_HOME` is not
set.

## Security boundaries

The runtime opens preferences relative to an already-verified, owner-controlled
directory. It rejects symlinks, hard links, non-regular files, writable-by-other
files, and documents larger than 16 KiB. Updates use a random, exclusively
created temporary file and an atomic rename within that same directory.

Hardware commands serialize through a no-follow lock in the owner's
`XDG_RUNTIME_DIR`; there is no shared `/tmp` fallback. Display commands call the
fixed `/usr/bin/hyprctl` path with a two-second deadline and a 64 KiB cap on each
output stream. The panel applies its own deadline to every runtime call,
terminates a stalled helper, and escalates to `SIGKILL` if it does not exit.

## Update

```bash
omarchy update
omarchy plugin update io.github.luxore.razer-blade --yes
```

## Remove

```bash
omarchy plugin disable io.github.luxore.razer-blade
omarchy plugin remove io.github.luxore.razer-blade --yes
omarchy pkg drop omarchy-razer-blade
```

Removal preserves automation preferences in `~/.config/omarchy-razer-blade`.
Delete that directory separately if you do not want to keep them.

## Development

```bash
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo build --locked --release
/usr/lib/qt6/bin/qmltestrunner -input tests
qmllint -I /usr/share/omarchy/shell Panel.qml ControlsPane.qml PreferencesPane.qml
omarchy plugin validate .
```

The Omarchy package pins one full source commit and checksum, builds with the locked
Cargo dependency graph, and installs `omarchy-razer-blade` plus the scoped udev
rule through pacman. The plugin repository contains no executable artifact or
privileged installation path.

## Support

Open a [GitHub issue](https://github.com/luxore/omarchy-razer-blade/issues) with
the output of `omarchy-razer-blade status` and `lsusb -d 1532:`. Remove
anything you do not want to share before posting diagnostic output publicly.

## License and trademarks

Code is GPL-2.0-only. The Razer feature-report implementation is derived from
the GPL-2.0-only
[`Razer-Linux/razer-laptop-control-no-dkms`](https://github.com/Razer-Linux/razer-laptop-control-no-dkms)
project. The Razer icon comes from
[Simple Icons](https://simpleicons.org/) under CC0 1.0.

Razer and the triple-headed snake logo are trademarks of Razer Inc. This
independent project is not affiliated with or endorsed by Razer Inc.
