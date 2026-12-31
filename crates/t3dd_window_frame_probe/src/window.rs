//! The window: its class, its frame, its messages and the pixels it shows.

use crate::{Area, Buttons, Picture, ProbeError, Request};
use std::cell::Cell;
use std::ffi::c_void;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CAPTION_BUTTON_BOUNDS, DwmDefWindowProc, DwmExtendFrameIntoClientArea,
    DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CLR_INVALID, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetPixel,
    HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics,
    GetWindowRect, MSG, PM_REMOVE, PeekMessageW, RegisterClassExW, SM_CXSCREEN, SM_CYSCREEN,
    SW_SHOW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow,
    SetWindowPos, ShowWindow, UnregisterClassW, WINDOW_EX_STYLE, WM_NCCALCSIZE, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_OVERLAPPEDWINDOW,
};
use windows::core::{PCWSTR, w};

/// Fixed (format): the name of the class of the window, which nothing else reads.
const CLASS_NAME: PCWSTR = w!("t3dd_window_frame_probe");
/// Fixed (format): the bits of a pixel read back.
const PICTURE_BITS: u16 = 32;
/// Fixed (format): the bytes of a pixel read back: blue, green, red, one unused.
const PICTURE_BYTES: usize = 4;

thread_local! {
    /// Whether the compositor reads the messages of the window first, as its caption buttons need.
    static SYSTEM_BUTTONS: Cell<bool> = const { Cell::new(false) };
}

/// An error of `step` in the words of the system.
pub fn failed(step: &'static str) -> impl Fn(windows::core::Error) -> ProbeError {
    move |error| ProbeError {
        step,
        message: error.to_string(),
    }
}

/// An error of `step` whose call gives no reason.
fn refused(step: &'static str) -> ProbeError {
    failed(step)(windows::core::Error::from_thread())
}

/// The window, closed with its class when it goes.
pub struct Window {
    handle: HWND,
    instance: HINSTANCE,
    size: (u32, u32),
}

