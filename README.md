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
omarchy plugin add https://github.com/luxore/omarchy-razer-blade.git --enable --yes
```

Open the Razer icon and choose **Authorize hardware access**. Omarchy presents
one system-authentication prompt, then installs a udev rule granting the active
local session access only to USB device `1532:029e`.

The plugin includes its x86_64 helper, so users do not need Rust or a separate
build step. Runtime controls are unprivileged, and the plugin installs no
daemon, service, boot hook, or sudoers policy.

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
selected settings at shell startup and whenever UPower reports a power-source
change. It does not run a separate background process.

Every hardware mutation is read back immediately. A command fails instead of
reporting success when the firmware does not confirm the requested value.

## CLI

The panel and automation use the same bundled CLI:

```bash
RAZER_BLADE="$HOME/.config/omarchy/plugins/io.github.luxore.razer-blade/bin/razer-blade"
"$RAZER_BLADE" status
"$RAZER_BLADE" set power gaming
"$RAZER_BLADE" set fan max
"$RAZER_BLADE" set charge --threshold 80 on
"$RAZER_BLADE" set refresh 60
"$RAZER_BLADE" preferences display --enabled on --ac 240 --battery 60
"$RAZER_BLADE" preferences power --enabled on --ac balanced --battery silent
"$RAZER_BLADE" reconcile
```

The `status` command returns one JSON document containing device connectivity,
firmware power, fan mode and setpoints, battery health, display modes, live power
source, and automation preferences.

Preferences live in `$XDG_CONFIG_HOME/omarchy-razer-blade/preferences.json`, or
`~/.config/omarchy-razer-blade/preferences.json` when `XDG_CONFIG_HOME` is not
set.

## Update

```bash
omarchy plugin update io.github.luxore.razer-blade --yes
```

## Remove

```bash
omarchy plugin disable io.github.luxore.razer-blade
pkexec "$HOME/.config/omarchy/plugins/io.github.luxore.razer-blade/scripts/uninstall-udev-rule"
omarchy plugin remove io.github.luxore.razer-blade --yes
```

Removal preserves automation preferences in `~/.config/omarchy-razer-blade`.
Delete that directory separately if you do not want to keep them.

## Development

```bash
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
./scripts/build-bundled-helper
qmltestrunner -input tests
qmllint -I /usr/share/omarchy/shell Panel.qml ControlsPane.qml DeviceAccessPane.qml PreferencesPane.qml
omarchy plugin validate .
```

`scripts/build-bundled-helper` uses the pinned Rust toolchain, strips symbols
and build IDs, remaps local source paths, and writes `bin/razer-blade`. Review
the source under `src/`; the bundled executable exists only to keep marketplace
installation self-contained.

## Support

Open a [GitHub issue](https://github.com/luxore/omarchy-razer-blade/issues) with
the output of the bundled CLI's `status` command and `lsusb -d 1532:`. Remove
anything you do not want to share before posting diagnostic output publicly.

## License and trademarks

Code is GPL-2.0-only. The Razer feature-report implementation is derived from
the GPL-2.0-only
[`Razer-Linux/razer-laptop-control-no-dkms`](https://github.com/Razer-Linux/razer-laptop-control-no-dkms)
project. The bundled Razer icon comes from
[Simple Icons](https://simpleicons.org/) under CC0 1.0.

Razer and the triple-headed snake logo are trademarks of Razer Inc. This
independent project is not affiliated with or endorsed by Razer Inc.
