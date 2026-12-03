//! Set the Discobox mark before Rune creates its native windows.

pub(crate) const PNG: &[u8] = include_bytes!("../assets/brand/favicon.png");

pub(crate) fn install() -> Result<(), String> {
    // Rune does not parse tooling arguments in release builds with tooling disabled.
    if rune::is_headless()
        || std::env::args_os().any(|arg| arg == "--snap" || arg.to_str().is_some_and(|a| a.starts_with("--snap=")))
    {
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    rune::set_app_id(crate::editor::APP_ID);

    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSBundle, NSString};

        let bundle = NSBundle::mainBundle();
        if bundle.bundleIdentifier().is_some_and(|id| id.isEqualToString(&NSString::from_str(crate::editor::APP_ID)))
            && bundle
                .pathForResource_ofType(Some(&NSString::from_str("Discobox")), Some(&NSString::from_str("icns")))
                .is_some()
        {
            return rune::set_app_icon_choice(rune::AppIcon::Bundle);
        }
    }

    rune::set_app_icon(PNG)
}
