use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

const ACTIVE_MILESTONE: &str = "v1.0";

const BANNED_UI_TERMS: &[&str] = &[
    "GameObject",
    "MonoBehaviour",
    "Blueprint",
    "GS ",
    "VU1",
    "VRAM",
    "EE ",
    "PS2",
    "SLUS_",
];

#[derive(Debug, Deserialize)]
struct ParityLedger {
    #[allow(dead_code)]
    schema: u32,
    #[serde(default)]
    item: Vec<LedgerItem>,
}

#[derive(Debug, Deserialize)]
struct LedgerItem {
    id: String,
    #[serde(default)]
    wf2_ref: Option<String>,
    release: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    slice_kind: String,
    #[serde(default)]
    pass_criteria: Vec<String>,
    #[serde(default)]
    verify_tests: Vec<String>,
    #[serde(default)]
    negative_tests: Vec<String>,
    #[serde(default)]
    qa_probes: Vec<String>,
    #[serde(default)]
    human_signoff: bool,
}

pub fn check_ledger_and_wf2_mirror(root: &Path, errors: &mut Vec<String>) -> Result<()> {
    let ledger_path = root.join("reference/PARITY_LEDGER.toml");
    if !ledger_path.exists() {
        errors.push("[Check 5: Ledger] Missing `reference/PARITY_LEDGER.toml`".to_string());
        return Ok(());
    }
    let raw = fs::read_to_string(&ledger_path)?;
    let ledger: ParityLedger = toml::from_str(&raw)
        .with_context(|| format!("parsing {}", ledger_path.display()))?;

    let mut by_id: HashMap<String, &LedgerItem> = HashMap::new();
    for item in &ledger.item {
        if by_id.insert(item.id.clone(), item).is_some() {
            errors.push(format!("[Check 5: Ledger] Duplicate ledger ID `{}`", item.id));
        }
    }

    let workspace_corpus = collect_workspace_sources(root)?;
    for item in &ledger.item {
        validate_ledger_item_quality(item, &workspace_corpus, errors);
    }

    // Verify WF2 mirror manifest & video frame extraction integrity.
    let wf2_root = root.join("reference/wf2_modding");
    if !wf2_root.join("manifest.json").exists() {
        errors.push(
            "[Check 5: WF2 Mirror] Missing `reference/wf2_modding/manifest.json` — run `cargo xtask sync-wf2-docs`"
                .to_string(),
        );
    } else {
        let videos_dir = wf2_root.join("media/videos");
        if videos_dir.exists() {
            for entry in fs::read_dir(&videos_dir)? {
                let entry = entry?;
                if !entry.file_type()?.is_file() {
                    continue;
                }
                let path = entry.path();
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                let sheet = wf2_root.join("media/video_frames").join(stem).join("contact_sheet.png");
                if !sheet.exists() {
                    errors.push(format!(
                        "[Check 5: WF2 Mirror] Video `{}` missing `contact_sheet.png`",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
            }
        }
    }

    // Check StudioCommand variants in crates/eod-core/src/commands/
    let commands_dir = root.join("crates/eod-core/src/commands");
    if commands_dir.exists() {
        for entry in WalkDir::new(&commands_dir) {
            let entry = entry?;
            if entry.file_type().is_file()
                && entry.path().extension().and_then(|s| s.to_str()) == Some("rs")
            {
                check_studio_command_file(root, entry.path(), &by_id, errors)?;
            }
        }
    }

    // Check any `/// ledger: <ID>` tags across crates/ and apps/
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
            let ext = entry.path().extension().and_then(|s| s.to_str()).unwrap_or("");
            if !matches!(ext, "rs" | "swift" | "cs") {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            let content = fs::read_to_string(entry.path())?;
            for (line_no, line) in content.lines().enumerate() {
                if let Some(id) = extract_ledger_tag(line) {
                    validate_ledger_ref(root, &rel, line_no + 1, &id, &by_id, errors);
                }
            }
        }
    }

    Ok(())
}

struct WorkspaceCorpus {
    fn_names: HashSet<String>,
    cli_source: String,
}

fn collect_workspace_sources(root: &Path) -> Result<WorkspaceCorpus> {
    let mut fn_names = HashSet::new();
    let mut cli_source = String::new();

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
            let ext = entry.path().extension().and_then(|s| s.to_str()).unwrap_or("");
            if !matches!(ext, "rs" | "swift" | "cs") {
                continue;
            }
            let content = fs::read_to_string(entry.path())?;
            if entry.path().starts_with(root.join("apps/eod-cli")) {
                cli_source.push_str(&content);
                cli_source.push('\n');
            }
            for line in content.lines() {
                let t = line.trim();
                let after = t
                    .strip_prefix("fn ")
                    .or_else(|| t.strip_prefix("async fn "))
                    .or_else(|| t.strip_prefix("pub fn "))
                    .or_else(|| t.strip_prefix("func "))
                    .or_else(|| t.strip_prefix("public void "))
                    .or_else(|| t.strip_prefix("public async Task "));
                if let Some(rest) = after {
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    if !name.is_empty() {
                        fn_names.insert(name);
                    }
                }
            }
        }
    }

    Ok(WorkspaceCorpus {
        fn_names,
        cli_source,
    })
}

