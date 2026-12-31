//! On macOS, quitting from the menu (Cmd Q), from the Dock or at logout ends
//! the process without closing the window. This asks before that happens.

use std::cell::RefCell;

use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, ffi, sel};
use objc2_app_kit::{NSApplication, NSApplicationTerminateReply};

thread_local! {
    static MAY_QUIT: RefCell<Option<Box<dyn Fn() -> bool>>> = RefCell::default();
}

extern "C-unwind" fn should_terminate(
    _delegate: &AnyObject,
    _selector: Sel,
    _sender: &AnyObject,
) -> NSApplicationTerminateReply {
    let may_quit = MAY_QUIT.with_borrow(|may_quit| may_quit.as_ref().is_none_or(|f| f()));
    if may_quit {
        NSApplicationTerminateReply::TerminateNow
    } else {
        NSApplicationTerminateReply::TerminateCancel
    }
}

/// Makes the application call `may_quit` before it terminates. Call it on the
/// main thread, once the window exists.
pub fn install(may_quit: impl Fn() -> bool + 'static) {
    let main_thread = MainThreadMarker::new().expect("called on the main thread");
    let application = NSApplication::sharedApplication(main_thread);
    let delegate = application
        .delegate()
        .expect("the windowing library sets a delegate");
    MAY_QUIT.set(Some(Box::new(may_quit)));

    let object: &AnyObject = delegate.as_ref();
    let class: *const AnyClass = object.class();
    let method: extern "C-unwind" fn(_, _, _) -> _ = should_terminate;
    // SAFETY: the signature of `should_terminate` is the one of
    // `applicationShouldTerminate:`, as described by the type encoding.
    let added = unsafe {
        ffi::class_addMethod(
            class.cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<extern "C-unwind" fn(_, _, _) -> _, Imp>(method),
            c"Q@:@".as_ptr(),
        )
    };
    assert!(added.as_bool(), "the delegate already decides on quitting");
    // AppKit may only look at the methods of a delegate when it is set.
    application.setDelegate(Some(&delegate));
}
