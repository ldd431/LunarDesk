use std::{
    sync::{OnceLock, RwLock},
    time::{Duration, Instant},
};
use windows::core::w;
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    },
    System::Variant::VARIANT,
    UI::{
        Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationInvokePattern,
            IUIAutomationLegacyIAccessiblePattern, TreeScope_Children, TreeScope_Descendants,
            UIA_ClassNamePropertyId, UIA_InvokePatternId, UIA_LegacyIAccessiblePatternId,
        },
        Shell::{
            SHQueryUserNotificationState, QUNS_BUSY, QUNS_NOT_PRESENT,
            QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN,
        },
        WindowsAndMessaging::{FindWindowW, GetWindowRect, IsWindowVisible},
    },
};

struct ClockBounds {
    taskbar: usize,
    taskbar_rect: RECT,
    clock_rect: RECT,
}

static CLOCKS: RwLock<Option<(Instant, Vec<ClockBounds>)>> = RwLock::new(None);
static FALLBACK: RwLock<Option<RECT>> = RwLock::new(None);
static STARTED: OnceLock<Instant> = OnceLock::new();
const TRACKING_INTERVAL: Duration = Duration::from_millis(10000);
const STARTUP_GRACE: Duration = Duration::from_secs(5);

fn refresh_fallback() {
    unsafe {
        let Ok(hwnd) = FindWindowW(w!("Shell_TrayWnd"), None) else {
            return;
        };
        let mut taskbar = RECT::default();
        if GetWindowRect(hwnd, &mut taskbar).is_err() {
            return;
        }
        let height = taskbar.bottom - taskbar.top;
        let width = taskbar.right - taskbar.left;
        // Bottom/top taskbars are wide and short; left/right taskbars are not.
        if height <= 0 || width <= height || height > 120 {
            return;
        }
        let right = taskbar.right - 16;
        let clock_width = ((height as f32) * (62.0 / 48.0)).round() as i32;
        let left = right - clock_width;
        if left < taskbar.left {
            return;
        }
        if let Ok(mut fallback) = FALLBACK.write() {
            *fallback = Some(RECT {
                left,
                top: taskbar.top,
                right,
                bottom: taskbar.bottom,
            });
        }
    }
}

