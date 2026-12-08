# Modifications from dogeCalendar v0.1.9

Base: https://github.com/l9rw/dogeCalendar v0.1.9 (Apache-2.0)

## Taskbar

- Removed the default `WH_MOUSE_LL` global hook.
- Replaced the invisible hit target with a visible GDI overlay.
- The overlay uses the native clock rectangle exactly (62×48 at 96 DPI)
  and never widens into network/volume/Bluetooth buttons.
- Three-line compact layout: time / weekday+date / lunar.
- Added a 5-second startup gate so the native clock remains usable
  before listeners are ready.
- Added fullscreen/presentation/quiet-time guard via
  `SHQueryUserNotificationState`.
- Added taskbar height/visibility checks for auto-hide.
- Added a cached-rectangle fallback for cold start.

## Product

- productName: LunarDesk
- identifier: com.dt999.lunardesk
- default dark theme and background #1F2838
- hidden upstream update entry and taskbar locale-format entry
- default startup hidden
- removed upstream updater endpoints (plugin still present but inert)

## Data / UI

- added 数九 to calendar metadata
- added 腊八 / 北方小年 / 南方小年 labels
- added `taskbar_clock_set_lunar` bridge from React to the overlay
- added `taskbar_clock_ready`-style startup gating

## Not changed

- Upstream calendar UI, countdown, weather, world clock, storage schema
- Third-party licenses remain with their respective projects
