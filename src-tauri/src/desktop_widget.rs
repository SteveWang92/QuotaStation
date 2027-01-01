//! The card on the desktop: its window, where it sits, and how it stays in sight when Windows
//! shows the desktop.
//!
//! The window belongs behind every other one, and Show Desktop is where that is not enough:
//! Explorer raises the desktop above all of them rather than minimizing them, the widget
//! included. So the widget is raised above the desktop for exactly as long as that lasts.
//! Making it a child of the desktop instead would let an Explorer restart destroy it, and
//! would put it behind the icons where no click arrives.

use std::{
    cell::{Cell, RefCell},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::Duration,
};

use tauri::{
    Emitter, Manager, PhysicalPosition, PhysicalRect, PhysicalSize, WebviewWindow,
    WebviewWindowBuilder, async_runtime::JoinHandle,
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, EVENT_SYSTEM_FOREGROUND, FindWindowExW,
                GUI_INMOVESIZE, GUITHREADINFO, GW_HWNDPREV, GWL_EXSTYLE, GetCursorPos,
                GetGUIThreadInfo, GetWindow, GetWindowLongW, GetWindowRect, HWND_BOTTOM,
                HWND_TOPMOST, SET_WINDOW_POS_FLAGS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
                SWP_NOSENDCHANGING, SWP_NOSIZE, SetWindowLongW, SetWindowPos,
                WINEVENT_OUTOFCONTEXT, WM_ENTERSIZEMOVE, WM_MOVING, WM_NCDESTROY, WS_DISABLED,
                WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
            },
        },
    },
    core::{PCWSTR, w},
};

use crate::{
    APP, AppState,
    commands::SettingsView,
    log,
    settings::{DesktopWidgetPosition, DesktopWidgetSize},
};

const LABEL: &str = "desktop-widget";

/// The gap kept from the work area's edges, in CSS pixels.
const EDGE_GAP: f64 = 12.0;

/// How close to that gap a dragged widget is pulled onto it, in CSS pixels.
const SNAP_REACH: f64 = 20.0;

/// The card's height in CSS pixels, as the renderer last measured it. The first value is only
/// what the window opens at.
static HEIGHT: AtomicU32 = AtomicU32::new(180);

/// Whether the user is moving the widget, or has and the new place is not saved yet.
static DRAGGING: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Present while the widget is on. Only the main thread has one: it owns the windows, and
    /// it pumps the messages the event hook is called through.
    static WATCH: RefCell<Option<DesktopWatch>> = const { RefCell::new(None) };

    /// Where the pointer holds the widget while it is dragged, as a share of its width and
    /// height: crossing to a display with another scaling resizes it.
    static GRIP: Cell<(f64, f64)> = const { Cell::new((0.0, 0.0)) };
}

/// Brings the window in line with the settings and the displays. Safe to ask for at any time,
/// from any thread; the application's tick does so every two seconds.
pub(crate) fn schedule(app: &tauri::AppHandle) {
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        if let Err(error) = sync(&handle) {
            log::write(format!("desktop widget: {error}"));
        }
    }) {
        log::write(format!("desktop widget could not reach the main thread: {error}"));
    }
}

fn sync(app: &tauri::AppHandle) -> Result<(), String> {
    let settings = app.state::<Arc<AppState>>().settings();
    let existing = app.get_webview_window(LABEL);
    if !settings.desktop_widget_enabled {
        WATCH.with_borrow_mut(Option::take);
        return match existing {
            Some(widget) => widget.destroy().map_err(|error| error.to_string()),
            None => Ok(()),
        };
    }
    let widget = match existing {
        Some(widget) => widget,
        None => create(app).map_err(|error| error.to_string())?,
    };
    widget
        .set_ignore_cursor_events(settings.desktop_widget_locked)
        .map_err(|error| error.to_string())?;
    keep_out_of_switchers(&widget)?;
    if DRAGGING.load(Ordering::Relaxed) {
        if still_dragging() {
            return Ok(());
        }
        DRAGGING.store(false, Ordering::Relaxed);
        save_position(app, &widget)?;
    }
    place(app, &widget)?;
    WATCH.with_borrow_mut(|watch| {
        if watch.is_none() {
            *watch = Some(DesktopWatch::start(app)?);
        }
        Ok::<_, String>(())
    })
}

