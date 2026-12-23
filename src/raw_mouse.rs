//! Raw mouse movement on macOS (#126). `NSEvent` deltas, which winit passes
//! on as mouse motion, include the system acceleration curve, so a fast
//! flick and a slow pan over the same distance turn the view by different
//! angles. This reads the relative X/Y counts the mouse itself reports,
//! through an IOKit HID manager on its own run loop thread.
//!
//! Trackpads and the Magic Mouse send no such counts, so mouse look keeps
//! the system deltas whenever no raw counts arrived. Reading HID input may
//! need the Input Monitoring permission; without it the game keeps the
//! system deltas and the settings menu says why.

use bevy::math::Vec2;
use std::ffi::{c_char, c_void};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI64, AtomicU8, Ordering};

/// Raw counts per point of system movement at normal speed, so sensitivity
/// 1.0 feels about the same with raw input on.
const SCALE: f32 = 1.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Status {
    Off,
    Starting,
    Reading,
    /// macOS refused access to HID input (Input Monitoring).
    Denied,
    Failed,
}

static X: AtomicI64 = AtomicI64::new(0);
static Y: AtomicI64 = AtomicI64::new(0);
static STATUS: AtomicU8 = AtomicU8::new(0);
static STARTED: OnceLock<()> = OnceLock::new();

pub(super) fn status() -> Status {
    match STATUS.load(Ordering::Relaxed) {
        0 => Status::Off,
        1 => Status::Starting,
        2 => Status::Reading,
        3 => Status::Denied,
        _ => Status::Failed,
    }
}

/// The counts gathered since the last call. Starts the reader the first
/// time raw input is wanted; while it is not, counts are dropped.
pub(super) fn take(wanted: bool) -> Vec2 {
    let counts = Vec2::new(
        X.swap(0, Ordering::Relaxed) as f32,
        Y.swap(0, Ordering::Relaxed) as f32,
    );
    if !wanted {
        return Vec2::ZERO;
    }
    STARTED.get_or_init(|| {
        STATUS.store(1, Ordering::Relaxed);
        let spawned = std::thread::Builder::new()
            .name("raw-mouse".into())
            .spawn(run);
        if spawned.is_err() {
            STATUS.store(4, Ordering::Relaxed);
        }
    });
    counts
}

/// Mouse-look movement for one frame: a mouse's raw counts when any
/// arrived, otherwise the system deltas, which is all a trackpad sends.
pub(super) fn pick(system: Vec2, counts: Vec2) -> Vec2 {
    if counts == Vec2::ZERO {
        system
    } else {
        counts * SCALE
    }
}

type CFTypeRef = *const c_void;
type IOHIDManagerRef = *mut c_void;
type IOHIDValueRef = *mut c_void;
type IOHIDElementRef = *mut c_void;
type IOReturn = i32;
type Callback = extern "C" fn(*mut c_void, IOReturn, *mut c_void, IOHIDValueRef);

const GENERIC_DESKTOP: u32 = 0x01;
const MOUSE: u32 = 0x02;
const USAGE_X: u32 = 0x30;
const USAGE_Y: u32 = 0x31;
const NOT_PERMITTED: IOReturn = 0xE000_02E2_u32 as i32;
const UTF8: u32 = 0x0800_0100;
const SINT32: isize = 3;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    static kCFRunLoopDefaultMode: CFTypeRef;
    fn CFDictionaryCreateMutable(
        allocator: CFTypeRef,
        capacity: isize,
        keys: *const c_void,
        values: *const c_void,
    ) -> *mut c_void;
    fn CFDictionarySetValue(dict: *mut c_void, key: CFTypeRef, value: CFTypeRef);
    fn CFStringCreateWithCString(
        allocator: CFTypeRef,
        text: *const c_char,
        encoding: u32,
    ) -> CFTypeRef;
    fn CFNumberCreate(allocator: CFTypeRef, kind: isize, value: *const c_void) -> CFTypeRef;
    fn CFRelease(object: CFTypeRef);
    fn CFRunLoopGetCurrent() -> CFTypeRef;
    fn CFRunLoopRun();
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDManagerCreate(allocator: CFTypeRef, options: u32) -> IOHIDManagerRef;
    fn IOHIDManagerSetDeviceMatching(manager: IOHIDManagerRef, matching: CFTypeRef);
    fn IOHIDManagerRegisterInputValueCallback(
        manager: IOHIDManagerRef,
        callback: Callback,
        context: *mut c_void,
    );
    fn IOHIDManagerScheduleWithRunLoop(
        manager: IOHIDManagerRef,
        run_loop: CFTypeRef,
        mode: CFTypeRef,
    );
    fn IOHIDManagerOpen(manager: IOHIDManagerRef, options: u32) -> IOReturn;
    fn IOHIDValueGetElement(value: IOHIDValueRef) -> IOHIDElementRef;
    fn IOHIDValueGetIntegerValue(value: IOHIDValueRef) -> isize;
    fn IOHIDElementGetUsagePage(element: IOHIDElementRef) -> u32;
    fn IOHIDElementGetUsage(element: IOHIDElementRef) -> u32;
}

