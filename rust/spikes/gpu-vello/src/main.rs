//! SPIKE driver. Modes: `bench` (8 cats, 4K, offscreen, CPU/GPU cost), `golden` (one cat vs a golden), `layer` (a small
//! layer-shell test surface on the live session). See plans/native-linux-renderer/spike-gpu.md.

mod bench;
mod golden;
mod layer;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("bench") => bench::run(&args[1..]),
        Some("golden") => golden::run(&args[1..]),
        Some("layer") => layer::run(&args[1..]),
        _ => {
            eprintln!("usage: gpu-vello-spike bench|golden|layer [flags]");
            std::process::exit(2);
        }
    }
}

/// `--name value` from `args`, or `default`.
pub fn flag<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(|v| v.parse().unwrap_or_else(|_| panic!("bad value for {name}"))).unwrap_or(default)
}
pub fn has(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}
