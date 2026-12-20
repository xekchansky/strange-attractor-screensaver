//! The `/c` settings window.
//!
//! The window sets four things: the pinned attractor, the random pool, the
//! colour mode and whether the formula overlay is drawn. The choices are
//! written to the same JSON file an administrator can edit by hand. Every
//! decision the window makes — which boxes are checked, what the pool is, the
//! colour-mode labels — lives in [`crate::dialog_model`], which is
//! platform-neutral and tested on every OS; this module only moves data
//! between the controls and that model.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Once;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, TRUE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{DEFAULT_GUI_FONT, GetStockObject};
use windows_sys::Win32::UI::Controls::{
    BST_CHECKED, ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LVCF_FMT,
    LVCF_WIDTH, LVCFMT_LEFT, LVCOLUMNW, LVIF_STATE, LVIF_TEXT, LVIS_STATEIMAGEMASK, LVITEMW,
    LVM_GETITEMSTATE, LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETEXTENDEDLISTVIEWSTYLE,
    LVM_SETITEMSTATE, LVS_EX_CHECKBOXES, LVS_EX_FULLROWSELECT, LVS_NOCOLUMNHEADER, LVS_REPORT,
    LVS_SHOWSELALWAYS, LVS_SINGLESEL,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRect, BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON,
    CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBS_DROPDOWNLIST, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, GetMessageW, GetSystemMetrics, GetWindowRect,
    IsDialogMessageW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, PostQuitMessage, SM_CXSCREEN,
    SM_CYSCREEN, SW_SHOW, SendMessageW, SetForegroundWindow, ShowWindow, TranslateMessage,
    WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_SETFONT, WS_CAPTION, WS_CHILD, WS_SYSMENU, WS_TABSTOP,
    WS_VISIBLE, WS_VSCROLL,
};

use super::{
    DIALOG_CLASS, PRODUCT_NAME, WindowsError, dialog_background, enable_dpi_awareness,
    module_instance, register_window_class,
};
use crate::args::WindowHandle;
use crate::dialog_model;
use crate::text::wide;
use attractor_core::{AttractorDescriptor, TraceColorMode};
use attractor_shell::Settings;
use attractor_shell::selection;

/// Command id of the OK button.
const OK_ID: usize = 1;
/// Command id of the Cancel button.
const CANCEL_ID: usize = 2;
/// Command id of the attractor combo box.
const COMBO_ID: usize = 3;
/// Command id of the random-pool list view.
const LIST_ID: usize = 4;
/// Command id of the "Select all" button.
const SELECT_ALL_ID: usize = 5;
/// Command id of the "Clear all" button.
const CLEAR_ALL_ID: usize = 6;
/// Command id of the colour-mode combo box.
const MODE_ID: usize = 7;
/// Command id of the overlay check box.
const OVERLAY_ID: usize = 8;

/// Client size of the window at 100 % scaling.
const CLIENT_WIDTH: i32 = 460;
/// Client height at 100 % scaling.
const CLIENT_HEIGHT: i32 = 550;

/// What the window procedure needs to read the controls and save the file.
struct DialogState {
    /// Combo box index → attractor id; index 0 is "random".
    ids: Vec<Option<String>>,
    /// The validated catalog, in list order.
    catalog: Vec<AttractorDescriptor>,
    /// Colour-mode combo index → mode; index 0 is "attractor default".
    modes: Vec<Option<TraceColorMode>>,
    combo: HWND,
    list: HWND,
    mode_combo: HWND,
    overlay: HWND,
    path: PathBuf,
}

thread_local! {
    /// The open settings window, if any.
    static DIALOG: RefCell<Option<DialogState>> = const { RefCell::new(None) };
}

