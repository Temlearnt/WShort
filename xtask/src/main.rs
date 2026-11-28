//! Build helpers: snapshot, codegen, bench. Placeholder.

fn main() {
    let task = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "help".to_string());
    match task.as_str() {
        "help" => println!("tasks: help | snapshot | codegen | bench"),
        other => println!("task '{other}' not implemented yet"),
    }
}
