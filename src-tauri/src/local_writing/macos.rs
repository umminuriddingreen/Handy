//! macOS Accessibility adapter. It reads only the focused writable text control,
//! and replaces an exact selected word. AX ranges and strings use UTF-16 offsets.
use super::{
    correction::{completed_word, completion_added},
    CORRECTIONS, ENABLED, UNDO,
};
use std::{
    ffi::{c_char, c_void, CString},
    ptr,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use tauri::Manager;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

type Ref = *const c_void;
const AX_VALUE_CF_RANGE: u32 = 4;
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Range {
    location: isize,
    length: isize,
}
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateSystemWide() -> Ref;
    fn AXUIElementCopyAttributeValue(element: Ref, attr: Ref, value: *mut Ref) -> i32;
    fn AXUIElementSetAttributeValue(element: Ref, attr: Ref, value: Ref) -> i32;
    fn AXUIElementIsAttributeSettable(element: Ref, attr: Ref, result: *mut u8) -> i32;
    fn AXUIElementGetPid(element: Ref, pid: *mut i32) -> i32;
    fn AXUIElementSetMessagingTimeout(element: Ref, timeout: f32) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> Ref;
    fn AXValueGetValue(value: Ref, kind: u32, result: *mut c_void) -> bool;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(value: Ref);
    fn CFEqual(a: Ref, b: Ref) -> bool;
    fn CFStringCreateWithCString(allocator: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFStringGetLength(value: Ref) -> isize;
    fn CFStringGetCharacters(value: Ref, range: Range, buffer: *mut u16);
    fn CFStringGetTypeID() -> usize;
    fn CFGetTypeID(value: Ref) -> usize;
}
unsafe extern "C" {
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

struct Owned(Ref);
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CFRelease(self.0);
            }
        }
    }
}
fn string(text: &str) -> Option<Owned> {
    let text = CString::new(text).ok()?;
    let p = unsafe { CFStringCreateWithCString(ptr::null(), text.as_ptr(), 0x08000100) };
    (!p.is_null()).then_some(Owned(p))
}
fn attribute(element: Ref, key: &str) -> Option<Owned> {
    let name = string(key)?;
    let mut value = ptr::null();
    let code = unsafe { AXUIElementCopyAttributeValue(element, name.0, &mut value) };
    (code == 0 && !value.is_null()).then_some(Owned(value))
}
fn text(value: Ref) -> Option<String> {
    unsafe {
        if CFGetTypeID(value) != CFStringGetTypeID() {
            return None;
        }
        let len = CFStringGetLength(value);
        if !(0..=100_000).contains(&len) {
            return None;
        }
        let mut chars = vec![0u16; len as usize];
        CFStringGetCharacters(
            value,
            Range {
                location: 0,
                length: len,
            },
            chars.as_mut_ptr(),
        );
        String::from_utf16(&chars).ok()
    }
}
fn set(element: Ref, key: &str, value: Ref) -> bool {
    let Some(name) = string(key) else {
        return false;
    };
    unsafe { AXUIElementSetAttributeValue(element, name.0, value) == 0 }
}
fn set_range(element: Ref, range: Range) -> bool {
    let raw = unsafe { AXValueCreate(AX_VALUE_CF_RANGE, (&range as *const Range).cast()) };
    if raw.is_null() {
        return false;
    }
    let value = Owned(raw);
    set(element, "AXSelectedTextRange", value.0)
}
fn selected_range(element: Ref) -> Option<Range> {
    let value = attribute(element, "AXSelectedTextRange")?;
    let mut range = Range {
        location: 0,
        length: 0,
    };
    unsafe {
        AXValueGetValue(
            value.0,
            AX_VALUE_CF_RANGE,
            (&mut range as *mut Range).cast(),
        )
    }
    .then_some(range)
}
fn writable(element: Ref, key: &str) -> bool {
    let Some(key) = string(key) else {
        return false;
    };
    let mut value = 0;
    unsafe { AXUIElementIsAttributeSettable(element, key.0, &mut value) == 0 && value != 0 }
}

pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}
struct Snapshot {
    element: Owned,
    range: Range,
    prefix: String,
    pid: i32,
}
impl Snapshot {
    fn same(&self, other: &Self) -> bool {
        self.pid == other.pid
            && self.range == other.range
            && self.prefix == other.prefix
            && unsafe { CFEqual(self.element.0, other.element.0) }
    }
}

