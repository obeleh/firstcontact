//! Raw mouse movement on macOS (#126). `NSEvent` deltas, which winit passes
//! on as mouse motion, include the system acceleration curve, so a fast
//! flick and a slow pan over the same distance turn the view by different
//! angles. This reads the relative X/Y counts the mouse itself reports,
//! through an IOKit HID manager on its own run loop thread.
//!
//! Devices without relative reports use system motion. Without Input
//! Monitoring access the game keeps system motion and explains how to
//! enable raw movement in settings.

use bevy::math::Vec2;
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Linear gain, before the existing sensitivity and scope multipliers.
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

// Both axes and the report timestamp must cross the frame boundary together.
static MOTION: std::sync::LazyLock<Mutex<Motion>> = std::sync::LazyLock::new(Mutex::default);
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

#[derive(Default)]
struct Motion {
    active: bool,
    delta: Vec2,
    last: Option<Instant>,
    pending: bool,
}

impl Motion {
    fn report(&mut self, delta: Vec2, now: Instant) {
        if self.active && delta != Vec2::ZERO {
            self.delta += delta;
            self.pending = true;
            self.last = Some(now);
        }
    }

    fn frame(&mut self, system: Vec2, wanted: bool, now: Instant) -> Vec2 {
        if !wanted {
            *self = Self::default();
            return system;
        }
        self.active = true;
        // The same movement can reach AppKit a frame later than IOKit.
        // Never add the accelerated tail to a flick. After a short idle
        // interval a trackpad can take over without changing settings.
        if std::mem::take(&mut self.pending)
            || self
                .last
                .is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(50))
        {
            std::mem::take(&mut self.delta) * SCALE
        } else {
            system
        }
    }
}

pub(super) fn look(system: Vec2, wanted: bool) -> Vec2 {
    if wanted {
        STARTED.get_or_init(|| {
            // Opening an HID manager can request Input Monitoring. Check
            // first so launching or capturing the cursor cannot prompt.
            // SAFETY: the request type is the IOKit listen-event constant.
            if unsafe { IOHIDCheckAccess(LISTEN_EVENT) } != ACCESS_GRANTED {
                STATUS.store(3, Ordering::Relaxed);
                return;
            }
            STATUS.store(1, Ordering::Relaxed);
            if std::thread::Builder::new()
                .name("raw-mouse".into())
                .spawn(run)
                .is_err()
            {
                STATUS.store(4, Ordering::Relaxed);
            }
        });
    }
    MOTION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .frame(system, wanted, Instant::now())
}

type CFTypeRef = *const c_void;
type IOHIDManagerRef = *mut c_void;
type IOHIDValueRef = *mut c_void;
type IOHIDElementRef = *mut c_void;
type IOReturn = i32;
type Callback = extern "C" fn(*mut c_void, IOReturn, *mut c_void, IOHIDValueRef);

const LISTEN_EVENT: u32 = 1;
const ACCESS_GRANTED: u32 = 0;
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
    fn IOHIDCheckAccess(request: u32) -> u32;
    fn IOHIDElementIsRelative(element: IOHIDElementRef) -> u8;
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

extern "C" fn moved(_: *mut c_void, result: IOReturn, _: *mut c_void, value: IOHIDValueRef) {
    if result != 0 || value.is_null() {
        return;
    }
    // SAFETY: IOKit keeps the value and element alive during this callback.
    let delta = unsafe {
        let element = IOHIDValueGetElement(value);
        if element.is_null()
            || IOHIDElementGetUsagePage(element) != GENERIC_DESKTOP
            || IOHIDElementIsRelative(element) == 0
        {
            return;
        }
        match IOHIDElementGetUsage(element) {
            USAGE_X => Vec2::X * IOHIDValueGetIntegerValue(value) as f32,
            USAGE_Y => Vec2::Y * IOHIDValueGetIntegerValue(value) as f32,
            _ => return,
        }
    };
    MOTION
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .report(delta, Instant::now());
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
    fn slow_pan_and_flick_turn_the_same_distance_even_with_delayed_system_motion() {
        let turn = |frames: u32| {
            let mut input = Motion::default();
            let start = Instant::now();
            let mut delta = Vec2::ZERO;
            input.frame(Vec2::ZERO, true, start);
            for i in 0..frames {
                let t = start + Duration::from_millis(16 * i as u64);
                input.report(Vec2::new(240., -120.) / frames as f32, t);
                delta += input.frame(Vec2::splat(900. / (frames * frames) as f32), true, t);
            }
            delta
                + input.frame(
                    Vec2::splat(40.),
                    true,
                    start + Duration::from_millis(16 * frames as u64),
                )
        };
        assert_eq!(turn(1), Vec2::new(240., -120.) * SCALE);
        assert_eq!(turn(1), turn(60));
    }

    #[test]
    fn cancelling_reports_do_not_leak_acceleration_or_stale_menu_motion() {
        let now = Instant::now();
        let mut input = Motion::default();
        assert_eq!(input.frame(Vec2::Y, true, now), Vec2::Y);
        input.report(Vec2::X, now);
        input.report(-Vec2::X, now);
        assert_eq!(input.frame(Vec2::Y, true, now), Vec2::ZERO);
        assert_eq!(
            input.frame(Vec2::Y, true, now + Duration::from_millis(100)),
            Vec2::Y
        );
        input.report(Vec2::X, now);
        assert_eq!(input.frame(Vec2::Y, false, now), Vec2::Y);
        input.report(Vec2::X, now);
        assert_eq!(input.frame(Vec2::ZERO, true, now), Vec2::ZERO);
    }

    #[test]
    fn inactive_look_never_starts_the_reader() {
        assert_eq!(look(Vec2::Y, false), Vec2::Y);
        assert_eq!(status(), Status::Off);
    }
}
