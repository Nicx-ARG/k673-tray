//! Captura pulsaciones con Windows Raw Input, sin abrir una segunda conexión HID.
//! Solo se aceptan eventos cuyo dispositivo de origen sea el Redragon K673 (258A:010C).

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
        Arc,
    },
    thread,
};

type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Handle = *mut c_void;

const WM_INPUT: u32 = 0x00FF;
const WM_INPUT_DEVICE_CHANGE: u32 = 0x00FE;
const RID_INPUT: u32 = 0x10000003;
const RIDI_DEVICENAME: u32 = 0x20000007;
const RIM_TYPEKEYBOARD: u32 = 1;
const RI_KEY_BREAK: u16 = 0x0001;
const RIDEV_INPUTSINK: u32 = 0x00000100;
const RIDEV_DEVNOTIFY: u32 = 0x00002000;
const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const HWND_MESSAGE: Hwnd = -3isize as Hwnd;

#[repr(C)]
#[allow(non_snake_case)]
struct WndClassW {
    style: u32,
    lpfnWndProc: Option<unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize>,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: Hinstance,
    hIcon: Handle,
    hCursor: Handle,
    hbrBackground: Handle,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
#[allow(non_snake_case)]
struct RawInputDevice {
    usUsagePage: u16,
    usUsage: u16,
    dwFlags: u32,
    hwndTarget: Hwnd,
}

#[repr(C)]
#[allow(non_snake_case)]
struct RawInputHeader {
    dwType: u32,
    dwSize: u32,
    hDevice: Handle,
    wParam: usize,
}

#[repr(C)]
#[allow(non_snake_case)]
struct RawKeyboard {
    MakeCode: u16,
    Flags: u16,
    Reserved: u16,
    VKey: u16,
    Message: u32,
    ExtraInformation: u32,
}

#[repr(C)]
#[allow(non_snake_case)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[allow(non_snake_case)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt: Point,
    lPrivate: u32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(window_class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Hinstance,
        parameter: *mut c_void,
    ) -> Hwnd;
    fn RegisterRawInputDevices(
        devices: *const RawInputDevice,
        number: u32,
        size: u32,
    ) -> i32;
    fn GetMessageW(message: *mut Msg, window: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(message: *const Msg) -> i32;
    fn DispatchMessageW(message: *const Msg) -> isize;
    fn DefWindowProcW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> isize;
    fn GetRawInputData(
        input: Handle,
        command: u32,
        data: *mut c_void,
        size: *mut u32,
        header_size: u32,
    ) -> u32;
    fn GetRawInputDeviceInfoW(
        device: Handle,
        command: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(module_name: *const u16) -> Hinstance;
    fn GetLastError() -> u32;
}

struct Context {
    sender: SyncSender<u8>,
    enabled: Arc<AtomicBool>,
    worker_thread: thread::Thread,
    device_matches: HashMap<usize, bool>,
    keys_down: HashSet<(usize, u16)>,
}

thread_local! {
    static CONTEXT: RefCell<Option<Context>> = const { RefCell::new(None) };
}

/// Inicia un hilo con una ventana de mensajes oculta. Raw Input entrega el identificador
/// del dispositivo físico de origen, lo que permite descartar todos los teclados ajenos.
pub fn spawn_listener(sender: SyncSender<u8>, enabled: Arc<AtomicBool>, worker_thread: thread::Thread) {
    thread::spawn(move || {
        if let Err(error) = run_message_loop(sender, enabled, worker_thread) {
            let dir = crate::session::app_dir();
            crate::session::log(&dir, &format!("Raw Input no pudo iniciarse: {error}"));
        }
    });
}

fn run_message_loop(sender: SyncSender<u8>, enabled: Arc<AtomicBool>, worker_thread: thread::Thread) -> Result<(), String> {
    CONTEXT.with(|slot| {
        *slot.borrow_mut() = Some(Context {
            sender,
            enabled,
            worker_thread,
            device_matches: HashMap::new(),
            keys_down: HashSet::new(),
        });
    });

    let class_name: Vec<u16> = "K673StudioRawInput".encode_utf16().chain(Some(0)).collect();
    let instance = unsafe { GetModuleHandleW(ptr::null()) };
    if instance.is_null() {
        return Err(format!("GetModuleHandleW devolvió nulo ({})", unsafe { GetLastError() }));
    }

    let window_class = WndClassW {
        style: 0,
        lpfnWndProc: Some(window_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: ptr::null_mut(),
        hCursor: ptr::null_mut(),
        hbrBackground: ptr::null_mut(),
        lpszMenuName: ptr::null(),
        lpszClassName: class_name.as_ptr(),
    };

    let registered = unsafe { RegisterClassW(&window_class) };
    if registered == 0 {
        let error = unsafe { GetLastError() };
        if error != ERROR_CLASS_ALREADY_EXISTS {
            return Err(format!("RegisterClassW falló ({error})"));
        }
    }

    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            ptr::null_mut(),
            instance,
            ptr::null_mut(),
        )
    };
    if window.is_null() {
        return Err(format!("CreateWindowExW falló ({})", unsafe { GetLastError() }));
    }

    let device = RawInputDevice {
        usUsagePage: 0x01,
        usUsage: 0x06,
        dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
        hwndTarget: window,
    };
    let registered = unsafe {
        RegisterRawInputDevices(
            &device,
            1,
            size_of::<RawInputDevice>() as u32,
        )
    };
    if registered == 0 {
        return Err(format!("RegisterRawInputDevices falló ({})", unsafe { GetLastError() }));
    }

    let mut message: Msg = unsafe { zeroed() };
    loop {
        let result = unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) };
        if result == -1 {
            return Err(format!("GetMessageW falló ({})", unsafe { GetLastError() }));
        }
        if result == 0 {
            break;
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

unsafe extern "system" fn window_proc(
    window: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        WM_INPUT => {
            handle_raw_input(lparam);
            // Windows requiere DefWindowProc para completar la limpieza de WM_INPUT.
            DefWindowProcW(window, message, wparam, lparam)
        }
        WM_INPUT_DEVICE_CHANGE => {
            CONTEXT.with(|slot| {
                if let Some(context) = slot.borrow_mut().as_mut() {
                    context.device_matches.clear();
                    context.keys_down.clear();
                }
            });
            0
        }
        _ => DefWindowProcW(window, message, wparam, lparam),
    }
}

unsafe fn handle_raw_input(raw_input_handle: isize) {
    let header_size = size_of::<RawInputHeader>() as u32;
    let mut byte_count = 0u32;
    let first = GetRawInputData(
        raw_input_handle as Handle,
        RID_INPUT,
        ptr::null_mut(),
        &mut byte_count,
        header_size,
    );
    if first == u32::MAX
        || byte_count < (size_of::<RawInputHeader>() + size_of::<RawKeyboard>()) as u32
        || byte_count > 4096
    {
        return;
    }

    // u64 garantiza la alineación requerida por RAWINPUT en Windows x64.
    let mut storage = vec![0u64; (byte_count as usize + size_of::<u64>() - 1) / size_of::<u64>()];
    let read = GetRawInputData(
        raw_input_handle as Handle,
        RID_INPUT,
        storage.as_mut_ptr().cast::<c_void>(),
        &mut byte_count,
        header_size,
    );
    if read == u32::MAX || read < (size_of::<RawInputHeader>() + size_of::<RawKeyboard>()) as u32 {
        return;
    }

    let bytes = storage.as_ptr().cast::<u8>();
    let header = ptr::read_unaligned(bytes.cast::<RawInputHeader>());
    if header.dwType != RIM_TYPEKEYBOARD
        || header.dwSize < (size_of::<RawInputHeader>() + size_of::<RawKeyboard>()) as u32
        || header.hDevice.is_null()
    {
        return;
    }

    let keyboard = ptr::read_unaligned(
        bytes.add(size_of::<RawInputHeader>()).cast::<RawKeyboard>(),
    );
    if keyboard.VKey == 0xFF {
        return;
    }

    let device_id = header.hDevice as usize;
    CONTEXT.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(context) = slot.as_mut() else {
            return;
        };
        if !is_k673_device(context, device_id) {
            return;
        }

        let key = (device_id, keyboard.VKey);
        if keyboard.Flags & RI_KEY_BREAK != 0 {
            context.keys_down.remove(&key);
            return;
        }

        // Las repeticiones automáticas de Windows no generan eventos nuevos.
        if context.keys_down.insert(key) && context.enabled.load(Ordering::Acquire) {
            if let Some(usage) = virtual_key_to_hid_usage(keyboard.VKey) {
                if context.sender.try_send(usage).is_ok() {
                    // Despierta el worker para procesar la pulsación sin esperar al siguiente frame.
                    context.worker_thread.unpark();
                }
            }
        }
    });
}

