//! The environment of a program that isn't Vizier's: a plugin, or a plugin's build. It starts
//! empty and gets only what a program needs to run at all, so that Vizier's own settings and the
//! provider keys people keep in variables never reach it.

use tokio::process::Command;

/// Where programs, the home folder and temporary files are, and the language of messages.
#[cfg(not(windows))]
const PASSED: &[&str] = &["PATH", "HOME", "USER", "LOGNAME", "SHELL", "LANG", "TZ", "TMPDIR", "SSL_CERT_FILE", "SSL_CERT_DIR"];

/// Windows programs also fail to start, or to find the network, without the system's folders.
#[cfg(windows)]
const PASSED: &[&str] = &[
    "PATH", "PATHEXT", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "TEMP", "TMP", "USERPROFILE", "USERNAME",
    "HOMEDRIVE", "HOMEPATH", "APPDATA", "LOCALAPPDATA", "PROGRAMDATA", "PROGRAMFILES", "PROGRAMFILES(X86)",
    "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS", "TZ",
];

fn passes(name: &str) -> bool {
    let known = |allowed: &&str| if cfg!(windows) { allowed.eq_ignore_ascii_case(name) } else { **allowed == *name };
    PASSED.iter().any(|allowed| known(allowed)) || name.starts_with("LC_")
}

/// Replace what `command` would inherit with the few variables above. Call it before adding
/// variables of the program's own.
pub fn clean(command: &mut Command) {
    command.env_clear();
    command.envs(std::env::vars_os().filter(|(name, _)| name.to_str().is_some_and(passes)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_vizier_settings_do_not_pass() {
        for name in ["VIZIER_ENCRYPTION_KEY", "VIZIER_WORKSPACE", "OPENAI_API_KEY", "ANTHROPIC_API_KEY", "AWS_SECRET_ACCESS_KEY", "DATABASE_URL"] {
            assert!(!passes(name), "{name}");
        }
        assert!(passes("PATH"));
        assert!(passes("LC_ALL"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_cleaned_command_sees_only_what_passes() {
        let mut command = Command::new("/usr/bin/env");
        command.env("VIZIER_TEST_ONLY", "1");
        clean(&mut command);
        command.env("ITS_OWN", "yes");
        let output = command.output().await.unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let names: Vec<&str> = text.lines().filter_map(|line| line.split_once('=')).map(|(name, _)| name).collect();
        assert!(names.contains(&"ITS_OWN") && names.contains(&"PATH"), "{names:?}");
        assert!(names.iter().all(|name| *name == "ITS_OWN" || passes(name)), "{names:?}");
    }
}
