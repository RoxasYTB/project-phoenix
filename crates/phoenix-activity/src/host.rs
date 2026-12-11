use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub enum ToHost {
    Open { html: String, base: String, title: String, width: i32, height: i32 },
    Post(Value),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FromHost {
    Ready,
    Message(Value),
    Closed,
    Failed(String),
}

impl ToHost {
    pub fn encode(&self) -> String {
        let v = match self {
            Self::Open { html, base, title, width, height } => {
                serde_json::json!({ "open": { "html": html, "base": base, "title": title, "width": width, "height": height } })
            }
            Self::Post(m) => serde_json::json!({ "post": m }),
            Self::Close => serde_json::json!({ "close": true }),
        };
        v.to_string()
    }

    pub fn decode(line: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(line).ok()?;
        if let Some(o) = v.get("open") {
            let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            let n = |k: &str, d: i32| o.get(k).and_then(Value::as_i64).map_or(d, |x| x as i32);
            return Some(Self::Open { html: s("html"), base: s("base"), title: s("title"), width: n("width", 1024), height: n("height", 640) });
        }
        if let Some(m) = v.get("post") {
            return Some(Self::Post(m.clone()));
        }
        v.get("close").map(|_| Self::Close)
    }
}

impl FromHost {
    pub fn encode(&self) -> String {
        let v = match self {
            Self::Ready => serde_json::json!({ "ready": true }),
            Self::Message(m) => serde_json::json!({ "message": m }),
            Self::Closed => serde_json::json!({ "closed": true }),
            Self::Failed(e) => serde_json::json!({ "failed": e }),
        };
        v.to_string()
    }

    pub fn decode(line: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(line).ok()?;
        if v.get("ready").is_some() {
            return Some(Self::Ready);
        }
        if let Some(m) = v.get("message") {
            let m = match m {
                Value::String(s) => serde_json::from_str(s).ok()?,
                other => other.clone(),
            };
            return Some(Self::Message(m));
        }
        if let Some(e) = v.get("failed") {
            return Some(Self::Failed(e.as_str().unwrap_or_default().to_owned()));
        }
        v.get("closed").map(|_| Self::Closed)
    }
}

pub fn delivery_script(message: &Value) -> String {
    format!("window.__phoenixDeliver&&window.__phoenixDeliver({})", message.to_string().replace("</", "<\\/"))
}

#[cfg(target_os = "linux")]
pub fn supported() -> bool {
    linux::Api::get().is_ok()
}

#[cfg(not(target_os = "linux"))]
pub fn supported() -> bool {
    false
}

#[cfg(target_os = "linux")]
pub fn run() -> i32 {
    linux::run()
}

#[cfg(not(target_os = "linux"))]
pub fn run() -> i32 {
    println!("{}", FromHost::Failed("no system webview on this platform".into()).encode());
    1
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::VecDeque;
    use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_void};
    use std::io::{BufRead, Write};
    use std::sync::{Mutex, OnceLock};

    use libloading::Library;

    use super::{FromHost, ToHost, delivery_script};

    type P = *mut c_void;
    type GCallback = unsafe extern "C" fn();

    pub struct Api {
        _libs: Vec<Library>,
        gtk_init_check: unsafe extern "C" fn(*mut c_int, *mut *mut *mut c_char) -> c_int,
        gtk_window_new: unsafe extern "C" fn(c_int) -> P,
        gtk_window_set_title: unsafe extern "C" fn(P, *const c_char),
        gtk_window_set_default_size: unsafe extern "C" fn(P, c_int, c_int),
        gtk_container_add: unsafe extern "C" fn(P, P),
        gtk_widget_show_all: unsafe extern "C" fn(P),
        gtk_widget_destroy: unsafe extern "C" fn(P),
        gtk_main: unsafe extern "C" fn(),
        gtk_main_quit: unsafe extern "C" fn(),
        g_signal_connect_data: unsafe extern "C" fn(P, *const c_char, GCallback, P, P, c_uint) -> c_long,
        g_idle_add: unsafe extern "C" fn(unsafe extern "C" fn(P) -> c_int, P) -> c_uint,
        g_free: unsafe extern "C" fn(P),
        ucm_new: unsafe extern "C" fn() -> P,
        ucm_register: unsafe extern "C" fn(P, *const c_char) -> c_int,
        view_new_with_ucm: unsafe extern "C" fn(P) -> P,
        view_load_alternate_html: unsafe extern "C" fn(P, *const c_char, *const c_char, *const c_char),
        view_evaluate_javascript: unsafe extern "C" fn(P, *const c_char, isize, *const c_char, *const c_char, P, P, P),
        js_result_get_js_value: unsafe extern "C" fn(P) -> P,
        jsc_value_to_string: unsafe extern "C" fn(P) -> *mut c_char,
        permission_deny: unsafe extern "C" fn(P),
    }

    // SAFETY: the function pointers are only called on the GTK main thread, except g_idle_add which GLib documents as thread-safe.
    unsafe impl Send for Api {}
    // SAFETY: see the Send impl above; the struct is immutable after loading.
    unsafe impl Sync for Api {}

    fn open(names: &[&str]) -> Result<Library, String> {
        let mut last = String::new();
        for n in names {
            // SAFETY: loading system GTK/WebKit libraries whose initialisers are safe to run.
            match unsafe { Library::new(n) } {
                Ok(l) => return Ok(l),
                Err(e) => last = e.to_string(),
            }
        }
        Err(last)
    }

    fn sym<T: Copy>(lib: &Library, name: &str) -> Result<T, String> {
        let symbol = format!("{name}\0");
        // SAFETY: T is the function pointer type matching the C prototype of the named GTK/WebKit/GLib symbol.
        unsafe { lib.get::<T>(symbol.as_bytes()) }.map(|s| *s).map_err(|e| format!("{name}: {e}"))
    }

    impl Api {
        pub fn get() -> Result<&'static Api, String> {
            static API: OnceLock<Result<Api, String>> = OnceLock::new();
            API.get_or_init(Self::load).as_ref().map_err(Clone::clone)
        }

        fn load() -> Result<Api, String> {
            let glib = open(&["libglib-2.0.so.0"])?;
            let gobject = open(&["libgobject-2.0.so.0"])?;
            let gtk = open(&["libgtk-3.so.0"])?;
            let webkit = open(&["libwebkit2gtk-4.1.so.0", "libwebkit2gtk-4.0.so.37"])?;
            let jsc = open(&["libjavascriptcoregtk-4.1.so.0", "libjavascriptcoregtk-4.0.so.18"])?;
            let api = Api {
                gtk_init_check: sym(&gtk, "gtk_init_check")?,
                gtk_window_new: sym(&gtk, "gtk_window_new")?,
                gtk_window_set_title: sym(&gtk, "gtk_window_set_title")?,
                gtk_window_set_default_size: sym(&gtk, "gtk_window_set_default_size")?,
                gtk_container_add: sym(&gtk, "gtk_container_add")?,
                gtk_widget_show_all: sym(&gtk, "gtk_widget_show_all")?,
                gtk_widget_destroy: sym(&gtk, "gtk_widget_destroy")?,
                gtk_main: sym(&gtk, "gtk_main")?,
                gtk_main_quit: sym(&gtk, "gtk_main_quit")?,
                g_signal_connect_data: sym(&gobject, "g_signal_connect_data")?,
                g_idle_add: sym(&glib, "g_idle_add")?,
                g_free: sym(&glib, "g_free")?,
                ucm_new: sym(&webkit, "webkit_user_content_manager_new")?,
                ucm_register: sym(&webkit, "webkit_user_content_manager_register_script_message_handler")?,
                view_new_with_ucm: sym(&webkit, "webkit_web_view_new_with_user_content_manager")?,
                view_load_alternate_html: sym(&webkit, "webkit_web_view_load_alternate_html")?,
                view_evaluate_javascript: sym(&webkit, "webkit_web_view_evaluate_javascript")?,
                js_result_get_js_value: sym(&webkit, "webkit_javascript_result_get_js_value")?,
                jsc_value_to_string: sym(&jsc, "jsc_value_to_string")?,
                permission_deny: sym(&webkit, "webkit_permission_request_deny")?,
                _libs: vec![glib, gobject, gtk, webkit, jsc],
            };
            Ok(api)
        }
    }

    struct Ui {
        window: usize,
        view: usize,
    }

    static INBOX: Mutex<VecDeque<ToHost>> = Mutex::new(VecDeque::new());
    static UI: Mutex<Option<Ui>> = Mutex::new(None);

    fn emit(m: &FromHost) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", m.encode());
        let _ = out.flush();
    }

    fn cstring(s: &str) -> CString {
        CString::new(s.replace('\0', "")).unwrap_or_default()
    }

    unsafe extern "C" fn on_message(_ucm: P, result: P, _data: P) {
        let Ok(api) = Api::get() else { return };
        // SAFETY: result is the WebKitJavascriptResult passed by the signal; the returned JSCValue is owned by it.
        let value = unsafe { (api.js_result_get_js_value)(result) };
        if value.is_null() {
            return;
        }
        // SAFETY: value is a live JSCValue; the returned string is newly allocated and freed with g_free below.
        let text = unsafe { (api.jsc_value_to_string)(value) };
        if text.is_null() {
            return;
        }
        // SAFETY: text is a NUL-terminated UTF-8 string returned by JavaScriptCore.
        let s = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
        // SAFETY: text was allocated by GLib.
        unsafe { (api.g_free)(text.cast()) };
        emit(&FromHost::Message(serde_json::Value::String(s)));
    }

    unsafe extern "C" fn on_permission(_view: P, request: P, _data: P) -> c_int {
        if let Ok(api) = Api::get() {
            // SAFETY: request is the WebKitPermissionRequest passed by the signal.
            unsafe { (api.permission_deny)(request) };
        }
        1
    }

    unsafe extern "C" fn on_destroy(_window: P, _data: P) {
        *UI.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        if let Ok(api) = Api::get() {
            // SAFETY: called on the GTK main thread from a signal handler.
            unsafe { (api.gtk_main_quit)() };
        }
    }

    unsafe fn connect(api: &Api, object: P, signal: &str, handler: GCallback) {
        let name = cstring(signal);
        // SAFETY: object is a live GObject and handler matches the signal's C signature.
        unsafe { (api.g_signal_connect_data)(object, name.as_ptr(), handler, std::ptr::null_mut(), std::ptr::null_mut(), 0) };
    }

    unsafe fn open_window(api: &Api, html: &str, base: &str, title: &str, width: i32, height: i32) {
        // SAFETY: all calls run on the GTK main thread after gtk_init_check succeeded.
        unsafe {
            let ucm = (api.ucm_new)();
            let handler = cstring("phoenix");
            (api.ucm_register)(ucm, handler.as_ptr());
            let on_message: unsafe extern "C" fn(P, P, P) = on_message;
            connect(api, ucm, "script-message-received::phoenix", std::mem::transmute::<unsafe extern "C" fn(P, P, P), GCallback>(on_message));
            let view = (api.view_new_with_ucm)(ucm);
            let on_permission: unsafe extern "C" fn(P, P, P) -> c_int = on_permission;
            connect(api, view, "permission-request", std::mem::transmute::<unsafe extern "C" fn(P, P, P) -> c_int, GCallback>(on_permission));
            let window = (api.gtk_window_new)(0);
            let t = cstring(title);
            (api.gtk_window_set_title)(window, t.as_ptr());
            (api.gtk_window_set_default_size)(window, width, height);
            let on_destroy: unsafe extern "C" fn(P, P) = on_destroy;
            connect(api, window, "destroy", std::mem::transmute::<unsafe extern "C" fn(P, P), GCallback>(on_destroy));
            (api.gtk_container_add)(window, view);
            let (h, b) = (cstring(html), cstring(base));
            (api.view_load_alternate_html)(view, h.as_ptr(), b.as_ptr(), b.as_ptr());
            (api.gtk_widget_show_all)(window);
            *UI.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Ui { window: window as usize, view: view as usize });
        }
    }

    unsafe extern "C" fn drain(_data: P) -> c_int {
        let Ok(api) = Api::get() else { return 0 };
        let pending: Vec<ToHost> = INBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner).drain(..).collect();
        for m in pending {
            match m {
                ToHost::Open { html, base, title, width, height } => {
                    // SAFETY: drain runs as a GLib idle callback on the GTK main thread.
                    unsafe { open_window(api, &html, &base, &title, width, height) };
                    emit(&FromHost::Ready);
                }
                ToHost::Post(message) => {
                    let view = UI.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().map(|u| u.view);
                    if let Some(view) = view {
                        let script = cstring(&delivery_script(&message));
                        let null = std::ptr::null_mut();
                        // SAFETY: view is the live WebKitWebView created in open_window; no callback is requested.
                        unsafe { (api.view_evaluate_javascript)(view as P, script.as_ptr(), -1, std::ptr::null(), std::ptr::null(), null, null, null) };
                    }
                }
                ToHost::Close => {
                    let window = UI.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref().map(|u| u.window);
                    match window {
                        // SAFETY: window is the live GtkWindow; destroying it emits "destroy" which quits the loop.
                        Some(w) => unsafe { (api.gtk_widget_destroy)(w as P) },
                        // SAFETY: on the GTK main thread.
                        None => unsafe { (api.gtk_main_quit)() },
                    }
                }
            }
        }
        0
    }

    fn wake() {
        if let Ok(api) = Api::get() {
            // SAFETY: g_idle_add may be called from any thread.
            unsafe { (api.g_idle_add)(drain, std::ptr::null_mut()) };
        }
    }

    pub fn run() -> i32 {
        let api = match Api::get() {
            Ok(a) => a,
            Err(e) => {
                emit(&FromHost::Failed(e));
                return 1;
            }
        };
        // SAFETY: GTK is initialised once, on this thread, which then runs the main loop.
        if unsafe { (api.gtk_init_check)(std::ptr::null_mut(), std::ptr::null_mut()) } == 0 {
            emit(&FromHost::Failed("no display for the activity window".into()));
            return 1;
        }
        std::thread::Builder::new()
            .name("phoenix-activity-stdin".into())
            .spawn(|| {
                for line in std::io::stdin().lock().lines() {
                    let Ok(line) = line else { break };
                    if let Some(m) = ToHost::decode(&line) {
                        INBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push_back(m);
                        wake();
                    }
                }
                INBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push_back(ToHost::Close);
                wake();
            })
            .ok();
        // SAFETY: the GTK main loop runs on the thread that initialised GTK.
        unsafe { (api.gtk_main)() };
        emit(&FromHost::Closed);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn host_messages_round_trip_as_single_lines() {
        let open = ToHost::Open { html: "<p>\n</p>".into(), base: "https://discord.com/activities/1".into(), title: "A".into(), width: 800, height: 600 };
        let line = open.encode();
        assert!(!line.contains('\n'));
        assert_eq!(ToHost::decode(&line), Some(open));
        assert_eq!(ToHost::decode(&ToHost::Post(json!([1, {}])).encode()), Some(ToHost::Post(json!([1, {}]))));
        let from = FromHost::Message(json!("[0,{\"v\":1}]")).encode();
        assert_eq!(FromHost::decode(&from), Some(FromHost::Message(json!([0, { "v": 1 }]))));
        assert_eq!(FromHost::decode(&FromHost::Closed.encode()), Some(FromHost::Closed));
        assert!(delivery_script(&json!(["</script>"])).contains("<\\/script>"));
    }
}