fn is_k673_device(context: &mut Context, device_id: usize) -> bool {
    if let Some(matches) = context.device_matches.get(&device_id) {
        return *matches;
    }

    let mut character_count = 0u32;
    let query = unsafe {
        GetRawInputDeviceInfoW(
            device_id as Handle,
            RIDI_DEVICENAME,
            ptr::null_mut(),
            &mut character_count,
        )
    };
    if query == u32::MAX || character_count == 0 || character_count > 32768 {
        context.device_matches.insert(device_id, false);
        return false;
    }

    // El API pide un buffer alineado a DWORD, aunque el contenido sea UTF-16.
    let name_length = character_count as usize;
    let mut name_storage = vec![0u32; (name_length + 1) / 2];
    let name_ptr = name_storage.as_mut_ptr().cast::<u16>();
    let read = unsafe {
        GetRawInputDeviceInfoW(
            device_id as Handle,
            RIDI_DEVICENAME,
            name_ptr.cast::<c_void>(),
            &mut character_count,
        )
    };
    if read == u32::MAX {
        context.device_matches.insert(device_id, false);
        return false;
    }

    let copied_chars = (read as usize / size_of::<u16>()).min(name_length);
    let name = unsafe { std::slice::from_raw_parts(name_ptr, copied_chars) };
    let path = String::from_utf16_lossy(name).to_ascii_uppercase();
    let matches = path.contains("VID_258A&PID_010C");
    context.device_matches.insert(device_id, matches);
    matches
}