fn validate_ledger_item_quality(
    item: &LedgerItem,
    corpus: &WorkspaceCorpus,
    errors: &mut Vec<String>,
) {
    let valid_kind = matches!(
        item.slice_kind.as_str(),
        "core" | "port_cooker" | "ui_swiftui" | "bridge_sync"
    );
    if !valid_kind {
        errors.push(format!(
            "[Check 5: Ledger] `{}` has invalid or missing `slice_kind` (`{}`); expected core | port_cooker | ui_swiftui | bridge_sync",
            item.id, item.slice_kind
        ));
        return;
    }

    if item.status != "done" {
        return;
    }

    if item.pass_criteria.is_empty() || item.pass_criteria.iter().all(|s| s.trim().is_empty()) {
        errors.push(format!(
            "[Check 5: Ledger] `{}` is marked `done` with empty `pass_criteria`",
            item.id
        ));
    }

    if item.verify_tests.is_empty() {
        errors.push(format!(
            "[Check 5: Ledger] `{}` is marked `done` with empty `verify_tests`",
            item.id
        ));
    }

    if item.negative_tests.is_empty() {
        errors.push(format!(
            "[Check 5: Ledger] `{}` is marked `done` with empty `negative_tests`",
            item.id
        ));
    }

    crate::qa_gate::verify_ledger_qa_probes(&item.id, &item.qa_probes, errors);

    for (field, list) in [
        ("verify_tests", &item.verify_tests),
        ("negative_tests", &item.negative_tests),
    ] {
        for sym in list {
            let trimmed = sym.trim();
            let exists = if let Some(subcmd) = trimmed.strip_prefix("eod-cli ") {
                let cmd_token = subcmd.split_whitespace().next().unwrap_or("");
                !cmd_token.is_empty() && corpus.cli_source.contains(&format!("\"{cmd_token}\""))
            } else {
                corpus.fn_names.contains(trimmed)
            };
            if !exists {
                errors.push(format!(
                    "[Check 5: Ledger] `{}` {field} symbol `{trimmed}` not found in workspace sources",
                    item.id
                ));
            }
        }
    }

    let joined = item.pass_criteria.join(" ").to_ascii_lowercase();
    let check_dims = |dims: &[(&str, &[&str])], errs: &mut Vec<String>| {
        for &(label, words) in dims {
            if !words.iter().any(|w| joined.contains(w)) {
                errs.push(format!(
                    "[Check 5: Ledger] `{}` ({}) pass_criteria missing {label}",
                    item.id, item.slice_kind
                ));
            }
        }
    };

    match item.slice_kind.as_str() {
        "port_cooker" => check_dims(&[
            ("Outcome parity dimension", &["parity", "golden", "eod-recomp", "matches"]),
            ("Speed/latency dimension", &["speed", "bench", "ms", "latency", "baseline"]),
            ("Stability/zero-panic dimension", &["stability", "malformed", "panic", "corrupt", "invalid"]),
        ], errors),
        "ui_swiftui" => {
            check_dims(&[(
                "Apple HIG & Swift 6 compliance",
                &["hig", "swift 6", "concurrency", "pro-app", "reduce motion", "spring"],
            )], errors);
            if !item.human_signoff {
                errors.push(format!(
                    "[Check 5: Ledger] `{}` (ui_swiftui) marked `done` requires `human_signoff = true`",
                    item.id
                ));
            }
        }
        "bridge_sync" => check_dims(&[
            ("latency/frame-rate budget", &["fps", "latency", "ms", "hz", "frame"]),
            ("zero PIE reload requirement", &["zero pie", "zero reload", "no reload", "without reload"]),
            ("zero missing assets / state parity", &["missing asset", "state parity", "sync", "identical"]),
        ], errors),
        "core" => check_dims(&[
            ("golden round-trip requirement", &["round-trip", "roundtrip", "golden"]),
            ("atomic Undo/Redo requirement", &["undo", "redo"]),
            ("headless eod-cli parity requirement", &["eod-cli", "headless", "cli"]),
        ], errors),
        _ => {}
    }
}

