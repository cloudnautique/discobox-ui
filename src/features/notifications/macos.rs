//! macOS banners through UNUserNotificationCenter, without blocking and from any thread.
//!
//! notify-rust's macOS backend waits on the main run loop and refuses to run anywhere
//! else, so posts from our worker thread failed with "Mainthread not running". The
//! center's own calls are thread-safe and answer through completion handlers, so
//! nothing here waits for the main thread.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::{NSArray, NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotificationRequest,
    UNNotificationSettings, UNNotificationSound, UNUserNotificationCenter,
};
use std::ptr::NonNull;
use std::sync::{Arc, Mutex};

const NOT_ALLOWED: &str =
    "Notifications are turned off for Discobox. Turn them on in System Settings › Notifications › Discobox.";
const NO_BUNDLE: &str =
    "Notifications only work from Discobox.app. Open the app instead of running the binary from a terminal.";
/// `UNErrorCodeNotificationsNotAllowed`.
const NOT_ALLOWED_CODE: isize = 1;

type Done = Arc<Mutex<Option<Box<dyn FnOnce(Result<(), String>) + Send>>>>;

fn finish(done: &Done, result: Result<(), String>) {
    if let Some(done) = done.lock().ok().and_then(|mut done| done.take()) {
        done(result);
    }
}

fn describe(error: *mut NSError) -> String {
    // SAFETY: the center passes either null or a valid NSError for the call's duration.
    match unsafe { error.as_ref() } {
        Some(error) if error.code() == NOT_ALLOWED_CODE && error.domain().to_string() == "UNErrorDomain" => {
            NOT_ALLOWED.into()
        }
        Some(error) => error.localizedDescription().to_string(),
        None => "macOS gave no reason".into(),
    }
}

/// Posts a banner and reports, from a system queue, whether macOS accepted it. Asks for
/// permission (alert and sound) the first time it is needed.
pub fn post(identifier: &str, title: &str, body: &str, done: impl FnOnce(Result<(), String>) + Send + 'static) {
    let done: Done = Arc::new(Mutex::new(Some(Box::new(done))));
    if NSBundle::mainBundle().bundleIdentifier().is_none() {
        return finish(&done, Err(NO_BUNDLE.into()));
    }
    let (identifier, title, body) = (identifier.to_owned(), title.to_owned(), body.to_owned());
    let on_settings = {
        let done = done.clone();
        RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
            // SAFETY: the pointer is a live settings object for the handler's duration.
            let status = unsafe { settings.as_ref() }.authorizationStatus();
            let (done, identifier, title, body) = (done.clone(), identifier.clone(), title.clone(), body.clone());
            if status == UNAuthorizationStatus::Denied {
                finish(&done, Err(NOT_ALLOWED.into()));
            } else if status == UNAuthorizationStatus::NotDetermined {
                let on_answer = RcBlock::new(move |granted: objc2::runtime::Bool, error: *mut NSError| {
                    if granted.as_bool() {
                        add(&identifier, &title, &body, &done);
                    } else if error.is_null() {
                        finish(&done, Err(NOT_ALLOWED.into()));
                    } else {
                        finish(&done, Err(describe(error)));
                    }
                });
                UNUserNotificationCenter::currentNotificationCenter()
                    .requestAuthorizationWithOptions_completionHandler(
                        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                        &on_answer,
                    );
            } else {
                add(&identifier, &title, &body, &done);
            }
        })
    };
    UNUserNotificationCenter::currentNotificationCenter().getNotificationSettingsWithCompletionHandler(&on_settings);
}

fn add(identifier: &str, title: &str, body: &str, done: &Done) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let request =
        UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(identifier), &content, None);
    let done = done.clone();
    let on_added = RcBlock::new(move |error: *mut NSError| {
        finish(&done, if error.is_null() { Ok(()) } else { Err(describe(error)) });
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .addNotificationRequest_withCompletionHandler(&request, Some(&on_added));
}

/// Takes a delivered banner out of Notification Centre.
pub fn withdraw(identifier: &str) {
    let ids: Retained<NSArray<NSString>> = NSArray::from_retained_slice(&[NSString::from_str(identifier)]);
    UNUserNotificationCenter::currentNotificationCenter().removeDeliveredNotificationsWithIdentifiers(&ids);
}
