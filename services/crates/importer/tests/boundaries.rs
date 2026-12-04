//! The importer parses untrusted files, so it must not even link the code that talks to
//! the database or handles keys (ADR-0012). `deny.toml` bans the same crates; this test
//! fails first, locally, with a clearer message.

// Test helpers outside `#[test]` functions are still test code.
#![allow(clippy::unwrap_used)]

use std::process::Command;

/// Crate names (exact) that must not appear in the importer's dependency tree.
const FORBIDDEN: [&str; 4] = ["pfl-db", "pfl-crypto", "aes-gcm", "tokio-postgres"];
/// Name prefixes that must not appear either (`sqlx`, `sqlx-core`, `sqlx-postgres`…).
const FORBIDDEN_PREFIXES: [&str; 1] = ["sqlx"];

#[test]
fn the_importer_links_no_database_or_key_code() {
    let output = Command::new(env!("CARGO"))
        .args([
            "tree",
            "--package",
            "pfl-importer",
            "--edges",
            "normal,build",
            "--prefix",
            "none",
            "--locked",
            "--offline",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let tree = String::from_utf8(output.stdout).unwrap();
    let names: Vec<&str> = tree
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();

    // Guards against a vacuous pass if the output format ever changes.
    assert!(
        names.contains(&"pfl-platform"),
        "unexpected cargo tree output:\n{tree}"
    );
    for name in names {
        assert!(
            !FORBIDDEN.contains(&name)
                && !FORBIDDEN_PREFIXES
                    .iter()
                    .any(|prefix| name.starts_with(prefix)),
            "pfl-importer must not depend on {name} (ADR-0012)"
        );
    }
}