fn create(app: &tauri::AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == LABEL)
        .expect("the desktop widget is in tauri.conf.json");
    let widget = WebviewWindowBuilder::from_config(app, config)?.build()?;
    // Not in the configuration: tao only orders the window when the flag changes, and a window
    // created with it set opens above the others.
    widget.set_always_on_bottom(true)?;
    // SAFETY: the window belongs to this thread, and `on_window_message` removes itself when
    // the window goes.
    if !unsafe { SetWindowSubclass(widget.hwnd()?, Some(on_window_message), 1, 0) }.as_bool() {
        log::write("desktop widget: dragging will not snap to the edges");
    }
    log::write("desktop widget created");
    Ok(widget)
}

/// Keeps the widget out of Alt+Tab and the taskbar. tao writes the whole extended style again
/// whenever one of its own flags changes, so this follows every such change.
fn keep_out_of_switchers(widget: &WebviewWindow) -> Result<(), String> {
    let hwnd = widget.hwnd().map_err(|error| error.to_string())?;
    // SAFETY: `hwnd` is the widget's own window, and the style written back is the one just
    // read with two bits changed.
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let wanted = (style | WS_EX_TOOLWINDOW.0 as i32) & !(WS_EX_APPWINDOW.0 as i32);
        if style != wanted {
            SetWindowLongW(hwnd, GWL_EXSTYLE, wanted);
        }
    }
    Ok(())
}

/// The height the renderer measured, in CSS pixels.
#[tauri::command]
pub(crate) fn set_desktop_widget_height(app: tauri::AppHandle, height: f64) {
    if height.is_finite() && height > 0.0 {
        HEIGHT.store(height.ceil() as u32, Ordering::Relaxed);
        schedule(&app);
    }
}

/// Hands the pointer to Windows' own move loop. Where that ends is read by the next tick after
/// the button is up, never from move events: Windows moving the window off a detached display
/// raises those too, and would overwrite the place the user chose.
#[tauri::command]
pub(crate) fn drag_desktop_widget(window: WebviewWindow) -> Result<(), String> {
    DRAGGING.store(true, Ordering::Relaxed);
    window.start_dragging().map_err(|error| error.to_string())
}

