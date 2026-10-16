//! `kasnak` command-line tool (owned by the **engine team**).

fn main() {
    let engine = kasnak_engine::Engine::new();
    println!("kasnak {} — {} objects", env!("CARGO_PKG_VERSION"), engine.design().objects.len());
}
