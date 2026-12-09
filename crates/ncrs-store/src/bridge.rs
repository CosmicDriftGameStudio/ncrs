//! The calls into the Swift library (swift/StoreBridge.swift). Every call
//! blocks until StoreKit answers: never call them from the main thread.

use std::ffi::{c_char, CStr, CString};

use crate::status::StoreError;

extern "C" {
    fn ncrs_store_start_listener();
    fn ncrs_store_changes() -> u64;
    fn ncrs_store_status(
        trial_product_id: *const c_char,
        full_product_id: *const c_char,
    ) -> *mut c_char;
    fn ncrs_store_purchase(product_id: *const c_char) -> *mut c_char;
    fn ncrs_store_restore(
        trial_product_id: *const c_char,
        full_product_id: *const c_char,
    ) -> *mut c_char;
    fn ncrs_store_price(product_id: *const c_char) -> *mut c_char;
    fn ncrs_store_free(pointer: *mut c_char);
}

#[allow(unsafe_code)]
pub fn start_listener() {
    // SAFETY: takes no input; the Swift side starts its task once and ignores
    // further calls.
    unsafe { ncrs_store_start_listener() }
}

#[allow(unsafe_code)]
pub fn changes() -> u64 {
    // SAFETY: reads a lock-protected counter, no input.
    unsafe { ncrs_store_changes() }
}

/// The two product ids the bridge tells apart in the entitlements, so the
/// Swift side holds no copy of them.
fn product_ids() -> Result<(CString, CString), StoreError> {
    let as_c_string =
        |id: &str| CString::new(id).map_err(|error| StoreError::Malformed(error.to_string()));
    Ok((
        as_c_string(crate::TRIAL_PRODUCT_ID)?,
        as_c_string(crate::FULL_PRODUCT_ID)?,
    ))
}

pub fn status() -> Result<String, StoreError> {
    let (trial, full) = product_ids()?;
    // SAFETY: both ids are NUL-terminated strings that outlive the call;
    // Swift copies them before returning. The pointer goes straight to `take`.
    #[allow(unsafe_code)]
    take(unsafe { ncrs_store_status(trial.as_ptr(), full.as_ptr()) })
}

pub fn restore() -> Result<String, StoreError> {
    let (trial, full) = product_ids()?;
    // SAFETY: as for `status`.
    #[allow(unsafe_code)]
    take(unsafe { ncrs_store_restore(trial.as_ptr(), full.as_ptr()) })
}

pub fn purchase(product_id: &str) -> Result<String, StoreError> {
    let id = CString::new(product_id).map_err(|error| StoreError::Malformed(error.to_string()))?;
    // SAFETY: `id` is a NUL-terminated string that outlives the call; Swift
    // copies it before returning.
    #[allow(unsafe_code)]
    take(unsafe { ncrs_store_purchase(id.as_ptr()) })
}

/// The price of `product_id` as the App Store shows it in the user's
/// country, or `None` when the store has no answer.
pub fn price(product_id: &str) -> Option<String> {
    let id = CString::new(product_id).ok()?;
    // SAFETY: `id` is a NUL-terminated string that outlives the call; the
    // answer is null or a string for `take`.
    #[allow(unsafe_code)]
    let pointer = unsafe { ncrs_store_price(id.as_ptr()) };
    if pointer.is_null() {
        return None;
    }
    take(pointer).ok().filter(|text| !text.is_empty())
}

/// Copies the answer and gives the C string back to the Swift allocator.
#[allow(unsafe_code)]
fn take(pointer: *mut c_char) -> Result<String, StoreError> {
    if pointer.is_null() {
        return Err(StoreError::Store("no answer from the bridge".to_owned()));
    }
    // SAFETY: non-null, NUL-terminated and allocated by the bridge with
    // strdup; it is read once and freed once with the matching free function.
    let text = unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned();
    free_answer(pointer);
    Ok(text)
}

#[allow(unsafe_code)]
fn free_answer(pointer: *mut c_char) {
    // SAFETY: `pointer` came from the bridge and is not used after this.
    unsafe { ncrs_store_free(pointer) }
}
