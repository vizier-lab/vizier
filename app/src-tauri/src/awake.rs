//! Keeps the computer awake while other devices use it. The screen may still turn off, and
//! closing a laptop's lid still puts it to sleep.

/// Ends when dropped.
pub struct Awake(#[allow(dead_code)] system::Hold);

/// Ask the system to stay awake. `Err` says why it will not.
pub async fn hold() -> Result<Awake, String> {
    system::hold(REASON).await.map(Awake)
}

/// Shown by the system's own tools, such as `pmset -g assertions`.
const REASON: &str = "Vizier remote mode is on";

#[cfg(target_os = "macos")]
mod system {
    use objc2::{rc::Retained, runtime::ProtocolObject};
    use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, NSString};

    pub struct Hold(Retained<ProtocolObject<dyn NSObjectProtocol>>);

    // SAFETY: the token is only kept and handed back to `NSProcessInfo`, which is thread-safe.
    unsafe impl Send for Hold {}

    pub async fn hold(reason: &str) -> Result<Hold, String> {
        // It also keeps App Nap away, which would slow the timers of a hidden app.
        let options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::IdleSystemSleepDisabled;
        Ok(Hold(NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, &NSString::from_str(reason))))
    }

    impl Drop for Hold {
        fn drop(&mut self) {
            // SAFETY: the token came from `beginActivityWithOptions_reason` and is ended once.
            unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
        }
    }
}

#[cfg(windows)]
mod system {
    use windows::{
        Win32::{
            Foundation::{CloseHandle, HANDLE},
            System::{
                Power::{PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest},
                Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
            },
        },
        core::{HSTRING, PWSTR},
    };

    pub struct Hold(HANDLE);

    // SAFETY: a power request belongs to the process, not to the thread that made it.
    unsafe impl Send for Hold {}

    pub async fn hold(reason: &str) -> Result<Hold, String> {
        let text = HSTRING::from(reason);
        let context = REASON_CONTEXT {
            Version: 0,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(text.as_ptr().cast_mut()) },
        };
        // SAFETY: `context` and the text it points at outlive the call, which copies them.
        let hold = Hold(unsafe { PowerCreateRequest(&context) }.map_err(|e| e.to_string())?);
        // SAFETY: the handle was just made; a failure drops and closes it.
        unsafe { PowerSetRequest(hold.0, PowerRequestSystemRequired) }.map_err(|e| e.to_string())?;
        Ok(hold)
    }

    impl Drop for Hold {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed once.
            unsafe {
                let _ = PowerClearRequest(self.0, PowerRequestSystemRequired);
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use ashpd::desktop::{
        Request,
        inhibit::{InhibitFlags, InhibitOptions, InhibitProxy},
    };

    pub struct Hold(Option<Request<()>>);

    pub async fn hold(reason: &str) -> Result<Hold, String> {
        let proxy = InhibitProxy::new().await.map_err(|e| e.to_string())?;
        let request = proxy
            .inhibit(None, InhibitFlags::SUSPEND, InhibitOptions::default().set_reason(reason))
            .await
            .map_err(|e| e.to_string())?;
        Ok(Hold(Some(request)))
    }

    impl Drop for Hold {
        fn drop(&mut self) {
            // Without a runtime the app is ending, and the request ends with its connection.
            if let (Some(request), Ok(runtime)) = (self.0.take(), tokio::runtime::Handle::try_current()) {
                runtime.spawn(async move {
                    if let Err(e) = request.close().await {
                        tracing::warn!("could not let the computer sleep again: {e}");
                    }
                });
            }
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn held() -> bool {
        let out = std::process::Command::new("pmset").args(["-g", "assertions"]).output().unwrap();
        let mine = format!("pid {}(", std::process::id());
        String::from_utf8_lossy(&out.stdout).lines().any(|line| line.contains(&mine) && line.contains(REASON))
    }

    #[tokio::test]
    async fn the_system_is_held_awake_until_the_hold_is_dropped() {
        let hold = hold().await.unwrap();
        assert!(held());
        drop(hold);
        assert!(!held());
    }
}
