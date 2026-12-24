//! "Quit" in the Dock and logging out end a Mac app without closing its window, so nothing else
//! would ask about changes. The delegate of tao has no method for this question. This adds it.
use crate::{UNSAVED, ask_to_quit};
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, ffi, sel};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};
use std::sync::OnceLock;
use std::sync::atomic::Ordering::Relaxed;
use tauri::AppHandle;

static APP: OnceLock<AppHandle> = OnceLock::new();

extern "C-unwind" fn should_terminate(
    _: &AnyObject,
    _: Sel,
    _: *mut AnyObject,
) -> NSApplicationTerminateReply {
    // Without changes it must not object, because that would also stop logging out.
    match APP.get().filter(|_| UNSAVED.load(Relaxed)) {
        Some(app) => {
            ask_to_quit(app);
            NSApplicationTerminateReply::TerminateCancel
        }
        None => NSApplicationTerminateReply::TerminateNow,
    }
}

/// Must run on the main thread, after the delegate was set.
pub fn attach(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let Some(main) = MainThreadMarker::new() else { return };
    let shared = NSApplication::sharedApplication(main);
    let Some(delegate) = shared.delegate() else { return };
    let object: *const AnyObject = (&raw const *delegate).cast();
    // SAFETY: the delegate is a live object, and its class is only extended. The function has the
    // signature of `applicationShouldTerminate:`, which the type string describes: an unsigned
    // long (Q), and an object, a selector and an object as arguments.
    unsafe {
        let class = ffi::object_getClass(object).cast_mut();
        let method = std::mem::transmute::<
            extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply,
            Imp,
        >(should_terminate);
        ffi::class_addMethod(class, sel!(applicationShouldTerminate:), method, c"Q@:@".as_ptr());
    }
    // AppKit looks up the methods of a delegate when it is set.
    shared.setDelegate(Some(&delegate));
}