fn snapshot(system: Ref) -> Option<Snapshot> {
    let element = attribute(system, "AXFocusedUIElement")?;
    unsafe {
        AXUIElementSetMessagingTimeout(element.0, 0.15);
    }
    let role = text(attribute(element.0, "AXRole")?.0)?;
    if !["AXTextField", "AXTextArea", "AXComboBox"].contains(&role.as_str()) {
        return None;
    }
    if let Some(subrole) = attribute(element.0, "AXSubrole").and_then(|v| text(v.0)) {
        if subrole.contains("Secure") {
            return None;
        }
    }
    if !writable(element.0, "AXSelectedText") || !writable(element.0, "AXSelectedTextRange") {
        return None;
    }
    let mut pid = 0;
    if unsafe { AXUIElementGetPid(element.0, &mut pid) } != 0 {
        return None;
    }
    let mut path = [0u8; 4096];
    let len = unsafe { proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    if len <= 0 {
        return None;
    }
    let path = String::from_utf8_lossy(&path[..len as usize]).to_lowercase();
    if [
        "terminal.app/",
        "iterm.app/",
        "visual studio code.app/",
        "cursor.app/",
        "1password.app/",
        "bitwarden.app/",
        "keepassxc.app/",
    ]
    .iter()
    .any(|s| path.contains(s))
    {
        return None;
    }
    let range = selected_range(element.0)?;
    if range.location < 0 || range.length != 0 {
        return None;
    }
    let value = text(attribute(element.0, "AXValue")?.0)?;
    let utf16: Vec<u16> = value.encode_utf16().collect();
    let end = range.location as usize;
    if end > utf16.len() {
        return None;
    }
    let prefix = String::from_utf16_lossy(&utf16[..end]);
    Some(Snapshot {
        element,
        range,
        prefix,
        pid,
    })
}

fn replace(system: Ref, expected: &Snapshot, old: &str, new: &str) -> bool {
    let Some(fresh) = snapshot(system) else {
        return false;
    };
    if !fresh.same(expected) || !fresh.prefix.ends_with(old) {
        return false;
    }
    let len = old.encode_utf16().count() as isize;
    let range = Range {
        location: fresh.range.location - len,
        length: len,
    };
    if range.location < 0 || !set_range(fresh.element.0, range) {
        return false;
    }
    // Verify the actual selected text before making an edit.
    let actual = attribute(fresh.element.0, "AXSelectedText").and_then(|v| text(v.0));
    if actual.as_deref() != Some(old) {
        let _ = set_range(fresh.element.0, fresh.range);
        return false;
    }
    let current = attribute(system, "AXFocusedUIElement");
    if !current
        .as_ref()
        .is_some_and(|c| unsafe { CFEqual(c.0, fresh.element.0) })
    {
        return false;
    }
    let Some(new_value) = string(new) else {
        return false;
    };
    if !set(fresh.element.0, "AXSelectedText", new_value.0) {
        let _ = set_range(fresh.element.0, fresh.range);
        return false;
    }
    let caret = Range {
        location: range.location + new.encode_utf16().count() as isize,
        length: 0,
    };
    set_range(fresh.element.0, caret)
}

pub fn run(app: tauri::AppHandle) {
    let _ = app
        .global_shortcut()
        .on_shortcut("CommandOrControl+Alt+Backspace", |_, _, event| {
            if event.state == ShortcutState::Pressed {
                UNDO.store(true, Ordering::Relaxed);
            }
        });
    let _ = app
        .global_shortcut()
        .on_shortcut("CommandOrControl+Alt+P", |_, _, event| {
            if event.state == ShortcutState::Pressed {
                ENABLED.fetch_xor(true, Ordering::Relaxed);
            }
        });
    let system = Owned(unsafe { AXUIElementCreateSystemWide() });
    if system.0.is_null() {
        return;
    }
    unsafe {
        AXUIElementSetMessagingTimeout(system.0, 0.15);
    }
    let mut previous: Option<Snapshot> = None;
    let mut pending: Option<(Snapshot, Instant)> = None;
    let mut undo: Option<(Snapshot, String, String, Instant)> = None;
    loop {
        std::thread::sleep(Duration::from_millis(70));
        if !trusted() {
            previous = None;
            pending = None;
            continue;
        }
        // Do not interfere with dictation recording or transcription insertion.
        if app
            .try_state::<std::sync::Arc<crate::managers::audio::AudioRecordingManager>>()
            .is_some_and(|audio| audio.is_recording())
        {
            previous = None;
            pending = None;
            continue;
        }
        if UNDO.swap(false, Ordering::Relaxed) {
            if let Some((source, old, new, at)) = undo.take() {
                if at.elapsed() < Duration::from_secs(20) {
                    let _ = replace(system.0, &source, &new, &old);
                }
            }
            previous = None;
            pending = None;
            continue;
        }
        if !ENABLED.load(Ordering::Relaxed) {
            previous = None;
            pending = None;
            continue;
        }
        let Some(current) = snapshot(system.0) else {
            previous = None;
            pending = None;
            continue;
        };
        if let Some((candidate, at)) = &pending {
            if candidate.same(&current) && at.elapsed() > Duration::from_millis(140) {
                if let Some(c) = completed_word(&current.prefix) {
                    let old = format!("{}{}", c.original, c.suffix);
                    let new = format!("{}{}", c.replacement, c.suffix);
                    if replace(system.0, &current, &old, &new) {
                        if let Some(updated) = snapshot(system.0) {
                            undo = Some((updated, old, new, Instant::now()));
                        }
                        CORRECTIONS.fetch_add(1, Ordering::Relaxed);
                        previous = None;
                        pending = None;
                        continue;
                    }
                }
                pending = None;
            } else if !candidate.same(&current) {
                pending = None;
            }
        }
        if let Some(old) = &previous {
            if old.pid == current.pid
                && unsafe { CFEqual(old.element.0, current.element.0) }
                && completion_added(&old.prefix, &current.prefix)
                && completed_word(&current.prefix).is_some()
            {
                pending = Some((current, Instant::now()));
                previous = None;
                continue;
            }
        }
        previous = Some(current);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accessibility_ranges_round_trip_without_rectangle_memory_layout() {
        let expected = Range {
            location: 12,
            length: 8,
        };
        let value =
            Owned(unsafe { AXValueCreate(AX_VALUE_CF_RANGE, (&expected as *const Range).cast()) });
        assert!(!value.0.is_null());
        let mut actual = Range {
            location: 0,
            length: 0,
        };
        assert!(unsafe {
            AXValueGetValue(
                value.0,
                AX_VALUE_CF_RANGE,
                (&mut actual as *mut Range).cast(),
            )
        });
        assert_eq!(actual, expected);
    }
}