/// Snaps the widget to the screen's edges while Windows moves it.
unsafe extern "system" fn on_window_message(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: this runs on the window's own thread with what Windows sent, and `WM_MOVING`
    // passes a rectangle that may be changed until the message returns.
    unsafe {
        match message {
            WM_ENTERSIZEMOVE => {
                let (mut pointer, mut frame) = (POINT::default(), RECT::default());
                if GetCursorPos(&mut pointer).is_ok() && GetWindowRect(hwnd, &mut frame).is_ok() {
                    GRIP.set((
                        f64::from(pointer.x - frame.left) / f64::from(frame.right - frame.left),
                        f64::from(pointer.y - frame.top) / f64::from(frame.bottom - frame.top),
                    ));
                }
            }
            WM_MOVING => {
                let mut pointer = POINT::default();
                if GetCursorPos(&mut pointer).is_ok() {
                    snap(&mut *(lparam.0 as *mut RECT), pointer);
                }
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(hwnd, Some(on_window_message), 1);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, wparam, lparam)
    }
}

/// Moves `frame` to where the pointer is taking the widget. Worked out from the pointer each
/// time, because the rectangle Windows proposes continues from the last one it was given, and
/// a widget once snapped would never come loose.
fn snap(frame: &mut RECT, pointer: POINT) {
    let monitor = APP.get().and_then(|app| {
        app.monitor_from_point(f64::from(pointer.x), f64::from(pointer.y)).ok().flatten()
    });
    let Some(monitor) = monitor else { return };
    let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
    let (grip_x, grip_y) = GRIP.get();
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let snapped = |pointer: i32, grip: f64, size: i32, start: i32, length: u32| {
        let wanted = pointer - (grip * f64::from(size)).round() as i32;
        start + along_edge(wanted - start, size, length as i32, scale, SNAP_REACH)
    };
    frame.left = snapped(pointer.x, grip_x, width, area.position.x, area.size.width);
    frame.top = snapped(pointer.y, grip_y, height, area.position.y, area.size.height);
    frame.right = frame.left + width;
    frame.bottom = frame.top + height;
}

/// An offset into a work area of `length`, kept the gap away from both its ends and pulled
/// onto the gap from `reach` CSS pixels away.
fn along_edge(offset: i32, size: i32, length: i32, scale: f64, reach: f64) -> i32 {
    let near = (EDGE_GAP * scale).round() as i32;
    let far = length - size - near;
    let reach = (reach * scale).round() as i32;
    if offset <= near + reach {
        near
    } else if offset >= far - reach {
        far
    } else {
        offset
    }
}

/// The button covers the moment before the move loop starts, and the loop covers a mouse whose
/// buttons are swapped, for which the physical left button is not the one held.
fn still_dragging() -> bool {
    let mut info =
        GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    // SAFETY: both calls only read input state; `info` is a live local whose `cbSize` says how
    // much of it may be written.
    unsafe {
        GetAsyncKeyState(i32::from(VK_LBUTTON.0)) < 0
            || GetGUIThreadInfo(GetCurrentThreadId(), &mut info).is_ok()
                && info.flags.contains(GUI_INMOVESIZE)
    }
}

fn save_position(app: &tauri::AppHandle, widget: &WebviewWindow) -> Result<(), String> {
    let monitor = widget.current_monitor().map_err(|error| error.to_string())?;
    let Some((monitor, display)) =
        monitor.and_then(|monitor| monitor.name().cloned().map(|name| (monitor, name)))
    else {
        return Err("the display it was dragged to is not known".to_string());
    };
    let corner = widget.outer_position().map_err(|error| error.to_string())?;
    let origin = monitor.work_area().position;
    let scale = monitor.scale_factor();
    let position = DesktopWidgetPosition {
        display,
        x: f64::from(corner.x - origin.x) / scale,
        y: f64::from(corner.y - origin.y) / scale,
    };
    let updated = app
        .state::<Arc<AppState>>()
        .update_settings(|settings| settings.desktop_widget_position = Some(position))?;
    log::write("desktop widget moved");
    // The Settings page sends back the whole record it holds, so without this its next change
    // would put the old place back.
    let _ = app.emit("settings-changed", SettingsView::of(updated));
    Ok(())
}

fn place(app: &tauri::AppHandle, widget: &WebviewWindow) -> Result<(), String> {
    let settings = app.state::<Arc<AppState>>().settings();
    let primary = app.primary_monitor().map_err(|error| error.to_string())?;
    let primary = primary.as_ref().and_then(|monitor| monitor.name());
    let displays: Vec<_> = app
        .available_monitors()
        .map_err(|error| error.to_string())?
        .iter()
        .map(|monitor| Display {
            primary: monitor.name() == primary,
            name: monitor.name().cloned().unwrap_or_default(),
            work_area: *monitor.work_area(),
            scale: monitor.scale_factor(),
        })
        .collect();
    let width = match settings.desktop_widget_size {
        DesktopWidgetSize::Small => 260.0,
        DesktopWidgetSize::Medium => 340.0,
    };
    let height = f64::from(HEIGHT.load(Ordering::Relaxed));
    let Some(wanted) =
        placement(&displays, settings.desktop_widget_position.as_ref(), width, height)
    else {
        // No display is attached, so there is nothing to be placed on until one is.
        return Ok(());
    };
    // The position first: arriving on a display with another scaling resizes the window.
    if widget.outer_position().map_err(|error| error.to_string())? != wanted.position {
        widget.set_position(wanted.position).map_err(|error| error.to_string())?;
    }
    if widget.outer_size().map_err(|error| error.to_string())? != wanted.size {
        widget.set_size(wanted.size).map_err(|error| error.to_string())?;
    }
    Ok(())
}

struct Display {
    name: String,
    primary: bool,
    work_area: PhysicalRect<i32, u32>,
    scale: f64,
}

/// Where the widget goes, for a card of `width` by `height` CSS pixels: the place the user
/// left it, or the top right of the primary display when that was never chosen or its display
/// is not attached. It always lies inside the work area, the gap away from its edges.
fn placement(
    displays: &[Display],
    saved: Option<&DesktopWidgetPosition>,
    width: f64,
    height: f64,
) -> Option<PhysicalRect<i32, u32>> {
    let chosen = saved.and_then(|saved| {
        displays.iter().find(|display| display.name == saved.display).map(|it| (it, Some(saved)))
    });
    let (display, saved) =
        chosen.or_else(|| displays.iter().find(|display| display.primary).map(|it| (it, None)))?;
    let physical = |css: f64| (css * display.scale).round() as i32;
    let area = display.work_area;
    let (area_width, area_height) = (area.size.width as i32, area.size.height as i32);
    let width = physical(width).min(area_width - 2 * physical(EDGE_GAP));
    let height = physical(height).min(area_height - 2 * physical(EDGE_GAP));
    let (x, y) = saved.map_or((area_width, 0), |it| (physical(it.x), physical(it.y)));
    Some(PhysicalRect {
        position: PhysicalPosition::new(
            area.position.x + along_edge(x, width, area_width, display.scale, 0.0),
            area.position.y + along_edge(y, height, area_height, display.scale, 0.0),
        ),
        size: PhysicalSize::new(width as u32, height as u32),
    })
}

/// The title that tells the marker window apart; its class is a system one.
const MARKER_TITLE: PCWSTR = w!("QuotaStation desktop marker");

const KEEP_PLACE: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(
    SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0 | SWP_NOOWNERZORDER.0 | SWP_NOSENDCHANGING.0,
);

/// What it takes to notice Show Desktop, and whether the widget is raised for it.
struct DesktopWatch {
    /// A hidden window that stays at the bottom. Whether the desktop is above it is whether
    /// the desktop is being shown; the widget itself cannot tell, because once raised it is
    /// above the desktop either way.
    marker: HWND,
    hook: HWINEVENTHOOK,
    poll: JoinHandle<()>,
    raised: bool,
}

impl DesktopWatch {
    fn start(app: &tauri::AppHandle) -> Result<Self, String> {
        // SAFETY: the class is a system one, both strings are static, and the window is owned
        // by this thread, which destroys it in `drop`.
        let marker = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                MARKER_TITLE,
                WS_POPUP | WS_DISABLED,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
        }
        .map_err(|error| error.to_string())?;
        // A change of foreground window is what usually comes with Show Desktop. This
        // application's own are included: opening the dashboard ends it.
        //
        // SAFETY: `on_foreground` has the signature the API expects, and an out-of-context hook
        // is called on this thread, which pumps messages and removes it in `drop`.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        // Nothing is raised when the desktop already had the foreground, so the order is also
        // looked at on a timer: slow enough to cost nothing, quick enough not to be waited for.
        let app = app.clone();
        let poll = tauri::async_runtime::spawn(async move {
            let mut ticks = tokio::time::interval(Duration::from_millis(250));
            loop {
                ticks.tick().await;
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || follow_show_desktop(&handle));
            }
        });
        Ok(Self { marker, hook, poll, raised: false })
    }

    /// Whether the desktop has been brought above the windows, by Win+D or the taskbar's corner.
    fn desktop_shown(&self) -> bool {
        let Some(desktop) = desktop_window() else { return false };
        // SAFETY: `marker` is this thread's own window. Searching after a window looks at those
        // below it in the order, and one that is gone by now only fails the search.
        unsafe {
            let _ = SetWindowPos(self.marker, Some(HWND_BOTTOM), 0, 0, 0, 0, KEEP_PLACE);
            FindWindowExW(None, Some(desktop), w!("STATIC"), MARKER_TITLE).is_ok()
        }
    }
}