extern "C" fn moved(_: *mut c_void, _: IOReturn, _: *mut c_void, value: IOHIDValueRef) {
    // SAFETY: IOKit passes a valid value, and its element, for the call.
    let (page, usage, amount) = unsafe {
        let element = IOHIDValueGetElement(value);
        if element.is_null() {
            return;
        }
        (
            IOHIDElementGetUsagePage(element),
            IOHIDElementGetUsage(element),
            IOHIDValueGetIntegerValue(value) as i64,
        )
    };
    match (page, usage) {
        (GENERIC_DESKTOP, USAGE_X) => X.fetch_add(amount, Ordering::Relaxed),
        (GENERIC_DESKTOP, USAGE_Y) => Y.fetch_add(amount, Ordering::Relaxed),
        _ => return,
    };
}

/// Opens every mouse and runs the thread's run loop for good.
fn run() {
    // SAFETY: plain CoreFoundation and IOKit calls; every object created
    // here lives on this thread and the manager lives for the process.
    unsafe {
        let manager = IOHIDManagerCreate(std::ptr::null(), 0);
        if manager.is_null() {
            STATUS.store(4, Ordering::Relaxed);
            return;
        }
        let matching = CFDictionaryCreateMutable(
            std::ptr::null(),
            0,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        for (key, number) in [
            (c"DeviceUsagePage", GENERIC_DESKTOP as i32),
            (c"DeviceUsage", MOUSE as i32),
        ] {
            let key = CFStringCreateWithCString(std::ptr::null(), key.as_ptr(), UTF8);
            let number = CFNumberCreate(std::ptr::null(), SINT32, (&raw const number).cast());
            CFDictionarySetValue(matching, key, number);
            CFRelease(key);
            CFRelease(number);
        }
        IOHIDManagerSetDeviceMatching(manager, matching);
        CFRelease(matching);
        IOHIDManagerRegisterInputValueCallback(manager, moved, std::ptr::null_mut());
        IOHIDManagerScheduleWithRunLoop(manager, CFRunLoopGetCurrent(), kCFRunLoopDefaultMode);
        let opened = IOHIDManagerOpen(manager, 0);
        STATUS.store(
            match opened {
                0 => 2,
                NOT_PERMITTED => 3,
                _ => 4,
            },
            Ordering::Relaxed,
        );
        if opened == 0 {
            CFRunLoopRun();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_counts_replace_system_motion_only_when_a_mouse_sent_some() {
        let system = Vec2::new(12., -3.);
        assert_eq!(
            pick(system, Vec2::ZERO),
            system,
            "trackpads keep system motion"
        );
        assert_eq!(pick(system, Vec2::new(4., 1.)), Vec2::new(4., 1.) * SCALE);
        assert_eq!(
            pick(Vec2::ZERO, Vec2::new(0., 2.)),
            Vec2::new(0., 2.) * SCALE
        );
    }

    #[test]
    fn unwanted_raw_input_never_starts_the_reader() {
        X.fetch_add(5, Ordering::Relaxed);
        assert_eq!(take(false), Vec2::ZERO);
        assert_eq!(status(), Status::Off);
        assert_eq!(X.load(Ordering::Relaxed), 0, "stale counts are dropped");
    }
}