pub(super) fn is_taskbar_class(name: &str) -> bool {
    matches!(name, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

fn point_in_rect(point: POINT, rect: RECT) -> bool {
    point.x >= rect.left && point.x < rect.right && point.y >= rect.top && point.y < rect.bottom
}

#[allow(dead_code)]
pub(super) fn contains(taskbar: HWND, point: POINT) -> bool {
    // Kept for the live-taskbar tests; production clicks are handled by the
    // overlay window, which does not depend on this hit test.
    let Ok(clocks) = CLOCKS.try_read() else {
        return false;
    };
    let Some((updated, clocks)) = clocks.as_ref() else {
        return false;
    };
    if updated.elapsed() > Duration::from_secs(20) {
        return false;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(taskbar, &mut rect) }.is_err() {
        return false;
    }
    clocks.iter().any(|clock| {
        clock.taskbar == taskbar.0 as usize
            && clock.taskbar_rect == rect
            && point_in_rect(point, rect)
            && point_in_rect(point, clock.clock_rect)
    })
}

fn fallback_rects() -> Vec<RECT> {
    let Some(rect) = FALLBACK.read().ok().and_then(|rect| *rect) else {
        return Vec::new();
    };
    unsafe {
        let Ok(hwnd) = FindWindowW(w!("Shell_TrayWnd"), None) else {
            return Vec::new();
        };
        if !IsWindowVisible(hwnd).as_bool() {
            return Vec::new();
        }
        let mut current = RECT::default();
        if GetWindowRect(hwnd, &mut current).is_err()
            || current.top != rect.top
            || current.bottom != rect.bottom
            || current.left > rect.left
            || current.right < rect.right
            || (current.bottom - current.top) < 10
        {
            return Vec::new();
        }
    }
    vec![rect]
}

fn fullscreen_or_busy() -> bool {
    unsafe {
        SHQueryUserNotificationState()
            .map(|state| {
                state == QUNS_BUSY
                    || state == QUNS_RUNNING_D3D_FULL_SCREEN
                    || state == QUNS_PRESENTATION_MODE
                    || state == QUNS_NOT_PRESENT
                    || state == QUNS_QUIET_TIME
            })
            .unwrap_or(false)
    }
}

pub(super) fn hover_rects() -> Vec<RECT> {
    // Give the main webview/listeners a few seconds to mount. The native clock
    // stays visible and usable during this window; showing the overlay before
    // the app can focus its panel causes dead clicks.
    if STARTED.get().map_or(true, |started| started.elapsed() < STARTUP_GRACE) {
        return Vec::new();
    }
    // Takeover disabled: expose no hover targets so the overlay controller
    // clears its existing windows on the next refresh tick.
    if !crate::TAKEOVER_ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
        return Vec::new();
    }
    if fullscreen_or_busy() {
        return Vec::new();
    }
    let Ok(cached) = CLOCKS.try_read() else {
        return fallback_rects();
    };
    let Some((updated, clocks)) = cached.as_ref() else {
        return fallback_rects();
    };
    if updated.elapsed() > Duration::from_secs(20) {
        return fallback_rects();
    }
    clocks
        .iter()
        .filter_map(|clock| {
            let hwnd = HWND(clock.taskbar as *mut _);
            let mut rect = RECT::default();
            if !unsafe { IsWindowVisible(hwnd) }.as_bool()
                || unsafe { GetWindowRect(hwnd, &mut rect) }.is_err()
                || rect != clock.taskbar_rect
                || (rect.bottom - rect.top) < 10
            {
                return None;
            }
            // Never widen into the tray: the network/volume/Bluetooth buttons
            // sit immediately left of the clock. Use the native clock rect and
            // a compact 3-line layout instead.
            let bounds = RECT {
                left: clock.clock_rect.left.max(rect.left),
                top: clock.clock_rect.top.max(rect.top),
                right: clock.clock_rect.right.min(rect.right),
                bottom: clock.clock_rect.bottom.min(rect.bottom),
            };
            (bounds.left < bounds.right && bounds.top < bounds.bottom).then_some(bounds)
        })
        .collect()
}

fn clock_buttons(
    automation: &IUIAutomation,
) -> windows::core::Result<Vec<(ClockBounds, IUIAutomationElement)>> {
    unsafe {
        let primary = automation.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from("Shell_TrayWnd"),
        )?;
        let secondary = automation.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from("Shell_SecondaryTrayWnd"),
        )?;
        let taskbars = automation.CreateOrCondition(&primary, &secondary)?;
        let legacy_clock = automation.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from("TrayClockWClass"),
        )?;
        let clock = automation.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from("ClockButton"),
        )?;
        let omni = automation.CreatePropertyCondition(
            UIA_ClassNamePropertyId,
            &VARIANT::from("SystemTray.OmniButton"),
        )?;
        let clocks_condition = automation.CreateOrCondition(
            &automation.CreateOrCondition(&legacy_clock, &clock)?,
            &omni,
        )?;
        let desktop = automation.GetRootElement()?;
        let windows = desktop.FindAll(TreeScope_Children, &taskbars)?;
        let walker = automation.RawViewWalker()?;
        let mut clocks = Vec::new();
        for index in 0..windows.Length()? {
            let taskbar = windows.GetElement(index)?;
            if !is_taskbar_class(&taskbar.CurrentClassName()?.to_string()) {
                continue;
            }
            let hwnd = taskbar.CurrentNativeWindowHandle()?;
            let mut taskbar_rect = RECT::default();
            GetWindowRect(hwnd, &mut taskbar_rect)?;
            // Filter in UIA instead of transferring every taskbar descendant.
            let elements = taskbar.FindAll(TreeScope_Descendants, &clocks_condition)?;
            for index in 0..elements.Length()? {
                let button = elements.GetElement(index)?;
                let class = button.CurrentClassName()?.to_string();
                if !matches!(
                    class.as_str(),
                    "TrayClockWClass" | "ClockButton" | "SystemTray.OmniButton"
                ) {
                    continue;
                }
                if button.CurrentIsOffscreen()?.as_bool() {
                    continue;
                }
                if class == "SystemTray.OmniButton" {
                    // Quick settings can share the button class. The clock's time
                    // child is locale-independent and only exposed in the raw view.
                    let mut child = walker.GetFirstChildElement(&button);
                    let mut has_time = false;
                    while let Ok(element) = child {
                        if element.CurrentAutomationId()?.to_string() == "TimeInnerTextBlock" {
                            has_time = true;
                            break;
                        }
                        child = walker.GetNextSiblingElement(&element);
                    }
                    if !has_time {
                        continue;
                    }
                }
                clocks.push((
                    ClockBounds {
                        taskbar: hwnd.0 as usize,
                        taskbar_rect,
                        clock_rect: button.CurrentBoundingRectangle()?,
                    },
                    button,
                ));
            }
        }
        Ok(clocks)
    }
}

