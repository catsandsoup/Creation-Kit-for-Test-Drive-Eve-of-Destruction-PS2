mod bundle_macos;
mod bundle_windows;
mod harness_check;
mod harness_dag;
mod harness_ledger;
mod qa_gate;
mod sync_wf2;
mod wf2_markdown;
mod wf2_media;

use anyhow::{bail, Result};
use std::path::PathBuf;

fn repo_root() -> Result<PathBuf> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("xtask manifest has no parent directory"))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        bail!("Usage: cargo xtask <harness-check | qa-gate [--release] [--json] | sync-wf2-docs | bundle-macos | bundle-windows>");
    };
    let rest: Vec<String> = args.collect();

    let root = repo_root()?;
    match cmd.as_str() {
        "harness-check" => harness_check::run(&root),
        "qa-gate" => qa_gate::run(&root, &rest),
        "sync-wf2-docs" => sync_wf2::run(&root),
        "bundle-macos" => bundle_macos::run(&root),
        "bundle-windows" => bundle_windows::run(&root),
        other => bail!(
            "Unknown xtask subcommand `{other}`. Expected `harness-check`, `qa-gate`, `sync-wf2-docs`, `bundle-macos`, or `bundle-windows`."
        ),
    }
}