/// Show the settings window and save the chosen settings.
pub fn run(owner: Option<WindowHandle>) -> Result<(), WindowsError> {
    let Some(path) = Settings::environment_path() else {
        return Err(WindowsError::new(
            "%APPDATA% is not set, so the settings file has no home",
        ));
    };
    let settings = match Settings::load(&path) {
        Ok(settings) => settings,
        Err(error) => {
            // A corrupt file must not block the settings window, which is how
            // the user repairs it.
            log::warn!("cannot read the settings: {error}");
            Settings::default()
        }
    };
    let catalog =
        selection::validated_catalog().map_err(|error| WindowsError::new(error.to_string()))?;

    init_common_controls();
    enable_dpi_awareness();
    let instance = module_instance()?;
    register_window_class(DIALOG_CLASS, Some(dialog_procedure), dialog_background())?;

    let owner = owner.map(|handle| handle.value() as isize as HWND);
    let dpi = unsafe {
        match owner {
            Some(owner) => GetDpiForWindow(owner),
            None => GetDpiForSystem(),
        }
    };
    let scale = if dpi == 0 { 1.0 } else { f64::from(dpi) / 96.0 };
    let style = WS_CAPTION | WS_SYSMENU;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: scaled(CLIENT_WIDTH, scale),
        bottom: scaled(CLIENT_HEIGHT, scale),
    };
    unsafe {
        AdjustWindowRect(&mut rect, style, 0);
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let (left, top) = centered_position(owner, width, height);

    let class = wide(DIALOG_CLASS);
    let title = wide(PRODUCT_NAME);
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            style,
            left,
            top,
            width,
            height,
            owner.unwrap_or(std::ptr::null_mut()),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        return Err(WindowsError::last("CreateWindowExW"));
    }

    let modes: Vec<Option<TraceColorMode>> = dialog_model::color_mode_entries()
        .iter()
        .map(|(mode, _)| *mode)
        .collect();
    DIALOG.with(|cell| {
        *cell.borrow_mut() = Some(DialogState {
            ids: std::iter::once(None)
                .chain(catalog.iter().map(|descriptor| Some(descriptor.id.clone())))
                .collect(),
            catalog: catalog.clone(),
            modes,
            combo: std::ptr::null_mut(),
            list: std::ptr::null_mut(),
            mode_combo: std::ptr::null_mut(),
            overlay: std::ptr::null_mut(),
            path,
        });
    });

    let (combo, list, mode_combo, overlay) = create_children(hwnd, &catalog, &settings, scale);
    DIALOG.with(|cell| {
        if let Some(state) = cell.borrow_mut().as_mut() {
            state.combo = combo;
            state.list = list;
            state.mode_combo = mode_combo;
            state.overlay = overlay;
        }
    });

    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
    run_dialog_loop(hwnd);
    DIALOG.with(|cell| {
        *cell.borrow_mut() = None;
    });
    unsafe {
        DestroyWindow(hwnd);
    }
    Ok(())
}

/// Run the dialog's message loop with the standard dialog keyboard behaviour.
///
/// `IsDialogMessageW` gives Tab between controls, Enter for the default OK
/// and Escape as `IDCANCEL`, which is the Cancel button's command id.
fn run_dialog_loop(hwnd: HWND) {
    let mut message = MSG::default();
    loop {
        // A negative return value is an error; either way the loop is over.
        if unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } <= 0 {
            break;
        }
        if unsafe { IsDialogMessageW(hwnd, &message) } == 0 {
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// Register the list-view classes once per process.
fn init_common_controls() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let controls = INITCOMMONCONTROLSEX {
            dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES,
        };
        unsafe {
            InitCommonControlsEx(&controls);
        }
    });
}