impl Drop for DesktopWatch {
    fn drop(&mut self) {
        self.poll.abort();
        // SAFETY: both were created by this thread and are released once.
        unsafe {
            let _ = UnhookWinEvent(self.hook);
            let _ = DestroyWindow(self.marker);
        }
    }
}

/// Explorer can raise the event before it has finished reordering the windows, so the order is
/// looked at again right after.
unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let Some(app) = APP.get() else { return };
    tauri::async_runtime::spawn(async move {
        let _ = app.run_on_main_thread(|| follow_show_desktop(app));
        tokio::time::sleep(Duration::from_millis(50)).await;
        let _ = app.run_on_main_thread(|| follow_show_desktop(app));
    });
}

/// The window that holds the desktop's icons: `Progman`, or on some versions of Windows a
/// `WorkerW`. Looked up each time, because an Explorer restart replaces it.
fn desktop_window() -> Option<HWND> {
    [w!("Progman"), w!("WorkerW")].into_iter().find_map(|class| {
        let mut previous = None;
        // SAFETY: every name is a static literal, and `previous` is a handle this same
        // enumeration just answered with.
        unsafe {
            while let Ok(window) = FindWindowExW(None, previous, class, PCWSTR::null()) {
                if FindWindowExW(Some(window), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok()
                {
                    return Some(window);
                }
                previous = Some(window);
            }
        }
        None
    })
}

/// Raises the widget above the desktop while the desktop is being shown, and puts it back
/// behind every window afterwards.
fn follow_show_desktop(app: &tauri::AppHandle) {
    let Some(widget) = app.get_webview_window(LABEL) else { return };
    let Ok(hwnd) = widget.hwnd() else { return };
    WATCH.with_borrow_mut(|watch| {
        let Some(watch) = watch else { return };
        let shown = watch.desktop_shown();
        if shown == watch.raised {
            return;
        }
        watch.raised = shown;
        if shown {
            // While tao holds the widget at the bottom it overrides every other order.
            let _ = widget.set_always_on_bottom(false);
            raise_above_desktop(hwnd);
        } else {
            let _ = widget.set_always_on_bottom(true);
        }
        let _ = keep_out_of_switchers(&widget);
        log::write(format!(
            "desktop widget {}",
            if shown { "raised above the desktop" } else { "back behind the windows" }
        ));
    });
}

/// Puts the widget above the desktop but below every other topmost window.
fn raise_above_desktop(widget: HWND) {
    // SAFETY: `widget` is this application's own window, and the others are only read; one that
    // goes away during the walk ends it.
    unsafe {
        let _ = SetWindowPos(widget, Some(HWND_TOPMOST), 0, 0, 0, 0, KEEP_PLACE);
        let mut above = desktop_window();
        while let Some(window) = above.and_then(|window| GetWindow(window, GW_HWNDPREV).ok()) {
            let topmost = GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
            if topmost && window != widget {
                let _ = SetWindowPos(widget, Some(window), 0, 0, 0, 0, KEEP_PLACE);
                return;
            }
            above = Some(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn displays() -> Vec<Display> {
        let display = |name: &str, primary, x, width, height, scale| Display {
            name: name.to_string(),
            primary,
            work_area: PhysicalRect {
                position: PhysicalPosition::new(x, 0),
                size: PhysicalSize::new(width, height),
            },
            scale,
        };
        vec![
            display("left", false, -1920, 1920, 1040, 1.0),
            display("main", true, 0, 3840, 2100, 1.5),
        ]
    }

    fn place_at(saved: Option<(&str, f64, f64)>) -> PhysicalRect<i32, u32> {
        let saved =
            saved.map(|(display, x, y)| DesktopWidgetPosition { display: display.into(), x, y });
        placement(&displays(), saved.as_ref(), 340.0, 200.0).expect("a display is attached")
    }

    #[test]
    fn a_widget_nobody_moved_opens_at_the_top_right_of_the_primary_display() {
        let placed = place_at(None);
        assert_eq!(placed.size, PhysicalSize::new(510, 300), "sized for the display's scaling");
        assert_eq!(placed.position, PhysicalPosition::new(3840 - 510 - 18, 18));
    }

    #[test]
    fn a_saved_place_is_kept_on_its_display_and_given_up_while_that_is_detached() {
        assert_eq!(
            place_at(Some(("left", 100.0, 50.0))).position,
            PhysicalPosition::new(-1820, 50)
        );
        assert_eq!(place_at(Some(("main", 100.0, 50.0))).position, PhysicalPosition::new(150, 75));
        assert_eq!(place_at(Some(("unplugged", 100.0, 50.0))).position, place_at(None).position);
    }

    #[test]
    fn a_place_outside_the_work_area_is_brought_back_inside() {
        assert_eq!(
            place_at(Some(("left", 1900.0, 5000.0))).position,
            PhysicalPosition::new(-352, 828)
        );
        assert_eq!(
            place_at(Some(("left", -80.0, -5.0))).position,
            PhysicalPosition::new(-1908, 12)
        );
    }

    #[test]
    fn a_dragged_widget_snaps_to_the_gap_and_comes_loose_further_in() {
        let dragged_to = |offset| along_edge(offset, 510, 3840, 1.5, SNAP_REACH);
        assert_eq!(dragged_to(40), 18, "pulled to the near edge");
        assert_eq!(dragged_to(60), 60);
        assert_eq!(dragged_to(3290), 3312, "pulled to the far edge");
        assert_eq!(dragged_to(3500), 3312, "held back from leaving");
    }
}
