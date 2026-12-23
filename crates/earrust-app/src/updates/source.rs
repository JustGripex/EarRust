//! Where updates come from, and what this run may do with them.

use earrust_update::{Endpoint, Version};

use crate::cli::Options;

#[derive(Clone, Debug)]
pub struct Source {
    pub endpoint: Endpoint,
    /// The version to compare releases with.
    pub current: Version,
    /// Checks by itself and installs what it finds. Without this there is only
    /// the check by hand: a development copy must not replace itself with a
    /// release from GitHub, nor ask there on its own.
    pub complete: bool,
}

impl Source {
    pub fn of(options: &Options) -> Self {
        Self {
            complete: options.update_source.is_some() || !options.is_development(),
            endpoint: options
                .update_source
                .clone()
                .unwrap_or_else(Endpoint::github),
            current: options.pretend_version.clone().unwrap_or_else(own_version),
        }
    }
}

fn own_version() -> Version {
    // Cargo accepts nothing but such versions, so this never falls back. If it
    // did, it would rather offer an update too many than none ever again.
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Version::new(0, 0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = "http://127.0.0.1:8080";

    fn source(args: &[&str]) -> Source {
        let args = args.iter().map(ToString::to_string);
        Source::of(&Options::parse(args).expect("valid"))
    }

    #[test]
    fn the_real_program_does_everything_with_its_own_version() {
        let source = source(&[]);
        assert!(source.complete);
        assert_eq!(source.current.to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn a_development_run_installs_only_from_a_test_server() {
        for development in ["--demo", "--demo-empty", "--read-only"] {
            assert!(!source(&[development]).complete);
            assert!(!source(&[development, "--pretend-version", "0.0.1"]).complete);
            assert!(source(&[development, "--update-source", LOCAL]).complete);
        }
        assert!(!source(&["--config", "settings.ini"]).complete);
    }

    #[test]
    fn a_pretended_version_is_the_one_that_counts() {
        let source = source(&["--demo", "--pretend-version", "0.0.1"]);
        assert_eq!(source.current, Version::new(0, 0, 1));
    }
}
