use anyhow::{ensure, Context, Result};
use dainet_consensus_adapter::{transport, Adapter};
use std::{env, fs, io::Read, path::Path};
fn main() -> Result<()> {
    let mut args: Vec<_> = env::args().collect();
    let combined = args.get(1).is_some_and(|a| a == "--combined");
    let reference = args.get(1).is_some_and(|a| a == "--reference");
    if combined || reference {
        args.remove(1);
    }
    let max = if combined || reference {
        dainet_public_application::MAX_GENESIS_BYTES
    } else {
        16_384
    };
    ensure!(args.len() == 4, "usage: dainet-consensus-adapter [--combined | --reference] GENESIS.pb JOURNAL.sqlite ABCI.socket (experimental local engine only)");
    let mut bytes = Vec::new();
    fs::File::open(&args[1])
        .context("governance genesis")?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= max, "genesis size limit");
    let adapter = if reference {
        Adapter::open_reference(Path::new(&args[2]), &bytes, 1_073_741_824)?
    } else if combined {
        Adapter::open_combined(Path::new(&args[2]), &bytes, 1_073_741_824)?
    } else {
        Adapter::open(Path::new(&args[2]), &bytes, 1_073_741_824)?
    };
    eprintln!(
        "experimental governance ABCI; chain {}; durable height {}; no public settlement",
        adapter.chain_id(),
        adapter.state().height()
    );
    transport::serve(Path::new(&args[3]), adapter)
}
