//! How tuck was started: by Windows at sign-in, or by the user. A start by
//! the user shows the popup, so a first start (or a start from the Start
//! menu) visibly does something; a start at sign-in stays in the tray.

/// Added to the `Run` registry value (see `autostart`), so a start at
/// sign-in can be told apart from a start from the Start menu.
pub const SIGN_IN_ARG: &str = "--sign-in";

/// Whether Windows started tuck at sign-in: the NSIS install's `Run` value
/// passes [`SIGN_IN_ARG`]; the MSIX package's startup task cannot pass
/// arguments, but the package is activated as a startup task.
pub fn started_at_sign_in() -> bool {
    std::env::args().any(|arg| arg == SIGN_IN_ARG) || started_by_startup_task()
}

fn started_by_startup_task() -> bool {
    #[cfg(windows)]
    {
        super::package::family_name().is_some() && imp::activated_as_startup_task()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
mod imp {
    use windows::ApplicationModel::Activation::ActivationKind;
    use windows::ApplicationModel::AppInstance;

    /// For a packaged app only; unpackaged, the call fails, which reads as
    /// "not at sign-in".
    pub fn activated_as_startup_task() -> bool {
        AppInstance::GetActivatedEventArgs()
            .and_then(|args| args.Kind())
            .is_ok_and(|kind| kind == ActivationKind::StartupTask)
    }
}