/// Convierte VK_* a los usos HID que ya consume el motor de efectos.
fn virtual_key_to_hid_usage(vkey: u16) -> Option<u8> {
    if (0x41..=0x5A).contains(&vkey) {
        return Some((vkey - 0x41 + 0x04) as u8);
    }
    if (0x31..=0x39).contains(&vkey) {
        return Some((vkey - 0x31 + 0x1E) as u8);
    }

    Some(match vkey {
        0x30 => 0x27, // 0
        0x08 => 0x2A, // Backspace
        0x09 => 0x2B, // Tab
        0x0D => 0x28, // Enter
        0x10 | 0xA0 => 0xE1, // Shift izquierdo / genérico
        0x11 | 0xA2 => 0xE0, // Ctrl izquierdo / genérico
        0x12 | 0xA4 => 0xE2, // Alt izquierdo / genérico
        0x14 => 0x39, // Caps Lock
        0x1B => 0x29, // Escape
        0x20 => 0x2C, // Space
        0x21 => 0x4B, // Page Up
        0x22 => 0x4E, // Page Down
        0x25 => 0x50, // Left
        0x26 => 0x52, // Up
        0x27 => 0x4F, // Right
        0x28 => 0x51, // Down
        0x2D => 0x49, // Insert
        0x2E => 0x4C, // Delete
        0x5B => 0xE3, // Left Windows
        0x70..=0x7B => (vkey - 0x70 + 0x3A) as u8, // F1-F12
        0xA1 => 0xE5, // Right Shift
        0xA3 => 0xE4, // Right Ctrl
        0xA5 => 0xE6, // Right Alt
        0xBA => 0x33, // Tecla Ñ en distribución española
        0xBB => 0x2E, // =
        0xBC => 0x36, // ,
        0xBD => 0x2D, // -
        0xBE => 0x37, // .
        0xBF => 0x38, // /
        0xC0 => 0x35, // Tecla de acento grave
        0xDB => 0x2F, // [
        0xDC => 0x31, // \
        0xDD => 0x30, // ]
        0xDE => 0x34, // '
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::virtual_key_to_hid_usage;

    #[test]
    fn maps_letters_digits_and_spanish_layout_keys() {
        assert_eq!(virtual_key_to_hid_usage(b'A' as u16), Some(0x04));
        assert_eq!(virtual_key_to_hid_usage(b'Z' as u16), Some(0x1D));
        assert_eq!(virtual_key_to_hid_usage(b'1' as u16), Some(0x1E));
        assert_eq!(virtual_key_to_hid_usage(b'0' as u16), Some(0x27));
        assert_eq!(virtual_key_to_hid_usage(0xBA), Some(0x33));
        assert_eq!(virtual_key_to_hid_usage(0x70), Some(0x3A));
        assert_eq!(virtual_key_to_hid_usage(0x7B), Some(0x45));
        assert_eq!(virtual_key_to_hid_usage(0xFF), None);
    }
}
