use liquidity::clusters::{classify, screen, staggered, Trade};
use std::io::{self, BufRead};
fn main() -> anyhow::Result<()> {
    let mode = std::env::args().nth(1);
    for line in io::stdin().lock().lines() {
        let trades: Vec<Trade> = serde_json::from_str(&line?)?;
        if mode.as_deref() == Some("--staggered") {
            println!("{}", serde_json::to_string(&staggered(&trades, 3600)?)?);
        } else if mode.as_deref() == Some("--detail") {
            println!("{}", serde_json::to_string(&classify(&trades, 3600)?)?);
        } else {
            println!("{}", serde_json::to_string(&screen(&trades, 3600)?)?);
        }
    }
    Ok(())
}
