//! Listens as the browser does, knowing one device: `listen <folder> <find key> <port>`. For the test in
//! `android/test/find.sh`, where a phone looks for this computer.

use serde_json::{Value, json};
use sync::{Device, Handler, Identity, Sync};

struct Quiet;
impl Handler for Quiet {
    fn asked(&self, _: u64, _: &str, _: &str) {}
    fn changed(&self) {}
    fn answer(&self, _: &Device, _: &Value) -> Value {
        json!({ "no": "later" })
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let file = std::path::Path::new(&a[1]).join("devices.json");
    std::fs::write(
        &file,
        json!([{ "id": "A".repeat(43), "name": "Phone", "find": a[2] }]).to_string(),
    )
    .unwrap();
    let port = a[3].parse().unwrap();
    let s = Sync::new(
        Identity::new().unwrap(),
        &file,
        "Desk",
        port,
        Box::new(Quiet),
    );
    println!("{:?}", s.port());
    std::thread::sleep(std::time::Duration::from_secs(30));
}
