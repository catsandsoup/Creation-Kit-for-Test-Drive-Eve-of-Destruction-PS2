use crate::{harness_dag, harness_ledger};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::Command;
use walkdir::WalkDir;

const MAX_NON_BLANK_LOC: usize = 450;

#[derive(Debug, Deserialize)]
struct LocAllowlist {
    #[serde(default)]
    allow: Vec<LocAllowEntry>,
}

#[derive(Debug, Deserialize)]
struct LocAllowEntry {
    path: String,
    max_loc: usize,
    reason: String,
}

pub fn run(root: &Path) -> Result<()> {
    let mut errors = Vec::new();

    check_root_lock(root, &mut errors)?;
    check_no_python_or_loose_scripts(root, &mut errors)?;
    check_file_size_cap(root, &mut errors)?;
    harness_dag::check_crate_dag(root, &mut errors)?;
    harness_ledger::check_ledger_and_wf2_mirror(root, &mut errors)?;
    harness_ledger::check_ui_vocabulary(root, &mut errors)?;
    check_anti_cheat_tests(root, &mut errors)?;

    if !errors.is_empty() {
        eprintln!("harness-check FAILED with {} violation(s):", errors.len());
        for (idx, err) in errors.iter().enumerate() {
            eprintln!("  {}. {err}", idx + 1);
        }
        bail!("harness-check failed");
    }

    println!("harness-check PASSED (all 7 guardrails green).");
    Ok(())
}

fn check_root_lock(root: &Path, errors: &mut Vec<String>) -> Result<()> {
    let allowed_files: HashSet<&str> = [
        "Cargo.toml",
        "Cargo.lock",
        "CLAUDE.md",
        "README.md",
        ".gitignore",
        ".gitattributes",
    ]
    .into_iter()
    .collect();

    let allowed_dirs: HashSet<&str> = [
        "crates",
        "apps",
        "reference",
        "docs",
        "xtask",
        ".github",
        ".git",
        ".cargo",
        "target",
    ]
    .into_iter()
    .collect();

    for entry in fs::read_dir(root).with_context(|| format!("reading root {}", root.display()))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".DS_Store" {
            continue;
        }
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            if !allowed_dirs.contains(name.as_str()) {
                errors.push(format!("[Check 1: Root Lock] Unauthorized root directory: `{name}`"));
            }
        } else if !allowed_files.contains(name.as_str()) {
            errors.push(format!("[Check 1: Root Lock] Unauthorized root file: `{name}`"));
        }
    }
    Ok(())
}

fn check_no_python_or_loose_scripts(root: &Path, errors: &mut Vec<String>) -> Result<()> {
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git" && name != "target"
        })
    {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(path);
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext == "py" {
            errors.push(format!("[Check 2: Zero Python] Banned Python file: `{rel_str}`"));
        }

        let in_crates_or_apps = rel_str.starts_with("crates/") || rel_str.starts_with("apps/");
        if in_crates_or_apps && matches!(ext.as_str(), "sh" | "bat" | "command") {
            errors.push(format!(
                "[Check 2: Loose Script Ban] Banned script inside crates/apps: `{rel_str}`"
            ));
        }
    }
    Ok(())
}

fn check_file_size_cap(root: &Path, errors: &mut Vec<String>) -> Result<()> {
    let allowlist_path = root.join("xtask/loc_allowlist.toml");
    let mut allow_map: HashMap<String, usize> = HashMap::new();
    if allowlist_path.exists() {
        let raw = fs::read_to_string(&allowlist_path)?;
        let parsed: LocAllowlist = toml::from_str(&raw)
            .with_context(|| format!("parsing {}", allowlist_path.display()))?;
        for item in parsed.allow {
            if item.reason.trim().is_empty() {
                errors.push(format!(
                    "[Check 3: LOC Cap] Allowlist entry `{}` missing owner reason",
                    item.path
                ));
            }
            allow_map.insert(item.path, item.max_loc);
        }
    }

    for dir in ["crates", "apps", "xtask"] {
        let base = root.join(dir);
        if !base.exists() {
            continue;
        }
        for entry in WalkDir::new(&base) {
            let entry = entry?;
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap_or(path);
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str.contains("/generated/")
                || rel_str.contains("/.build/")
                || rel_str.contains("/bin/")
                || rel_str.contains("/obj/")
            {
                continue;
            }
            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
            if !matches!(ext, "rs" | "swift" | "cs" | "xaml") {
                continue;
            }
            let content = fs::read_to_string(path)?;
            let non_blank = content.lines().filter(|l| !l.trim().is_empty()).count();
            let limit = allow_map.get(&rel_str).copied().unwrap_or(MAX_NON_BLANK_LOC);
            if non_blank > limit {
                errors.push(format!(
                    "[Check 3: LOC Cap] `{rel_str}` has {non_blank} non-blank lines (max {limit})"
                ));
            }
        }
    }
    Ok(())
}

