//! Penceresiz deneme aracı: `olc <link> <klasör> <baş> <son>` (saniye). Programa dahil değil.
#![allow(dead_code)]

#[path = "../detect.rs"]
mod detect;
#[path = "../media.rs"]
mod media;
#[path = "../scan.rs"]
mod scan;
#[path = "../score.rs"]
mod score;
#[path = "../tracker.rs"]
mod tracker;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone)]
struct Print(Instant);

impl scan::Sink for Print {
    fn send<T: serde::Serialize + Clone>(&self, name: &str, payload: T) {
        if name == "progress" {
            let v = serde_json::to_value(payload).unwrap_or_default();
            let done = v["done"].as_f64().unwrap_or(0.0);
            if (done as u64 / 60) != ((done as u64).saturating_sub(13) / 60) {
                println!("{:7.1}s  ilerleme {done:.0}", self.0.elapsed().as_secs_f64());
            }
        } else {
            println!("{:7.1}s  {name} {}", self.0.elapsed().as_secs_f64(), serde_json::to_string(&payload).unwrap_or_default());
        }
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let options = scan::Options {
        before: 7.0,
        after: 7.0,
        dir: args[2].clone().into(),
        thumbs: std::path::Path::new(&args[2]).join("kucuk"),
        range: (args[3].parse().unwrap(), args[4].parse().unwrap()),
        memory: None,
    };
    let start = Instant::now();
    let result = scan::run(Print(start), args[1].clone(), options, Arc::new(AtomicBool::new(false))).await;
    println!("bitti {:?} {:.1}s", result, start.elapsed().as_secs_f64());
}