/// Create every control, returning the handles the window procedure reads.
fn create_children(
    parent: HWND,
    catalog: &[AttractorDescriptor],
    settings: &Settings,
    scale: f64,
) -> (HWND, HWND, HWND, HWND) {
    let instance = super::module_instance().unwrap_or(std::ptr::null_mut());
    let font = unsafe { GetStockObject(DEFAULT_GUI_FONT) };

    let pin_label_text = wide("Attractor:");
    let pin_label = unsafe {
        create_child(
            "Static",
            pin_label_text.as_ptr(),
            parent,
            WS_CHILD | WS_VISIBLE,
            bounds(16, 18, 380, 20, scale),
            0,
            instance,
        )
    };

    let combo = unsafe {
        create_child(
            "ComboBox",
            std::ptr::null(),
            parent,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST as u32),
            bounds(16, 42, 388, 220, scale),
            COMBO_ID,
            instance,
        )
    };
    fill_combo(combo, catalog, settings);

    let pool_label_text = wide("Random pool  (all or none checked = every attractor)");
    let pool_label = unsafe {
        create_child(
            "Static",
            pool_label_text.as_ptr(),
            parent,
            WS_CHILD | WS_VISIBLE,
            bounds(16, 84, 428, 18, scale),
            0,
            instance,
        )
    };

    let list = unsafe {
        create_child(
            "SysListView32",
            std::ptr::null(),
            parent,
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | LVS_REPORT
                | LVS_SINGLESEL
                | LVS_NOCOLUMNHEADER
                | LVS_SHOWSELALWAYS,
            bounds(16, 106, 428, 230, scale),
            LIST_ID,
            instance,
        )
    };
    fill_list(list, catalog, settings, scale);

    let select_all_text = wide("Select all");
    let select_all = unsafe {
        create_child(
            "Button",
            select_all_text.as_ptr(),
            parent,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
            bounds(16, 344, 100, 28, scale),
            SELECT_ALL_ID,
            instance,
        )
    };
    let clear_all_text = wide("Clear all");
    let clear_all = unsafe {
        create_child(
            "Button",
            clear_all_text.as_ptr(),
            parent,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
            bounds(124, 344, 100, 28, scale),
            CLEAR_ALL_ID,
            instance,
        )
    };

    let mode_label_text = wide("Colour mode:");
    let mode_label = unsafe {
        create_child(
            "Static",
            mode_label_text.as_ptr(),
            parent,
            WS_CHILD | WS_VISIBLE,
            bounds(16, 388, 380, 20, scale),
            0,
            instance,
        )
    };

    let mode_combo = unsafe {
        create_child(
            "ComboBox",
            std::ptr::null(),
            parent,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST as u32),
            bounds(16, 412, 388, 220, scale),
            MODE_ID,
            instance,
        )
    };
    fill_mode_combo(mode_combo, settings);

    let overlay_text = wide("Show the formula overlay");
    let overlay = unsafe {
        create_child(
            "Button",
            overlay_text.as_ptr(),
            parent,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_AUTOCHECKBOX as u32),
            bounds(16, 448, 428, 24, scale),
            OVERLAY_ID,
            instance,
        )
    };
    unsafe {
        SendMessageW(
            overlay,
            BM_SETCHECK,
            if settings.show_overlay {
                BST_CHECKED as WPARAM
            } else {
                0
            },
            0,
        );
    }

    let ok_text = wide("OK");
    let ok = unsafe {
        create_child(
            "Button",
            ok_text.as_ptr(),
            parent,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_DEFPUSHBUTTON as u32),
            bounds(286, 506, 76, 28, scale),
            OK_ID,
            instance,
        )
    };
    let cancel_text = wide("Cancel");
    let cancel = unsafe {
        create_child(
            "Button",
            cancel_text.as_ptr(),
            parent,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | (BS_PUSHBUTTON as u32),
            bounds(366, 506, 76, 28, scale),
            CANCEL_ID,
            instance,
        )
    };

    for child in [
        pin_label, combo, pool_label, list, select_all, clear_all, mode_label, mode_combo, overlay,
        ok, cancel,
    ] {
        if !child.is_null() {
            unsafe {
                SendMessageW(child, WM_SETFONT, font as WPARAM, TRUE as LPARAM);
            }
        }
    }

    (combo, list, mode_combo, overlay)
}

