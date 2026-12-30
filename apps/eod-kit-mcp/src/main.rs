//! Lets Claude, Codex and other assistants edit the track that is open in EOD Creation Kit
//! (`PLAT-AGENT-01`). They start this program; it passes their calls on to the editor.

use eod_bridge::{mcp_reply, studio_socket};
use std::io::{BufRead, Write};
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let given = args.windows(2).find(|w| w[0] == "--socket").map(|w| PathBuf::from(&w[1]));
    let socket = given.unwrap_or_else(studio_socket);
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(reply) = mcp_reply(&line, &socket) {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}