fn clock_bounds(automation: &IUIAutomation) -> windows::core::Result<Vec<ClockBounds>> {
    Ok(clock_buttons(automation)?
        .into_iter()
        .map(|(bounds, _)| bounds)
        .collect())
}

pub(super) fn open_system_clock(point: POINT) -> windows::core::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result = (|| {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let (_, button) = clock_buttons(&automation)?
                .into_iter()
                .find(|(bounds, _)| {
                    point_in_rect(point, bounds.taskbar_rect)
                        && point_in_rect(point, bounds.clock_rect)
                })
                .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            if let Ok(pattern) =
                button.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            {
                pattern.Invoke()
            } else {
                button
                    .GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                        UIA_LegacyIAccessiblePatternId,
                    )?
                    .DoDefaultAction()
            }
        })();
        CoUninitialize();
        result
    }
}

pub(super) fn start_tracking() {
    STARTED.get_or_init(Instant::now);
    std::thread::spawn(|| unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        if let Ok(automation) =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        {
            loop {
                refresh_fallback();
                // When takeover is off the hook passes through and no overlay is
                // shown, so skip the UI Automation scan and idle at a low rate.
                let active =
                    crate::TAKEOVER_ENABLED.load(std::sync::atomic::Ordering::Relaxed);
                let started = Instant::now();
                let clocks = if active {
                    clock_bounds(&automation).unwrap_or_default()
                } else {
                    Vec::new()
                };
                if let Ok(mut cached) = CLOCKS.write() {
                    let unchanged = cached
                        .as_ref()
                        .map(|(_, previous)| previous.len() == clocks.len()
                            && previous.iter().zip(&clocks).all(|(left, right)| {
                                left.taskbar == right.taskbar
                                    && left.taskbar_rect == right.taskbar_rect
                                    && left.clock_rect == right.clock_rect
                            }))
                        .unwrap_or(false);
                    if unchanged {
                        if let Some((updated, _)) = cached.as_mut() {
                            *updated = started;
                        }
                    } else {
                        *cached = Some((started, clocks));
                    }
                }
                std::thread::sleep(if active {
                    TRACKING_INTERVAL
                } else {
                    Duration::from_secs(2)
                });
            }
        }
        CoUninitialize();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clock_bounds_are_clickable() {
        let clock = RECT {
            left: 1841,
            top: 1032,
            right: 1904,
            bottom: 1080,
        };
        for point in [POINT { x: 1841, y: 1032 }, POINT { x: 1903, y: 1079 }] {
            assert!(point_in_rect(point, clock));
        }
        // Adjacent network, volume/power, show-desktop and boundary pixels.
        for x in [1785, 1813, 1840, 1904, 1910] {
            assert!(!point_in_rect(POINT { x, y: 1056 }, clock));
        }
        assert!(!point_in_rect(POINT { x: 1860, y: 1031 }, clock));
        assert!(!point_in_rect(POINT { x: 1860, y: 1080 }, clock));
    }

    #[test]
    fn supports_negative_monitor_coordinates_and_empty_bounds() {
        let clock = RECT {
            left: -120,
            top: -48,
            right: -16,
            bottom: 0,
        };
        assert!(point_in_rect(POINT { x: -80, y: -24 }, clock));
        assert!(!point_in_rect(POINT { x: 0, y: 0 }, RECT::default()));
    }

    #[test]
    fn only_taskbar_windows_are_accepted() {
        assert!(is_taskbar_class("Shell_TrayWnd"));
        assert!(is_taskbar_class("Shell_SecondaryTrayWnd"));
        for name in ["Clock", "DateTime", "TrayNotifyWnd", "Shell_TrayWndOther"] {
            assert!(!is_taskbar_class(name));
        }
    }

    #[test]
    #[ignore = "requires a visible Windows taskbar"]
    fn filtered_queries_match_full_enumeration() {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            {
                let automation: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
                let all = automation.CreateTrueCondition().unwrap();
                let desktop = automation.GetRootElement().unwrap();
                let windows = desktop.FindAll(TreeScope_Children, &all).unwrap();
                let mut taskbar_count = 0;
                let mut total_descendants = 0;
                let mut clock_candidates = 0;
                for index in 0..windows.Length().unwrap() {
                    let taskbar = windows.GetElement(index).unwrap();
                    if !is_taskbar_class(&taskbar.CurrentClassName().unwrap().to_string()) {
                        continue;
                    }
                    taskbar_count += 1;
                    let elements = taskbar.FindAll(TreeScope_Descendants, &all).unwrap();
                    total_descendants += elements.Length().unwrap();
                    for class in ["TrayClockWClass", "ClockButton", "SystemTray.OmniButton"] {
                        let condition = automation
                            .CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from(class))
                            .unwrap();
                        let filtered = taskbar.FindAll(TreeScope_Descendants, &condition).unwrap();
                        let expected = (0..elements.Length().unwrap())
                            .filter(|&index| {
                                elements.GetElement(index).unwrap()
                                    .CurrentClassName().unwrap() == class
                            })
                            .count();
                        assert_eq!(filtered.Length().unwrap() as usize, expected, "class {class}");
                        clock_candidates += filtered.Length().unwrap();
                    }
                }
                assert!(taskbar_count > 0);
                let primary = automation
                    .CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from("Shell_TrayWnd"))
                    .unwrap();
                let secondary = automation
                    .CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from("Shell_SecondaryTrayWnd"))
                    .unwrap();
                let condition = automation.CreateOrCondition(&primary, &secondary).unwrap();
                assert_eq!(
                    desktop.FindAll(TreeScope_Children, &condition).unwrap().Length().unwrap(),
                    taskbar_count,
                );
                assert!(clock_candidates > 0);
                assert!(!clock_bounds(&automation).unwrap().is_empty());
                println!("UIA full query: {} desktop windows, {total_descendants} taskbar descendants; filtered candidates: {taskbar_count} taskbars, {clock_candidates} clock buttons", windows.Length().unwrap());
            }
            CoUninitialize();
        }
    }

    #[test]
    #[ignore = "requires a visible Windows 11 taskbar"]
    fn detects_live_clock_without_intercepting_adjacent_controls() {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            {
                let automation: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
                let clocks = clock_bounds(&automation).unwrap();
                assert!(!clocks.is_empty(), "no visible Windows 11 clock found");
                let rectangles: Vec<_> = clocks.iter()
                    .map(|clock| (clock.taskbar, clock.clock_rect)).collect();
                *CLOCKS.write().unwrap() = Some((Instant::now(), clocks));
                assert!(!hover_rects().is_empty());
                for (taskbar, rect) in rectangles {
                    let point = POINT {
                        x: (rect.left + rect.right) / 2,
                        y: (rect.top + rect.bottom) / 2,
                    };
                    let taskbar = HWND(taskbar as *mut _);
                    assert!(contains(taskbar, point));
                    assert!(!contains(taskbar, POINT {
                        x: rect.left - 20,
                        y: point.y,
                    }));
                    let hit = windows::Win32::UI::WindowsAndMessaging::WindowFromPoint(point);
                    // A running calendar owns its own shield, bypassing the hook.
                    if crate::class_name(hit) == "CalendarClockHoverOverlay" {
                        println!("Hook hit check skipped: existing calendar shield covers {rect:?}");
                    } else {
                        assert!(
                            crate::is_taskbar_clock(point),
                            "clock {rect:?} is covered by window {:?} ({})",
                            hit, crate::class_name(hit),
                        );
                    }
                    assert!(!crate::is_taskbar_clock(POINT {
                        x: rect.left - 20,
                        y: point.y
                    }));
                    println!("Clock bounds: {rect:?}");
                }
                let mut cache = CLOCKS.write().unwrap();
                cache.as_mut().unwrap().0 = Instant::now() - Duration::from_secs(2);
                let clock = &cache.as_ref().unwrap().1[0];
                let hwnd = HWND(clock.taskbar as *mut _);
                let point = POINT {
                    x: clock.clock_rect.left,
                    y: clock.clock_rect.top,
                };
                drop(cache);
                assert!(
                    !contains(hwnd, point),
                    "expired bounds must not intercept clicks"
                );
                assert!(
                    hover_rects().is_empty(),
                    "expired bounds must remove hover shields"
                );
                {
                    let mut cache = CLOCKS.write().unwrap();
                    let (updated, clocks) = cache.as_mut().unwrap();
                    *updated = Instant::now();
                    for clock in clocks {
                        clock.taskbar_rect.left -= 1;
                    }
                }
                assert!(
                    hover_rects().is_empty(),
                    "moved taskbars must remove hover shields"
                );
                *CLOCKS.write().unwrap() = None;
                assert!(hover_rects().is_empty());
            }
            CoUninitialize();
        }
    }
}