impl Window {
    /// Opens the window `request` asks for, its whole rectangle given to the image; `visual` when
    /// a visual, not the window, holds the swap chain.
    pub fn open(request: &Request, visual: bool) -> Result<Self, ProbeError> {
        // SAFETY: the context is a constant of the system; the call takes no memory of ours. It
        // fails when the process has its context already, which changes nothing here.
        let _already_set =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // SAFETY: no name asks for the module of this process, which outlives the window.
        let module = unsafe { GetModuleHandleW(None) }.map_err(failed("GetModuleHandleW"))?;
        let instance = HINSTANCE::from(module);
        let ((x, y), (width, height)) = match request.size {
            Some(size) => (request.place, size),
            None => ((0, 0), screen()?),
        };
        SYSTEM_BUTTONS.set(request.buttons == Buttons::System);
        let class = WNDCLASSEXW {
            cbSize: size_of_u32::<WNDCLASSEXW>(),
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        // SAFETY: `class` is filled and lives through the call; its name is a constant and its
        // procedure a function of this program.
        if unsafe { RegisterClassExW(&raw const class) } == 0 {
            return Err(refused("RegisterClassExW"));
        }
        let style = if visual {
            WS_EX_NOREDIRECTIONBITMAP
        } else {
            WINDOW_EX_STYLE::default()
        };
        // SAFETY: the class is registered, the names are constants that end with a zero, and no
        // parameter points to memory of ours.
        let created = unsafe {
            CreateWindowExW(
                style,
                CLASS_NAME,
                CLASS_NAME,
                WS_OVERLAPPEDWINDOW,
                x,
                y,
                signed(width)?,
                signed(height)?,
                None,
                None,
                Some(instance),
                None,
            )
        };
        let handle = match created {
            Ok(handle) => handle,
            Err(error) => {
                unregister(instance);
                return Err(failed("CreateWindowExW")(error));
            }
        };
        let window = Self {
            handle,
            instance,
            size: (width, height),
        };
        if request.buttons == Buttons::System {
            let margins = MARGINS {
                cyTopHeight: signed(request.header_height)?,
                ..Default::default()
            };
            // SAFETY: the window is open and `margins` lives through the call.
            unsafe { DwmExtendFrameIntoClientArea(handle, &raw const margins) }
                .map_err(failed("DwmExtendFrameIntoClientArea"))?;
        }
        // SAFETY: the window is open; the flags leave its place and its size as they are and make
        // it compute its frame again.
        unsafe {
            SetWindowPos(
                handle,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
            )
        }
        .map_err(failed("SetWindowPos"))?;
        Ok(window)
    }

    /// Shows the window in front of the others.
    pub fn show(&self) {
        // SAFETY: the window is open.
        let _was_visible = unsafe { ShowWindow(self.handle, SW_SHOW) };
        // SAFETY: the window is open.
        let _in_front = unsafe { SetForegroundWindow(self.handle) };
    }

    /// The handle of the window, valid while `self` lives.
    pub fn handle(&self) -> HWND {
        self.handle
    }

    /// The width and the height of the window, in pixels.
    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Gives the messages that wait to the window.
    pub fn pump(&self) {
        let mut message = MSG::default();
        loop {
            // SAFETY: `message` is ours and lives through the call; the window is open, on this
            // thread.
            let read =
                unsafe { PeekMessageW(&raw mut message, Some(self.handle), 0, 0, PM_REMOVE) };
            if !read.as_bool() {
                return;
            }
            // SAFETY: `message` was filled by the system just above.
            unsafe { DispatchMessageW(&raw const message) };
        }
    }

    /// Where the system says its caption buttons are; none when it gives no area.
    pub fn caption_buttons(&self) -> Option<Area> {
        let mut bounds = RECT::default();
        // SAFETY: the window is open; the attribute is a `RECT`, and the size given is that of
        // `bounds`, which lives through the call.
        unsafe {
            DwmGetWindowAttribute(
                self.handle,
                DWMWA_CAPTION_BUTTON_BOUNDS,
                (&raw mut bounds).cast::<c_void>(),
                size_of_u32::<RECT>(),
            )
        }
        .ok()?;
        let area = Area {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        };
        (area.left < area.right && area.top < area.bottom).then_some(area)
    }

    /// The colour the screen shows in the middle of the window, as the system packs it.
    pub fn middle(&self) -> Result<u32, ProbeError> {
        let mut place = RECT::default();
        // SAFETY: the window is open and `place` lives through the call.
        unsafe { GetWindowRect(self.handle, &raw mut place) }.map_err(failed("GetWindowRect"))?;
        let (x, y) = (
            i32::midpoint(place.left, place.right),
            i32::midpoint(place.top, place.bottom),
        );
        // SAFETY: no window asks for the whole screen; the context goes back below.
        let screen = unsafe { GetDC(None) };
        // SAFETY: the context is held; a point outside it answers `CLR_INVALID`.
        let color = unsafe { GetPixel(screen, x, y) };
        // SAFETY: the context came from `GetDC` with no window.
        unsafe { ReleaseDC(None, screen) };
        if color.0 == CLR_INVALID {
            return Err(refused("GetPixel"));
        }
        Ok(color.0)
    }

    /// The pixels of the screen under the window.
    pub fn picture(&self) -> Result<Picture, ProbeError> {
        let mut place = RECT::default();
        // SAFETY: the window is open and `place` lives through the call.
        unsafe { GetWindowRect(self.handle, &raw mut place) }.map_err(failed("GetWindowRect"))?;
        let (width, height) = (signed(self.size.0)?, signed(self.size.1)?);
        // SAFETY: no window asks for the whole screen; the context goes back below.
        let screen = unsafe { GetDC(None) };
        // SAFETY: `screen` is a context of the system, valid or null, which the call refuses.
        let memory = unsafe { CreateCompatibleDC(Some(screen)) };
        // SAFETY: as above; the bitmap is deleted below.
        let bitmap = unsafe { CreateCompatibleBitmap(screen, width, height) };
        // SAFETY: the context and the bitmap are ours; the object it held goes back below.
        let before = unsafe { SelectObject(memory, HGDIOBJ::from(bitmap)) };
        // SAFETY: both contexts are held; the system clips the rectangle to them.
        let copied = unsafe {
            BitBlt(
                memory,
                0,
                0,
                width,
                height,
                Some(screen),
                place.left,
                place.top,
                SRCCOPY,
            )
        };
        // SAFETY: the object is the one the context held first: the bitmap is free for the read.
        unsafe { SelectObject(memory, before) };
        let mut layout = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of_u32::<BITMAPINFOHEADER>(),
                biWidth: width,
                // A negative height gives the rows from the top.
                biHeight: -height,
                biPlanes: 1,
                biBitCount: PICTURE_BITS,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let pixels = self.size.0 as usize * self.size.1 as usize;
        let mut bytes = vec![0_u8; pixels * PICTURE_BYTES];
        // SAFETY: `bytes` holds every row of the layout given: `width` pixels of four bytes, whose
        // rows need no padding, `height` times; `layout` lives through the call.
        let rows = unsafe {
            GetDIBits(
                memory,
                bitmap,
                0,
                self.size.1,
                Some(bytes.as_mut_ptr().cast::<c_void>()),
                &raw mut layout,
                DIB_RGB_COLORS,
            )
        };
        // SAFETY: the bitmap is ours and no context holds it.
        let _deleted = unsafe { DeleteObject(HGDIOBJ::from(bitmap)) };
        // SAFETY: the context is ours.
        let _deleted = unsafe { DeleteDC(memory) };
        // SAFETY: the context came from `GetDC` with no window.
        unsafe { ReleaseDC(None, screen) };
        copied.map_err(failed("BitBlt"))?;
        if rows == 0 {
            return Err(refused("GetDIBits"));
        }
        let rgb = bytes
            .as_chunks::<PICTURE_BYTES>()
            .0
            .iter()
            .flat_map(|[blue, green, red, _]| [*red, *green, *blue])
            .collect();
        Ok(Picture {
            width: self.size.0,
            height: self.size.1,
            rgb,
        })
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window is open and of this thread; nothing uses it after.
        let _closed = unsafe { DestroyWindow(self.handle) };
        unregister(self.instance);
    }
}

/// Forgets the class of the window, whose windows are closed.
fn unregister(instance: HINSTANCE) {
    // SAFETY: the name is the constant the class was registered under.
    let _forgotten = unsafe { UnregisterClassW(CLASS_NAME, Some(instance)) };
}

/// The size of `T` as the system asks for it.
#[expect(
    clippy::cast_possible_truncation,
    reason = "the structures of the system take some tens of bytes"
)]
pub fn size_of_u32<T>() -> u32 {
    size_of::<T>() as u32
}

