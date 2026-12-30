#[path = "../packager_native.rs"]
mod packager_native;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    packager_native::run()
}
