//! The modules that come with Kipferl.
//!
//! `generated_modules.rs` is written from the runtime's own module registry and
//! compared with it by `crates/kipferl-runtime/tests/builtin_modules.rs`. `build`,
//! `check` and the choice of the runtime profile all read it, so no other list of
//! modules belongs in this program.

#[path = "generated_modules.rs"]
mod generated;

pub use generated::MODULES;

/// Whether a program can import exactly this name. `urllib` having `parse` does
/// not make `urllib.request` a module.
pub fn contains(name: &str) -> bool {
    MODULES.iter().any(|(module, _)| *module == name)
}

/// Whether this package contains nothing but modules, so that every name
/// imported from it has to be one.
pub fn is_namespace(name: &str) -> bool {
    generated::NAMESPACES.contains(&name)
}

/// What the full runtime adds that this module needs. `None` means that the core
/// runtime has the module, or that nobody has it.
pub fn full_runtime_capability(name: &str) -> Option<&'static str> {
    let mut candidate = Some(name);
    while let Some(current) = candidate {
        if let Some((_, feature)) = MODULES.iter().find(|(module, _)| *module == current) {
            return feature.map(describe);
        }
        candidate = current.rsplit_once('.').map(|(parent, _)| parent);
    }
    None
}

/// Name a runtime feature for people. A new feature shows its own name.
fn describe(feature: &'static str) -> &'static str {
    match feature {
        "archives" => "archive",
        "formats" => "extended format",
        "http" => "HTTP/TLS",
        "interactive" => "interactive Ratatui",
        "library" => "extended standard library",
        "sqlite" => "SQLite",
        _ => feature,
    }
}

#[cfg(test)]
mod tests {
    use super::{MODULES, contains, full_runtime_capability, is_namespace};

    #[test]
    fn submodule_names_are_exact_and_private_modules_are_unknown() {
        for name in ["urllib.parse", "os.path", "collections.abc", "__future__"] {
            assert!(contains(name), "{name}");
        }
        for name in ["urllib.request", "os.nothing", "_json", "posix", "asyncio"] {
            assert!(!contains(name), "{name}");
        }
        assert!(is_namespace("xml.etree"));
        assert!(!is_namespace("collections"));
    }

    #[test]
    fn a_package_and_its_modules_need_the_same_runtime() {
        // `from package import module` names only the package, so a difference
        // would let a program end up with a runtime that lacks the module.
        for (name, _) in MODULES {
            if let Some((parent, _)) = name.rsplit_once('.') {
                assert_eq!(
                    full_runtime_capability(name),
                    full_runtime_capability(parent),
                    "{name}"
                );
            }
        }
        assert_eq!(full_runtime_capability("http.server"), Some("HTTP/TLS"));
        assert_eq!(
            full_runtime_capability("calendar"),
            Some("extended standard library")
        );
        assert_eq!(full_runtime_capability("requests"), None);
    }
}
