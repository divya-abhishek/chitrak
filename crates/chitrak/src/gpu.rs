//! Finds GPUs and draws the test pictures that `doctor` relies on.

/// Side of the square test picture, in pixels.
pub const TEST_SIZE: u32 = 512;

/// Every adapter this machine offers, software drivers included.
pub fn adapters() -> Vec<wgpu::Adapter> {
    Vec::new()
}

/// Draws the test picture and returns tightly packed RGBA rows.
pub fn draw_test_picture(_adapter: &wgpu::Adapter) -> Result<Vec<u8>, String> {
    Err("not built yet".into())
}
