//! Whether Chromium can sandbox the pages the agents open on this computer. The runtime only
//! logs it, so the app works it out the same way to tell the person once.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandboxState {
    Sandboxed,
    Unsandboxed(Reason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// Chromium's Windows sandbox needs a broker built with Chromium's own toolchain.
    Windows,
    /// Linux allows neither a setuid helper nor unprivileged user namespaces here.
    LinuxNamespaces,
}

impl Reason {
    pub fn id(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::LinuxNamespaces => "linux-namespaces",
        }
    }
}

/// What the Linux check reads, so tests can answer it.
pub trait System {
    /// Whether `chrome-sandbox` beside the executable is owned by root with the setuid bit.
    fn setuid_helper(&self) -> bool;
    fn env(&self, name: &str) -> Option<String>;
    /// A `/proc/sys` value, trimmed; `None` when the file is missing.
    fn sysctl(&self, path: &str) -> Option<String>;
}

pub fn state() -> SandboxState {
    if cfg!(windows) {
        SandboxState::Unsandboxed(Reason::Windows)
    } else if cfg!(target_os = "linux") {
        linux(&Host)
    } else {
        SandboxState::Sandboxed
    }
}

/// Chromium sandboxes a page on Linux through a setuid helper or user namespaces.
pub fn linux(system: &dyn System) -> SandboxState {
    if system.setuid_helper() || system.env("CHROME_DEVEL_SANDBOX").is_some_and(|v| !v.is_empty()) {
        return SandboxState::Sandboxed;
    }
    let namespaces = system.sysctl("/proc/sys/kernel/unprivileged_userns_clone").is_none_or(|v| v != "0");
    // Ubuntu 23.10 and later stop unprivileged namespaces through AppArmor unless a profile allows them.
    let apparmor = system.sysctl("/proc/sys/kernel/apparmor_restrict_unprivileged_userns").is_none_or(|v| v == "0");
    if namespaces && apparmor {
        SandboxState::Sandboxed
    } else {
        SandboxState::Unsandboxed(Reason::LinuxNamespaces)
    }
}

struct Host;

impl System for Host {
    fn setuid_helper(&self) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            let helper = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("chrome-sandbox")));
            helper
                .and_then(|path| std::fs::metadata(path).ok())
                .is_some_and(|meta| meta.uid() == 0 && meta.mode() & 0o4000 != 0)
        }
        #[cfg(not(unix))]
        false
    }

    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn sysctl(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(Path::new(path)).ok().map(|v| v.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        setuid: bool,
        env: HashMap<&'static str, &'static str>,
        sysctl: HashMap<&'static str, &'static str>,
    }

    impl System for Fake {
        fn setuid_helper(&self) -> bool {
            self.setuid
        }
        fn env(&self, name: &str) -> Option<String> {
            self.env.get(name).map(|v| v.to_string())
        }
        fn sysctl(&self, path: &str) -> Option<String> {
            self.sysctl.get(path).map(|v| v.to_string())
        }
    }

    const CLONE: &str = "/proc/sys/kernel/unprivileged_userns_clone";
    const APPARMOR: &str = "/proc/sys/kernel/apparmor_restrict_unprivileged_userns";
    const OFF: SandboxState = SandboxState::Unsandboxed(Reason::LinuxNamespaces);

    #[test]
    fn a_setuid_helper_sandboxes_whatever_the_kernel_allows() {
        let fake = Fake { setuid: true, sysctl: HashMap::from([(CLONE, "0")]), ..Fake::default() };
        assert_eq!(linux(&fake), SandboxState::Sandboxed);
    }

    #[test]
    fn a_devel_sandbox_counts_as_a_helper() {
        let fake = Fake { env: HashMap::from([("CHROME_DEVEL_SANDBOX", "/usr/local/sbin/chrome-devel-sandbox")]), sysctl: HashMap::from([(CLONE, "0")]), ..Fake::default() };
        assert_eq!(linux(&fake), SandboxState::Sandboxed);
    }

    #[test]
    fn user_namespaces_sandbox_when_nothing_restricts_them() {
        assert_eq!(linux(&Fake::default()), SandboxState::Sandboxed, "neither file: most distributions");
        let fake = Fake { sysctl: HashMap::from([(CLONE, "1"), (APPARMOR, "0")]), ..Fake::default() };
        assert_eq!(linux(&fake), SandboxState::Sandboxed);
    }

    #[test]
    fn namespaces_switched_off_leave_pages_unsandboxed() {
        let fake = Fake { sysctl: HashMap::from([(CLONE, "0")]), ..Fake::default() };
        assert_eq!(linux(&fake), OFF);
    }

    #[test]
    fn apparmor_restricting_namespaces_leaves_pages_unsandboxed() {
        let fake = Fake { sysctl: HashMap::from([(CLONE, "1"), (APPARMOR, "1")]), ..Fake::default() };
        assert_eq!(linux(&fake), OFF);
    }

    #[test]
    fn this_platform_has_a_state() {
        let expected = if cfg!(windows) {
            Some(SandboxState::Unsandboxed(Reason::Windows))
        } else if cfg!(target_os = "macos") {
            Some(SandboxState::Sandboxed)
        } else {
            None
        };
        if let Some(expected) = expected {
            assert_eq!(state(), expected);
        }
    }
}
