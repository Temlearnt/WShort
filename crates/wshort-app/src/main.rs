//! WShort composition root (scaffold).
//!
//! Real startup order is specified in ARCHITECTURE.md §9. This binary exists so the
//! workspace builds and the smoke test has something to run.

#![forbid(unsafe_code)]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let safe_mode = args.iter().any(|a| a == "--safe-mode");
    let version = env!("CARGO_PKG_VERSION");

    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("wshort {version}");
        return;
    }

    println!("wshort {version}");
    println!("mode: {}", if safe_mode { "safe" } else { "normal" });
    println!("scaffold: no runtime, no hook, no COM adapter yet");
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_not_empty() {
        assert!(!env!("CARGO_PKG_VERSION").is_empty());
    }
}
