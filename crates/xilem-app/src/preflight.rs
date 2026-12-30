//! Startup GPU preflight: without a hardware GPU, show a native error
//! dialog instead of crashing with a vello-on-WARP access violation
//! (rword measured 0xc0000005 on WARP; appendix D-9).

/// Rejection rationale for a CPU-only adapter, or `None` when the adapter
/// type is acceptable.
fn adapter_rejection(device_type: wgpu::DeviceType) -> Option<&'static str> {
    match device_type {
        wgpu::DeviceType::Cpu => Some(
            "rmark needs a hardware-accelerated GPU. The only graphics adapter found is a \
             CPU software renderer (WARP); the GPU renderer crashes on WARP with a \
             0xc0000005 access violation, so the app cannot start.",
        ),
        // VirtualGpu (remote-desktop virtual adapters) is backed by a real
        // GPU server-side — pass. Other (unclassifiable) passes too: any
        // real incompatibility then surfaces through masonry's existing
        // device-creation path instead of a silent hard crash here.
        _ => None,
    }
}

/// Enumerate adapters and validate the best one. `main` shows a native
/// message box and exits on `Err`, before any window is created.
pub(crate) fn preflight_gpu() -> Result<(), String> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .map_err(|_| {
                "No usable graphics adapter was found. rmark needs a hardware-accelerated GPU."
                    .to_owned()
            })?;
    if let Some(msg) = adapter_rejection(adapter.get_info().device_type) {
        return Err(msg.to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::adapter_rejection;
    use wgpu::DeviceType;

    #[test]
    fn hardware_adapters_pass() {
        assert_eq!(adapter_rejection(DeviceType::DiscreteGpu), None);
        assert_eq!(adapter_rejection(DeviceType::IntegratedGpu), None);
    }

    #[test]
    fn virtual_and_other_adapters_pass() {
        assert_eq!(adapter_rejection(DeviceType::VirtualGpu), None);
        assert_eq!(adapter_rejection(DeviceType::Other), None);
    }

    #[test]
    fn cpu_adapter_rejected_with_warp_rationale() {
        let msg = adapter_rejection(DeviceType::Cpu).expect("cpu rejected");
        assert!(msg.contains("WARP") && msg.contains("0xc0000005"));
    }
}
