use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, GetCurrentProcessId, IDLE_PRIORITY_CLASS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetPriorityClass,
    SetProcessInformation,
};
use windows::Win32::UI::Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongW, GetWindowRect, IsIconic, IsWindowVisible, WS_CAPTION,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_MAXIMIZE,
};

use crate::system::{DpiScope, cloaked, process_image, top_level_windows, window_process};

const EDGE_TOLERANCE: i32 = 2;

const SHELL_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
    "ImmersiveLauncher",
    "ApplicationManager_DesktopShellWindow",
    "LockScreenBackstopFrame",
    "LockScreenControllerProxyWindow",
];

const SHELL_PROCESSES: &[&str] = &[
    "explorer.exe",
    "ShellExperienceHost.exe",
    "StartMenuExperienceHost.exe",
    "SearchHost.exe",
    "SearchApp.exe",
    "TextInputHost.exe",
    "LockApp.exe",
    "LogonUI.exe",
    "ScreenClippingHost.exe",
    "SnippingTool.exe",
];

const NOT_GAMES: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "vlc.exe",
    "mpv.exe",
    "PotPlayerMini64.exe",
    "wmplayer.exe",
    "Microsoft.Media.Player.exe",
    "Netflix.exe",
    "Spotify.exe",
    "Code.exe",
    "Cursor.exe",
    "Antigravity.exe",
    "Antigravity IDE.exe",
    "devenv.exe",
    "idea64.exe",
    "studio64.exe",
    "WindowsTerminal.exe",
    "WINWORD.EXE",
    "EXCEL.EXE",
    "Acrobat.exe",
    "Photos.exe",
    "Zoom.exe",
    "ms-teams.exe",
    "NVIDIA Overlay.exe",
];

pub fn fullscreen_app_running() -> bool {
    let state = unsafe { SHQueryUserNotificationState() };
    if let Ok(state) = state
        && (state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE)
    {
        return true;
    }
    let _dpi = DpiScope::physical_pixels();
    let foreground = unsafe { GetForegroundWindow() };
    if !foreground.is_invalid() && fills_its_monitor(foreground) {
        return true;
    }
    state.is_ok_and(|s| s == QUNS_BUSY) && top_level_windows().into_iter().any(fills_its_monitor)
}

fn fills_its_monitor(window: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            return false;
        }
        let mut area = RECT::default();
        if GetWindowRect(window, &mut area).is_err() {
            return false;
        }
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if monitor.is_invalid() || !GetMonitorInfoW(monitor, &mut info).as_bool() || !matches_edges(area, info.rcMonitor) {
            return false;
        }
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        let extended = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        if !styled_like_fullscreen(style, extended) || cloaked(window) != 0 {
            return false;
        }
    }
    let owner = window_process(window);
    owner != unsafe { GetCurrentProcessId() }
        && !listed(SHELL_CLASSES, &class_name(window))
        && !process_image(owner).is_some_and(|image| listed(SHELL_PROCESSES, &image) || listed(NOT_GAMES, &image))
}

fn matches_edges(window: RECT, monitor: RECT) -> bool {
    let near = |a: i32, b: i32| (a - b).abs() <= EDGE_TOLERANCE;
    near(window.left, monitor.left)
        && near(window.top, monitor.top)
        && near(window.right, monitor.right)
        && near(window.bottom, monitor.bottom)
}

fn styled_like_fullscreen(style: u32, extended: u32) -> bool {
    let click_through = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
    let maximised_with_title = style & WS_MAXIMIZE.0 != 0 && style & WS_CAPTION.0 == WS_CAPTION.0;
    !maximised_with_title && extended & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0 && extended & click_through != click_through
}

fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = unsafe { GetClassNameW(window, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

fn listed(names: &[&str], name: &str) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

pub fn set_quiet(quiet: bool) {
    let priority = if quiet { IDLE_PRIORITY_CLASS } else { BELOW_NORMAL_PRIORITY_CLASS };
    let throttling = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: if quiet { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    unsafe {
        let process = GetCurrentProcess();
        if let Err(error) = SetPriorityClass(process, priority) {
            tracing::warn!("process priority could not be changed: {error}");
        }
        if let Err(error) = SetProcessInformation(
            process,
            ProcessPowerThrottling,
            (&raw const throttling).cast(),
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        ) {
            tracing::warn!("power throttling could not be changed: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Threading::GetPriorityClass;
    use windows::Win32::UI::WindowsAndMessaging::{WS_POPUP, WS_THICKFRAME, WS_VISIBLE};

    const MONITOR: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn only_a_window_the_size_of_its_monitor_counts() {
        assert!(matches_edges(MONITOR, MONITOR));
        assert!(!matches_edges(RECT { left: -8, top: -8, right: 1928, bottom: 1088 }, MONITOR));
        assert!(!matches_edges(RECT { left: -8, top: -8, right: 1928, bottom: 1040 }, MONITOR));
        assert!(!matches_edges(RECT { left: 0, top: 0, right: 1920, bottom: 1032 }, MONITOR));
        let second = RECT { left: 1920, top: 0, right: 4480, bottom: 1440 };
        assert!(matches_edges(second, second));
        assert!(!matches_edges(MONITOR, second));
    }

    #[test]
    fn maximised_windows_and_overlays_do_not_count() {
        let visible = WS_VISIBLE.0;
        assert!(styled_like_fullscreen(visible | WS_POPUP.0, 0));
        assert!(styled_like_fullscreen(visible | WS_POPUP.0 | WS_MAXIMIZE.0, 0));
        assert!(!styled_like_fullscreen(visible | WS_MAXIMIZE.0 | WS_CAPTION.0 | WS_THICKFRAME.0, 0));
        assert!(!styled_like_fullscreen(visible | WS_POPUP.0, WS_EX_TOOLWINDOW.0));
        assert!(!styled_like_fullscreen(visible | WS_POPUP.0, WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0));
    }

    #[test]
    fn checking_is_cheap() {
        let start = std::time::Instant::now();
        for _ in 0..100 {
            fullscreen_app_running();
        }
        let each = start.elapsed() / 100;
        println!("fullscreen check: {each:?}");
        assert!(each < std::time::Duration::from_millis(10));
    }

    #[test]
    fn quiet_mode_lowers_and_restores_priority() {
        set_quiet(true);
        assert_eq!(unsafe { GetPriorityClass(GetCurrentProcess()) }, IDLE_PRIORITY_CLASS.0);
        set_quiet(false);
        assert_eq!(unsafe { GetPriorityClass(GetCurrentProcess()) }, BELOW_NORMAL_PRIORITY_CLASS.0);
    }
}
