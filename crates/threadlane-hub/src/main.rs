//! `threadlane-hub`: the old command, kept for older scripts and apps.
//!
//! It runs the same code as `threadlane hub legacy` (see
//! [`threadlane_hub::cli`]). New setups use `threadlane hub start` and
//! `threadlane space …` (docs/one-hub-per-machine.md §3).

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    threadlane_hub::cli::run_legacy(std::env::args().skip(1).collect()).await
}