/// Placement of an interactive control at 96-DPI coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

/// Scale a 96-DPI layout rectangle to physical pixels.
fn bounds(x: i32, y: i32, width: i32, height: i32, scale: f64) -> Bounds {
    Bounds {
        x: scaled(x, scale),
        y: scaled(y, scale),
        width: scaled(width, scale),
        height: scaled(height, scale),
    }
}

/// Create one child control with `id` as its command identifier.
unsafe fn create_child(
    class: &str,
    text: *const u16,
    parent: HWND,
    style: u32,
    bounds: Bounds,
    id: usize,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
) -> HWND {
    let class = wide(class);
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            text,
            style,
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            parent,
            id as isize as *mut std::ffi::c_void,
            instance,
            std::ptr::null(),
        )
    }
}

/// Fill the pin combo with "random" and every catalog attractor, then
/// preselect the saved choice.
fn fill_combo(combo: HWND, catalog: &[AttractorDescriptor], settings: &Settings) {
    if combo.is_null() {
        return;
    }
    let random = wide("Random each time");
    unsafe {
        SendMessageW(combo, CB_ADDSTRING, 0, random.as_ptr() as LPARAM);
    }
    for descriptor in catalog {
        let name = wide(&descriptor.name);
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, 0, name.as_ptr() as LPARAM);
        }
    }
    let selected = settings
        .attractor
        .as_deref()
        .and_then(|id| catalog.iter().position(|descriptor| descriptor.id == id))
        .map_or(0, |index| index + 1);
    unsafe {
        SendMessageW(combo, CB_SETCURSEL, selected, 0);
    }
}

/// Fill the pool list: one check-box row per attractor, checked from the
/// saved pool.
fn fill_list(list: HWND, catalog: &[AttractorDescriptor], settings: &Settings, scale: f64) {
    if list.is_null() {
        return;
    }
    unsafe {
        SendMessageW(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            0,
            (LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT) as LPARAM,
        );
    }
    let mut column = LVCOLUMNW {
        mask: LVCF_WIDTH | LVCF_FMT,
        fmt: LVCFMT_LEFT,
        cx: scaled(408, scale),
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            list,
            LVM_INSERTCOLUMNW,
            0,
            &mut column as *mut LVCOLUMNW as LPARAM,
        );
    }
    for (index, descriptor) in catalog.iter().enumerate() {
        let name = wide(&descriptor.name);
        let mut item = LVITEMW {
            mask: LVIF_TEXT,
            iItem: index as i32,
            pszText: name.as_ptr() as *mut u16,
            ..Default::default()
        };
        unsafe {
            SendMessageW(
                list,
                LVM_INSERTITEMW,
                0,
                &mut item as *mut LVITEMW as LPARAM,
            );
        }
    }
    for (index, checked) in dialog_model::checked_from_pool(catalog, &settings.attractors)
        .into_iter()
        .enumerate()
    {
        set_check_state(list, index, checked);
    }
}

/// Fill the colour-mode combo and preselect the saved mode.
fn fill_mode_combo(combo: HWND, settings: &Settings) {
    if combo.is_null() {
        return;
    }
    for (_, label) in dialog_model::color_mode_entries() {
        let label = wide(label);
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
        }
    }
    unsafe {
        SendMessageW(
            combo,
            CB_SETCURSEL,
            dialog_model::color_mode_index(settings.color_mode),
            0,
        );
    }
}

/// Whether the list row at `index` is checked.
fn check_state(list: HWND, index: usize) -> bool {
    let state =
        unsafe { SendMessageW(list, LVM_GETITEMSTATE, index, LVIS_STATEIMAGEMASK as LPARAM) };
    (state >> 12) == 2
}

