//! The bench's command line. `multirenderer parts` lists the library's parts.

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("parts") => {
            for p in mr_parts::PARTS {
                println!("{:?} {}", p.kind, p.name);
            }
        }
        _ => {
            println!("multirenderer: the foundation is being rebuilt (docs/target-architecture.md).");
            println!("usage: multirenderer parts    list the library's components and edge types");
        }
    }
}
