mod archive;
mod error;
mod import;
pub mod model;
mod rpc;
mod validate;

pub use error::{Error, Result};
pub use import::convert;
pub use rpc::{send, status};
pub use validate::validate;

use model::Progress;
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::Path;

pub const API_VERSION: u32 = 1;
pub const TRANSFER_VERSION: u32 = 2;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Inspect {
        source: String,
    },
    Convert {
        source: String,
        destination: String,
    },
    Validate {
        package: String,
    },
    Send {
        package: String,
        endpoint: String,
        open: Option<bool>,
        timeout: Option<u64>,
    },
    Status {
        endpoint: String,
        job: String,
    },
}

fn execute(input: &str, progress: &dyn Fn(Progress)) -> Result<Value> {
    if input.len() > 64 * 1024 {
        return Err(Error::new("request_size", "The request exceeds its size limit."));
    }
    let request: Request =
        serde_json::from_str(input).map_err(|_| Error::new("invalid_request", "The request operation or its fields are invalid."))?;
    match request {
        Request::Inspect { source } => {
            let manifest = convert(Path::new(&source), None, progress)?;
            Ok(json!({"report": manifest.report(), "manifest": manifest}))
        }
        Request::Convert { source, destination } => {
            let manifest = convert(Path::new(&source), Some(Path::new(&destination)), progress)?;
            Ok(json!({"report": manifest.report(), "destination": destination}))
        }
        Request::Validate { package } => Ok(json!({"report": validate(Path::new(&package))?.report()})),
        Request::Send {
            package,
            endpoint,
            open,
            timeout,
        } => send(
            Path::new(&package),
            &endpoint,
            open.unwrap_or(true),
            timeout.unwrap_or(300),
            progress,
        ),
        Request::Status { endpoint, job } => status(&endpoint, &job),
    }
}

pub fn call_json(input: &str, progress: &dyn Fn(Progress)) -> String {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| execute(input, progress)));
    let response = match result {
        Ok(Ok(value)) => json!({"ok": true, "result": value}),
        Ok(Err(error)) => json!({"ok": false, "error": error}),
        Err(_) => json!({"ok": false, "error": {"code": "internal_error", "message": "The operation could not be completed."}}),
    };
    response.to_string()
}

pub type ProgressCallback = Option<unsafe extern "C" fn(*mut c_void, *const c_char)>;

#[no_mangle]
pub extern "C" fn pc_api_version() -> u32 {
    API_VERSION
}

#[no_mangle]
pub extern "C" fn pc_transfer_version() -> u32 {
    TRANSFER_VERSION
}

/// The input must point to a valid NUL-terminated UTF-8 string for the duration of the call.
/// Callback arguments are borrowed until the callback returns. The callback must not unwind.
/// The returned string is owned by the library and must be released with pc_free.
#[no_mangle]
pub unsafe extern "C" fn pc_call(input: *const c_char, callback: ProgressCallback, context: *mut c_void) -> *mut c_char {
    let response = if input.is_null() {
        json!({"ok": false, "error": {"code": "invalid_request", "message": "The request is null."}}).to_string()
    } else {
        match unsafe { CStr::from_ptr(input) }.to_str() {
            Ok(input) => call_json(input, &|event| {
                if let Some(callback) = callback {
                    if let Ok(event) = CString::new(serde_json::to_string(&event).unwrap_or_default()) {
                        unsafe { callback(context, event.as_ptr()) };
                    }
                }
            }),
            Err(_) => json!({"ok": false, "error": {"code": "invalid_request", "message": "The request is not UTF-8."}}).to_string(),
        }
    };
    CString::new(response).map(CString::into_raw).unwrap_or(std::ptr::null_mut())
}

/// The pointer must be null or a live result returned by pc_call, and must be released once.
#[no_mangle]
pub unsafe extern "C" fn pc_free(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}
