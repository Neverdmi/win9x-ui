#[path = "../winfile_native.rs"]
mod winfile_native;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    winfile_native::run()
}