/// `length` as the system takes a length.
pub fn signed(length: u32) -> Result<i32, ProbeError> {
    i32::try_from(length).map_err(|error| ProbeError {
        step: "length",
        message: error.to_string(),
    })
}

/// The width and the height of the main screen, in pixels.
fn screen() -> Result<(u32, u32), ProbeError> {
    // SAFETY: the call reads one number of the system.
    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    // SAFETY: as above.
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    match (u32::try_from(width), u32::try_from(height)) {
        (Ok(width), Ok(height)) if width > 0 && height > 0 => Ok((width, height)),
        _ => Err(ProbeError {
            step: "GetSystemMetrics",
            message: "no main screen".to_owned(),
        }),
    }
}

/// Answers the messages of the window: the whole rectangle goes to the image, and the compositor
/// reads each message first when it draws the caption buttons.
extern "system" fn procedure(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    if SYSTEM_BUTTONS.get() {
        let mut answer = LRESULT::default();
        // SAFETY: the system gives these values for this window; `answer` lives through the call.
        let handled = unsafe { DwmDefWindowProc(window, message, wide, long, &raw mut answer) };
        if handled.as_bool() {
            return answer;
        }
    }
    if message == WM_NCCALCSIZE && wide.0 != 0 {
        return LRESULT::default();
    }
    // SAFETY: the system gives these values for this window.
    unsafe { DefWindowProcW(window, message, wide, long) }
}
