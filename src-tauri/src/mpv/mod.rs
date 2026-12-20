//! Safe wrapper around a single libmpv handle.
//!
//! mpv's client API is thread-safe: commands and properties may be used from any
//! thread, while `wait_event` must only be called from one thread at a time.

pub mod ffi;

use ffi::*;
use std::ffi::{c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Debug, thiserror::Error)]
pub enum MpvError {
    #[error("{0}")]
    Load(String),
    #[error("mpv: {name}: {message} ({code})")]
    Api { name: String, code: i32, message: String },
    #[error("string contains a NUL byte")]
    Nul,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

/// Where libmpv-2.dll is looked for: next to the exe first (dev and installed
/// builds), then the given resource dir.
pub fn candidate_paths(resource_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("libmpv-2.dll"));
            // `cargo test` binaries run from target/<profile>/deps
            if let Some(up) = dir.parent() {
                v.push(up.join("libmpv-2.dll"));
            }
        }
    }
    if let Some(r) = resource_dir {
        v.push(r.join("libmpv-2.dll"));
    }
    v
}

/// Loads libmpv once for the whole process.
pub fn load(resource_dir: Option<&Path>) -> Result<&'static Api, MpvError> {
    let res = API.get_or_init(|| {
        let paths = candidate_paths(resource_dir);
        let mut errors = Vec::new();
        for p in &paths {
            if p.exists() {
                match Api::load(p) {
                    Ok(api) => return Ok(api),
                    Err(e) => errors.push(e),
                }
            }
        }
        if errors.is_empty() {
            Err(format!(
                "libmpv-2.dll not found. Looked in: {}",
                paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
            ))
        } else {
            Err(errors.join("; "))
        }
    });
    res.as_ref().map_err(|e| MpvError::Load(e.clone()))
}

fn api() -> &'static Api {
    API.get()
        .and_then(|r| r.as_ref().ok())
        .expect("libmpv not loaded")
}

fn cstr(s: &str) -> Result<CString, MpvError> {
    CString::new(s).map_err(|_| MpvError::Nul)
}

fn check(name: &str, code: i32) -> Result<(), MpvError> {
    if code >= 0 {
        Ok(())
    } else {
        let message = unsafe { CStr::from_ptr((api().mpv_error_string)(code)) }
            .to_string_lossy()
            .into_owned();
        Err(MpvError::Api { name: name.to_string(), code, message })
    }
}

pub fn client_api_version() -> (u32, u32) {
    let v = unsafe { (api().mpv_client_api_version)() } as u64;
    ((v >> 16) as u32, (v & 0xffff) as u32)
}

/// One mpv player instance.
pub struct Mpv {
    handle: *mut mpv_handle,
}

// The mpv client API is documented as fully thread-safe.
unsafe impl Send for Mpv {}
unsafe impl Sync for Mpv {}

#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    None,
    Flag(bool),
    Int(i64),
    Double(f64),
    Str(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Flag,
    Int,
    Double,
    Str,
}