/// Check or uncheck the list row at `index`.
fn set_check_state(list: HWND, index: usize, checked: bool) {
    if list.is_null() {
        return;
    }
    let mut item = LVITEMW {
        mask: LVIF_STATE,
        state: if checked { 2 << 12 } else { 1 << 12 },
        stateMask: LVIS_STATEIMAGEMASK,
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            list,
            LVM_SETITEMSTATE,
            index,
            &mut item as *mut LVITEMW as LPARAM,
        );
    }
}

/// Set every pool row to `checked`.
fn set_all_checks(checked: bool) {
    DIALOG.with(|cell| {
        if let Some(state) = cell.borrow().as_ref() {
            for index in 0..state.catalog.len() {
                set_check_state(state.list, index, checked);
            }
        }
    });
}

/// Save the controls' state and close the window when it worked.
fn accept(hwnd: HWND) {
    let saved = DIALOG.with(|cell| {
        let mut guard = cell.borrow_mut();
        let state = guard.as_mut()?;
        let index = unsafe { SendMessageW(state.combo, CB_GETCURSEL, 0, 0) };
        let attractor = usize::try_from(index)
            .ok()
            .and_then(|index| state.ids.get(index).cloned().flatten());
        let checked: Vec<bool> = (0..state.catalog.len())
            .map(|index| check_state(state.list, index))
            .collect();
        let attractors =
            dialog_model::pool_from_checks(&state.catalog, &checked).unwrap_or_default();
        let mode_index = unsafe { SendMessageW(state.mode_combo, CB_GETCURSEL, 0, 0) };
        let color_mode = usize::try_from(mode_index)
            .ok()
            .and_then(|index| state.modes.get(index).copied().flatten());
        let show_overlay =
            unsafe { SendMessageW(state.overlay, BM_GETCHECK, 0, 0) == BST_CHECKED as isize };
        let settings = Settings {
            attractor,
            attractors,
            color_mode,
            show_overlay,
        };
        Some((settings.save(&state.path), state.path.clone()))
    });
    match saved {
        Some((Ok(()), _)) => {
            unsafe { DestroyWindow(hwnd) };
        }
        Some((Err(error), path)) => {
            let text = wide(&format!(
                "Cannot save the settings to {}: {error}",
                path.display()
            ));
            let title = wide(PRODUCT_NAME);
            unsafe {
                MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
            }
        }
        None => {}
    }
}

/// The settings window's procedure.
unsafe extern "system" fn dialog_procedure(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            if id == OK_ID {
                accept(hwnd);
                0
            } else if id == CANCEL_ID {
                unsafe { DestroyWindow(hwnd) };
                0
            } else if id == SELECT_ALL_ID {
                set_all_checks(true);
                0
            } else if id == CLEAR_ALL_ID {
                set_all_checks(false);
                0
            } else {
                unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
            }
        }
        WM_CLOSE => {
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

/// Position `width`×`height` in the center of the owner, or of the screen.
fn centered_position(owner: Option<HWND>, width: i32, height: i32) -> (i32, i32) {
    let (left, top, owner_width, owner_height) = match owner {
        Some(owner) => {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(owner, &mut rect) } == 0 {
                screen_bounds()
            } else {
                (
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                )
            }
        }
        None => screen_bounds(),
    };
    (
        left + (owner_width - width) / 2,
        top + (owner_height - height) / 2,
    )
}

/// The primary screen's rectangle.
fn screen_bounds() -> (i32, i32, i32, i32) {
    unsafe {
        (
            0,
            0,
            GetSystemMetrics(SM_CXSCREEN),
            GetSystemMetrics(SM_CYSCREEN),
        )
    }
}

/// A 96-DPI layout coordinate in physical pixels.
fn scaled(value: i32, scale: f64) -> i32 {
    (f64::from(value) * scale).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layout_scales_with_the_dpi() {
        assert_eq!(scaled(100, 1.0), 100);
        assert_eq!(scaled(100, 1.5), 150);
        assert_eq!(scaled(100, 1.25), 125);
    }
}
