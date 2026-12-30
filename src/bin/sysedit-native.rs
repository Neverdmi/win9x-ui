#[path = "../sysedit_native.rs"]
mod sysedit_native;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    sysedit_native::run()
}