impl Format {
    fn raw(self) -> mpv_format {
        match self {
            Format::Flag => MPV_FORMAT_FLAG,
            Format::Int => MPV_FORMAT_INT64,
            Format::Double => MPV_FORMAT_DOUBLE,
            Format::Str => MPV_FORMAT_STRING,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Eof,
    Stop,
    Quit,
    Error(i32),
    Other,
}

#[derive(Debug, Clone)]
pub enum Event {
    Shutdown,
    StartFile,
    FileLoaded,
    EndFile(EndReason),
    PlaybackRestart,
    Seek,
    PropertyChange { id: u64, name: String, value: PropValue },
    Log { level: String, prefix: String, text: String },
    Other(i32),
}

impl Mpv {
    /// Creates a handle, applies the given pre-init options and initialises it.
    pub fn new(options: &[(&str, &str)]) -> Result<Self, MpvError> {
        let api = api();
        let handle = unsafe { (api.mpv_create)() };
        if handle.is_null() {
            return Err(MpvError::Load("mpv_create failed".into()));
        }
        let mpv = Mpv { handle };
        for (k, v) in options {
            let (ck, cv) = (cstr(k)?, cstr(v)?);
            check(k, unsafe { (api.mpv_set_option_string)(handle, ck.as_ptr(), cv.as_ptr()) })?;
        }
        check("initialize", unsafe { (api.mpv_initialize)(handle) })?;
        Ok(mpv)
    }

    pub fn command(&self, args: &[&str]) -> Result<(), MpvError> {
        let owned: Vec<CString> = args.iter().map(|a| cstr(a)).collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const i8> = owned.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());
        check(args.first().copied().unwrap_or("command"), unsafe {
            (api().mpv_command)(self.handle, ptrs.as_mut_ptr())
        })
    }

    pub fn set_str(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let (n, v) = (cstr(name)?, cstr(value)?);
        check(name, unsafe { (api().mpv_set_property_string)(self.handle, n.as_ptr(), v.as_ptr()) })
    }

    pub fn set_f64(&self, name: &str, mut value: f64) -> Result<(), MpvError> {
        let n = cstr(name)?;
        check(name, unsafe {
            (api().mpv_set_property)(self.handle, n.as_ptr(), MPV_FORMAT_DOUBLE, &mut value as *mut f64 as *mut c_void)
        })
    }

    pub fn set_flag(&self, name: &str, value: bool) -> Result<(), MpvError> {
        let n = cstr(name)?;
        let mut v: i32 = value as i32;
        check(name, unsafe {
            (api().mpv_set_property)(self.handle, n.as_ptr(), MPV_FORMAT_FLAG, &mut v as *mut i32 as *mut c_void)
        })
    }

    pub fn get_f64(&self, name: &str) -> Result<f64, MpvError> {
        let n = cstr(name)?;
        let mut v: f64 = 0.0;
        check(name, unsafe {
            (api().mpv_get_property)(self.handle, n.as_ptr(), MPV_FORMAT_DOUBLE, &mut v as *mut f64 as *mut c_void)
        })?;
        Ok(v)
    }

    pub fn get_i64(&self, name: &str) -> Result<i64, MpvError> {
        let n = cstr(name)?;
        let mut v: i64 = 0;
        check(name, unsafe {
            (api().mpv_get_property)(self.handle, n.as_ptr(), MPV_FORMAT_INT64, &mut v as *mut i64 as *mut c_void)
        })?;
        Ok(v)
    }

    pub fn get_flag(&self, name: &str) -> Result<bool, MpvError> {
        let n = cstr(name)?;
        let mut v: i32 = 0;
        check(name, unsafe {
            (api().mpv_get_property)(self.handle, n.as_ptr(), MPV_FORMAT_FLAG, &mut v as *mut i32 as *mut c_void)
        })?;
        Ok(v != 0)
    }

    pub fn get_str(&self, name: &str) -> Result<String, MpvError> {
        let n = cstr(name)?;
        let p = unsafe { (api().mpv_get_property_string)(self.handle, n.as_ptr()) };
        if p.is_null() {
            return Err(MpvError::Api { name: name.into(), code: -8, message: "property unavailable".into() });
        }
        let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        unsafe { (api().mpv_free)(p as *mut c_void) };
        Ok(s)
    }

    pub fn observe(&self, id: u64, name: &str, format: Format) -> Result<(), MpvError> {
        let n = cstr(name)?;
        check(name, unsafe { (api().mpv_observe_property)(self.handle, id, n.as_ptr(), format.raw()) })
    }

    pub fn request_log_messages(&self, level: &str) -> Result<(), MpvError> {
        let l = cstr(level)?;
        check("request_log_messages", unsafe { (api().mpv_request_log_messages)(self.handle, l.as_ptr()) })
    }

    /// Wakes a thread blocked in `wait_event`.
    pub fn wakeup(&self) {
        unsafe { (api().mpv_wakeup)(self.handle) }
    }

    /// Waits up to `timeout` seconds. Returns None on timeout.
    /// Must only be called from one thread.
    pub fn wait_event(&self, timeout: f64) -> Option<Event> {
        let ev = unsafe { &*(api().mpv_wait_event)(self.handle, timeout) };
        unsafe { decode_event(ev) }
    }
}

unsafe fn str_or_empty(p: *const i8) -> String {
    if p.is_null() {
        String::new()
    } else {
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}

unsafe fn decode_event(ev: &mpv_event) -> Option<Event> {
    Some(match ev.event_id {
        MPV_EVENT_NONE => return None,
        MPV_EVENT_SHUTDOWN => Event::Shutdown,
        MPV_EVENT_START_FILE => Event::StartFile,
        MPV_EVENT_FILE_LOADED => Event::FileLoaded,
        MPV_EVENT_PLAYBACK_RESTART => Event::PlaybackRestart,
        MPV_EVENT_SEEK => Event::Seek,
        MPV_EVENT_END_FILE => {
            let d = &*(ev.data as *const mpv_event_end_file);
            Event::EndFile(match d.reason {
                MPV_END_FILE_REASON_EOF => EndReason::Eof,
                MPV_END_FILE_REASON_STOP => EndReason::Stop,
                MPV_END_FILE_REASON_QUIT => EndReason::Quit,
                MPV_END_FILE_REASON_ERROR => EndReason::Error(d.error),
                _ => EndReason::Other,
            })
        }
        MPV_EVENT_LOG_MESSAGE => {
            let d = &*(ev.data as *const mpv_event_log_message);
            Event::Log {
                level: str_or_empty(d.level),
                prefix: str_or_empty(d.prefix),
                text: str_or_empty(d.text).trim_end().to_string(),
            }
        }
        MPV_EVENT_PROPERTY_CHANGE => {
            let d = &*(ev.data as *const mpv_event_property);
            let value = if d.data.is_null() {
                PropValue::None
            } else {
                match d.format {
                    MPV_FORMAT_FLAG => PropValue::Flag(*(d.data as *const i32) != 0),
                    MPV_FORMAT_INT64 => PropValue::Int(*(d.data as *const i64)),
                    MPV_FORMAT_DOUBLE => PropValue::Double(*(d.data as *const f64)),
                    MPV_FORMAT_STRING => PropValue::Str(str_or_empty(*(d.data as *const *const i8))),
                    _ => PropValue::None,
                }
            };
            Event::PropertyChange { id: ev.reply_userdata, name: str_or_empty(d.name), value }
        }
        other => Event::Other(other),
    })
}

impl Drop for Mpv {
    fn drop(&mut self) {
        unsafe { (api().mpv_terminate_destroy)(self.handle) }
    }
}
