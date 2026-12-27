//! The only place that switches on `wgpu` features marked experimental.

/// Permission to request experimental `wgpu` features on a device.
pub fn enabled() -> wgpu::ExperimentalFeatures {
    // SAFETY: wgpu asks callers to accept that experimental features may have
    // bugs. We use ray query only, only on adapters that report it, and check
    // its answers against a formula before trusting it.
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}