fn check_anti_cheat_tests(root: &Path, errors: &mut Vec<String>) -> Result<()> {
    let mut fixture_bump_approved = false;

    for dir in ["crates", "apps"] {
        let base = root.join(dir);
        if !base.exists() {
            continue;
        }
        for entry in WalkDir::new(&base) {
            let entry = entry?;
            if !entry.file_type().is_file() {
                continue;
            }
            if entry.path().extension().and_then(|s| s.to_str()) != Some("rs") {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            let content = fs::read_to_string(entry.path())?;
            if content.contains("// fixture-bump-approved:") {
                fixture_bump_approved = true;
            }
            let is_integration_test = rel.contains("/tests/");
            if is_integration_test || content.contains("#[cfg(test)]") || content.contains("#[test]")
            {
                lint_test_file(&rel, &content, is_integration_test, errors);
            }
        }
    }

    // Rule E: anti-cheat lint over `xtask/src/qa_gate/` probes (ban stubs, mock_, zero-check probes).
    let qa_dir = root.join("xtask/src/qa_gate");
    if qa_dir.exists() {
        for entry in WalkDir::new(&qa_dir) {
            let entry = entry?;
            if !entry.file_type().is_file()
                || entry.path().extension().and_then(|s| s.to_str()) != Some("rs")
            {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            let content = fs::read_to_string(entry.path())?;
            let mut has_real_check = false;
            for (idx, line) in content.lines().enumerate() {
                let t = line.trim();
                if t.starts_with("//") {
                    continue;
                }
                if t.contains("todo!(") || t.contains("unimplemented!(") || t.contains("assert!(true)") {
                    errors.push(format!(
                        "[Check 7: Anti-Cheat] `{rel}:{}` contains banned stub/trivial assert in qa_gate",
                        idx + 1
                    ));
                }
                if t.contains("mock_") {
                    errors.push(format!(
                        "[Check 7: Anti-Cheat] `{rel}:{}` uses banned `mock_` in qa_gate",
                        idx + 1
                    ));
                }
                if t.contains("ensure!(") || t.contains("bail!(") || t.contains("assert") {
                    has_real_check = true;
                }
            }
            if rel.contains("probes_") && !has_real_check {
                errors.push(format!(
                    "[Check 7: Anti-Cheat] `{rel}` probe module has zero real ensure!/bail!/assert checks"
                ));
            }
        }
    }

    // Rule D: forbid modifying/deleting existing frozen golden fixtures without approval note.
    if let Ok(out) = Command::new("git")
        .args(["status", "--porcelain", "--", ":(glob)**/tests/fixtures/**"])
        .current_dir(root)
        .output()
    {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if line.len() < 4 {
                    continue;
                }
                let code = &line[0..2];
                let path_str = line[3..].trim();
                let is_mod_or_del = code.contains('M') || code.contains('D') || code.contains('R');
                if is_mod_or_del && !fixture_bump_approved {
                    errors.push(format!(
                        "[Check 7: Anti-Cheat] Frozen golden fixture `{path_str}` modified/deleted without `// fixture-bump-approved:` note"
                    ));
                }
            }
        }
    }

    Ok(())
}

fn lint_test_file(rel: &str, content: &str, is_integration: bool, errors: &mut Vec<String>) {
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();

        if trimmed.starts_with("#[ignore") {
            errors.push(format!(
                "[Check 7: Anti-Cheat] `{rel}:{}` contains banned `#[ignore]` on test",
                i + 1
            ));
        }

        if is_integration && !trimmed.starts_with("//") && trimmed.contains("mock_") {
            errors.push(format!(
                "[Check 7: Anti-Cheat] `{rel}:{}` uses `mock_` inside integration/E2E test",
                i + 1
            ));
        }

        if trimmed == "#[test]" || trimmed.ends_with("::test]") {
            let attr_line = i;
            let mut has_should_panic = false;
            // Scan adjacent attributes before `fn`.
            let mut j = i + 1;
            while j < lines.len() && !lines[j].trim().starts_with("fn ") && !lines[j].trim().starts_with("async fn ") {
                let t = lines[j].trim();
                if t.starts_with("#[should_panic") {
                    has_should_panic = true;
                }
                if t.starts_with("#[ignore") {
                    errors.push(format!(
                        "[Check 7: Anti-Cheat] `{rel}:{}` contains banned `#[ignore]` on test",
                        j + 1
                    ));
                }
                j += 1;
            }
            if j < lines.len() {
                // Walk function body by brace depth.
                let mut depth: i32 = 0;
                let mut started = false;
                let mut has_real_assert = has_should_panic;
                let mut k = j;
                while k < lines.len() {
                    let l = lines[k].trim();
                    if !l.starts_with("//") {
                        if l.contains("assert!(true)") {
                            errors.push(format!(
                                "[Check 7: Anti-Cheat] `{rel}:{}` contains trivial `assert!(true)`",
                                k + 1
                            ));
                        }
                        if l.contains("todo!(") || l.contains("unimplemented!(") {
                            errors.push(format!(
                                "[Check 7: Anti-Cheat] `{rel}:{}` contains `todo!()`/`unimplemented!()` in test",
                                k + 1
                            ));
                        }
                        if l.contains("assert!(")
                            || l.contains("assert_eq!(")
                            || l.contains("assert_ne!(")
                            || l.contains("matches!(")
                        {
                            has_real_assert = true;
                        }
                    }
                    let opens = l.matches('{').count() as i32;
                    let closes = l.matches('}').count() as i32;
                    if opens > 0 {
                        started = true;
                    }
                    depth += opens - closes;
                    if started && depth <= 0 {
                        break;
                    }
                    k += 1;
                }
                if !has_real_assert {
                    errors.push(format!(
                        "[Check 7: Anti-Cheat] `{rel}:{}` `#[test]` has zero real assertions",
                        attr_line + 1
                    ));
                }
                i = k + 1;
                continue;
            }
        }
        i += 1;
    }
}
