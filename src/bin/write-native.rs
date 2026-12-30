#[path = "../write_native.rs"]
mod write_native;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    write_native::run()
}
