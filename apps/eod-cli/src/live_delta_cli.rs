//! Headless CLI subcommands for `EOD-LIVE-02` (`batch-spawn` and `live-delta-smoke`).

use anyhow::{bail, Result};
use eod_bridge::{flush_deltas_over_client, LiveLinkClient, DEFAULT_LIVE_PORT};
use eod_core::{BatchSpawnItem, StudioCommand, StudioState};
use eod_formats::{compose_affine_mat4, EntityKind, EntityLayer};
use std::path::PathBuf;
use std::time::Duration;

pub fn cmd_batch_spawn(args: &[String]) -> Result<()> {
    let bundle = PathBuf::from(require_flag(args, "--bundle")?);
    let count: usize = opt_flag(args, "--count")
        .unwrap_or_else(|| "100".into())
        .parse()?;
    let layer = match opt_flag(args, "--layer").as_deref().unwrap_or("chaos") {
        "permanent" => EntityLayer::Permanent,
        "chaos" => EntityLayer::Chaos,
        other => bail!("invalid --layer `{other}`"),
    };
    let asset_key = opt_flag(args, "--asset-key").or_else(|| Some("obj::haybale".into()));

    let mut studio = StudioState::new();
    studio.dispatch(StudioCommand::OpenProject { bundle_dir: bundle })?;
    let items: Vec<BatchSpawnItem> = (0..count)
        .map(|i| BatchSpawnItem {
            name: format!("BatchProp_{i}"),
            kind: EntityKind::AssetProp,
            asset_key: asset_key.clone(),
            transform: compose_affine_mat4(
                [(i % 50) as f32 * 1.5, 1.0, (i / 50) as f32 * 1.5],
                [0.0; 3],
                [1.0; 3],
                [0.0; 3],
            ),
        })
        .collect();
    let outcome = studio.dispatch(StudioCommand::BatchSpawnEntities { layer, items })?;

    if let Some(port_s) = opt_flag(args, "--live-port") {
        let port: u16 = port_s.parse().unwrap_or(DEFAULT_LIVE_PORT);
        let deltas = studio.take_pending_deltas();
        let mut client = LiveLinkClient::new(port);
        let report = flush_deltas_over_client(&mut client, &deltas, Duration::from_secs(2))?;
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "outcome": outcome,
                "live_sync": report
            }))?
        );
    } else {
        println!("{}", serde_json::to_string_pretty(&outcome)?);
    }
    Ok(())
}

fn opt_flag(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn require_flag(args: &[String], flag: &str) -> Result<String> {
    opt_flag(args, flag).ok_or_else(|| anyhow::anyhow!("missing required flag `{flag}`"))
}
