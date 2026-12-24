//! Measures the downloader on one address: `speed <url> <file> [connections]` (Q-32,
//! `tools/speed/run.sh`). With STEPS=1 it shows the speed (and the connections) twice a second.

use std::sync::Arc;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let url = args.next().expect("an address");
    let path = args.next().expect("a file to write");
    if let Some(n) = args.next() {
        segdl::set_connections(n.parse().expect("a number"));
    }
    let seen = std::sync::Mutex::new((Instant::now(), 0u64));
    let emit: segdl::Emit = Arc::new(move |report| match report {
        segdl::Report::Progress {
            received,
            connections,
            ..
        } if std::env::var_os("STEPS").is_some() => {
            let mut last = seen.lock().unwrap();
            let mbps = (received - last.1) as f64 * 8.0 / last.0.elapsed().as_secs_f64() / 1e6;
            eprint!("{mbps:.0}({connections}) ");
            *last = (Instant::now(), received);
        }
        segdl::Report::Failed { error, .. } => println!("{error}"),
        _ => {}
    });
    let req = segdl::Request {
        url,
        path: path.clone().into(),
        user_agent: "speed test".into(),
        ..Default::default()
    };
    let started = Instant::now();
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(segdl::run(emit, req, |ours| {
        if !ours {
            println!("left to the engine");
        }
    }));
    let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
    let secs = started.elapsed().as_secs_f64();
    println!(
        "{:.0} Mbps: {} MB in {secs:.1} s",
        bytes as f64 * 8.0 / secs / 1e6,
        bytes / 1_000_000
    );
}