fn check_studio_command_file(
    root: &Path,
    path: &Path,
    by_id: &HashMap<String, &LedgerItem>,
    errors: &mut Vec<String>,
) -> Result<()> {
    let rel = path
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");
    let content = fs::read_to_string(path)?;
    let lines: Vec<&str> = content.lines().collect();

    let mut in_enum = false;
    let mut brace_depth: i32 = 0;
    let mut pending_ledger: Option<String> = None;

    for (idx, raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();
        if !in_enum {
            if trimmed.starts_with("pub enum StudioCommand") || trimmed.starts_with("enum StudioCommand") {
                if trimmed.contains('{') && trimmed.contains('}') {
                    continue;
                }
                in_enum = true;
                brace_depth = trimmed.matches('{').count() as i32 - trimmed.matches('}').count() as i32;
            }
            continue;
        }

        if let Some(id) = extract_ledger_tag(trimmed) {
            pending_ledger = Some(id);
            continue;
        }

        if brace_depth == 1
            && !trimmed.is_empty()
            && !trimmed.starts_with("//")
            && !trimmed.starts_with('#')
            && !trimmed.starts_with('}')
        {
            if let Some(id) = pending_ledger.take() {
                validate_ledger_ref(root, &rel, idx + 1, &id, by_id, errors);
            } else {
                errors.push(format!(
                    "[Check 5: Ledger] `{rel}:{}` StudioCommand variant missing `/// ledger: <ID>` tag",
                    idx + 1
                ));
            }
        }

        brace_depth += trimmed.matches('{').count() as i32;
        brace_depth -= trimmed.matches('}').count() as i32;
        if brace_depth <= 0 {
            in_enum = false;
            pending_ledger = None;
        }
    }

    Ok(())
}

fn extract_ledger_tag(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("///")?.trim();
    let id = rest.strip_prefix("ledger:")?.trim();
    let token = id.split_whitespace().next()?;
    (!token.is_empty()).then(|| token.to_string())
}

fn validate_ledger_ref(
    root: &Path,
    file: &str,
    line_no: usize,
    id: &str,
    by_id: &HashMap<String, &LedgerItem>,
    errors: &mut Vec<String>,
) {
    let Some(item) = by_id.get(id) else {
        errors.push(format!(
            "[Check 5: Ledger] `{file}:{line_no}` references unknown ledger ID `{id}`"
        ));
        return;
    };

    if item.release != ACTIVE_MILESTONE {
        errors.push(format!(
            "[Check 5: Ledger] `{file}:{line_no}` uses `{id}` (release `{}`), blocked during `{ACTIVE_MILESTONE}`",
            item.release
        ));
    }

    if let Some(wf2_ref) = &item.wf2_ref {
        let base_ref = wf2_ref.split('#').next().unwrap_or(wf2_ref);
        if !root.join(base_ref).exists() {
            errors.push(format!(
                "[Check 5: Ledger] `{id}` references missing WF2 mirror file `{base_ref}`"
            ));
        }
    }
}

pub fn check_ui_vocabulary(root: &Path, errors: &mut Vec<String>) -> Result<()> {
    for ui_dir in ["apps/macos-swiftui", "apps/windows-winui3"] {
        let base = root.join(ui_dir);
        if !base.exists() {
            continue;
        }
        for entry in WalkDir::new(&base) {
            let entry = entry?;
            if !entry.file_type().is_file() {
                continue;
            }
            let ext = entry.path().extension().and_then(|s| s.to_str()).unwrap_or("");
            if !matches!(ext, "swift" | "cs" | "xaml") {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            let content = fs::read_to_string(entry.path())?;
            for (line_no, line) in content.lines().enumerate() {
                for lit in extract_string_literals(line) {
                    for term in BANNED_UI_TERMS {
                        if lit.contains(term) {
                            errors.push(format!(
                                "[Check 6: UI Vocabulary] `{rel}:{}` contains banned term `{term}` in string literal",
                                line_no + 1
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn extract_string_literals(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            let mut buf = String::new();
            while let Some(inner) = chars.next() {
                if inner == '\\' {
                    if let Some(escaped) = chars.next() {
                        buf.push(escaped);
                    }
                } else if inner == '"' {
                    break;
                } else {
                    buf.push(inner);
                }
            }
            out.push(buf);
        }
    }
    out
}
