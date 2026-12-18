//! A profile as lines of a NixOS configuration.

use sysdeck_core::nix::{Config, Value};

use crate::job::Profile;

pub fn lines(profile: &Profile) -> Option<String> {
    let mut config = Config::default();
    config.comment(&format!("sysctl profile {}", profile.name));
    for (key, value) in &profile.settings {
        config.set_in(
            &["boot", "kernel", "sysctl", key],
            Value::Text(value.clone()),
        );
    }
    (!config.is_empty()).then(|| config.render())
}

#[cfg(test)]
mod tests {
    use sysdeck_core::sysctl::builtin;

    use super::*;

    #[test]
    fn each_key_is_a_quoted_name_of_boot_kernel_sysctl() {
        let profile = Profile {
            name: "laptop".into(),
            builtin: true,
            settings: builtin("laptop").unwrap(),
            seen: None,
        };
        let text = lines(&profile).unwrap();
        assert!(
            text.contains("boot.kernel.sysctl.\"vm.swappiness\" = \"30\";"),
            "{text}"
        );
    }
}
