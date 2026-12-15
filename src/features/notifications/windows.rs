use super::Notice;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{HSTRING, Result};

static NEXT_TOAST: AtomicU32 = AtomicU32::new(0);

struct Apartment;

impl Apartment {
    fn initialize() -> Result<Self> {
        // Each notification's close handler stays on the thread that initialized WinRT.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // Balance the successful initialization on this thread after the toast handle is released.
        unsafe { RoUninitialize() };
    }
}

pub(super) fn show(notice: &Notice) -> Result<Box<dyn FnOnce()>> {
    let apartment = Apartment::initialize()?;
    let app = HSTRING::from("Discobox.Desktop");
    let group = HSTRING::from("Rune");
    let tag = HSTRING::from(format!("{:08x}{:08x}", std::process::id(), NEXT_TOAST.fetch_add(1, Ordering::Relaxed)));
    let document = XmlDocument::new()?;
    document.LoadXml(&HSTRING::from(format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape(&notice.title),
        escape(&notice.body),
    )))?;
    let toast = ToastNotification::CreateToastNotification(&document)?;
    toast.SetTag(&tag)?;
    toast.SetGroup(&group)?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app)?;
    notifier.Show(&toast)?;
    Ok(Box::new(move || {
        let _ = notifier.Hide(&toast);
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.RemoveGroupedTagWithId(&tag, &group, &app);
        }
        drop((toast, notifier, apartment));
    }))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
