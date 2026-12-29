use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

pub fn check_crate_dag(root: &Path, errors: &mut Vec<String>) -> Result<()> {
    let internal_crates: HashSet<&str> = [
        "eod-formats",
        "eod-core",
        "eod-cooker",
        "eod-viewport",
        "eod-bridge",
        "eod-plugin-api",
        "eod-telemetry",
        "eod-updater",
        "eod-ffi",
        "eod-cli",
        "eod-kit-mcp",
        "eod-crash-reporter",
        "xtask",
    ]
    .into_iter()
    .collect();

    let allowed: HashMap<&str, HashSet<&str>> = HashMap::from([
        ("eod-formats", HashSet::from([])),
        ("eod-core", HashSet::from(["eod-formats"])),
        ("eod-cooker", HashSet::from(["eod-formats", "eod-core"])),
        ("eod-viewport", HashSet::from(["eod-core"])),
        (
            "eod-bridge",
            HashSet::from(["eod-formats", "eod-core", "eod-cooker"]),
        ),
        ("eod-plugin-api", HashSet::from(["eod-formats", "eod-core"])),
        ("eod-telemetry", HashSet::from([])),
        ("eod-updater", HashSet::from([])),
        (
            "eod-ffi",
            HashSet::from([
                "eod-core",
                "eod-cooker",
                "eod-viewport",
                "eod-bridge",
                "eod-plugin-api",
                "eod-telemetry",
                "eod-updater",
            ]),
        ),
        (
            "eod-cli",
            HashSet::from([
                "eod-formats",
                "eod-core",
                "eod-cooker",
                "eod-bridge",
                "eod-plugin-api",
            ]),
        ),
        ("eod-kit-mcp", HashSet::from(["eod-bridge"])),
        ("eod-crash-reporter", HashSet::from(["eod-telemetry"])),
    ]);

    for parent_dir in ["crates", "apps"] {
        let base = root.join(parent_dir);
        if !base.exists() {
            continue;
        }
        for entry in fs::read_dir(&base)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let manifest_path = entry.path().join("Cargo.toml");
            if !manifest_path.exists() {
                continue;
            }
            let raw = fs::read_to_string(&manifest_path)
                .with_context(|| format!("reading {}", manifest_path.display()))?;
            let value: toml::Value = toml::from_str(&raw)
                .with_context(|| format!("parsing {}", manifest_path.display()))?;

            let pkg_name = value
                .get("package")
                .and_then(|p| p.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or("<unknown>");

            let Some(allowed_deps) = allowed.get(pkg_name) else {
                errors.push(format!(
                    "[Check 4: Crate DAG] Unregistered workspace crate `{pkg_name}` in `{}`",
                    manifest_path.display()
                ));
                continue;
            };

            for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
                let Some(table) = value.get(section).and_then(|v| v.as_table()) else {
                    continue;
                };
                for (dep_key, dep_val) in table {
                    let actual_name = dep_val
                        .as_table()
                        .and_then(|t| t.get("package"))
                        .and_then(|p| p.as_str())
                        .unwrap_or(dep_key.as_str());

                    if internal_crates.contains(actual_name) && !allowed_deps.contains(actual_name) {
                        errors.push(format!(
                            "[Check 4: Crate DAG] Forbidden dependency `{pkg_name}` -> `{actual_name}` in [{section}]"
                        ));
                    }
                }
            }
        }
    }

    Ok(())
}
