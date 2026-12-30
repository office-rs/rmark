//! Native tests for the dual-target dispatch. Both real targets are
//! wasm-only types; stubs stand in for them here so the dispatch logic is
//! proven on the host target (rword's dual_target.rs precedent).

use super::*;
use imaging::record::Scene;
use rmark_component::RenderTarget;

/// WebGPU-shaped stub: rides the [`RenderTarget`] default surface (no
/// layered override exists in rmark — the trait is draw_scene-only).
#[derive(Default)]
struct GpuStub {
    draw_scene_calls: usize,
    resized_to: Option<(u32, u32)>,
    scale_to: Option<f32>,
    base_color_to: Option<peniko::Color>,
}

impl RenderTarget for GpuStub {
    fn draw_scene(&mut self, _scene: &Scene) -> bool {
        self.draw_scene_calls += 1;
        true
    }
}

impl RenderTargetSurface for GpuStub {
    fn resize(&mut self, width: u32, height: u32) {
        self.resized_to = Some((width, height));
    }
    fn set_scale(&mut self, scale: f32) {
        self.scale_to = Some(scale);
    }
    fn set_base_color(&mut self, color: peniko::Color) {
        self.base_color_to = Some(color);
    }
}

/// CPU-shaped stub, same protocol surface.
#[derive(Default)]
struct CpuStub {
    draw_scene_calls: usize,
    resized_to: Option<(u32, u32)>,
    scale_to: Option<f32>,
    base_color_to: Option<peniko::Color>,
}

impl RenderTarget for CpuStub {
    fn draw_scene(&mut self, _scene: &Scene) -> bool {
        self.draw_scene_calls += 1;
        true
    }
}

impl RenderTargetSurface for CpuStub {
    fn resize(&mut self, width: u32, height: u32) {
        self.resized_to = Some((width, height));
    }
    fn set_scale(&mut self, scale: f32) {
        self.scale_to = Some(scale);
    }
    fn set_base_color(&mut self, color: peniko::Color) {
        self.base_color_to = Some(color);
    }
}

const RED: peniko::Color = peniko::Color::from_rgba8(255, 0, 0, 255);

#[test]
fn webgpu_variant_dispatches_to_active_variant() {
    let scene = Scene::new();
    let mut kind: RenderTargetKind<GpuStub, CpuStub> =
        RenderTargetKind::WebGpu(Box::new(GpuStub::default()));
    // Through the trait object — the enum's RenderTarget impl must carry
    // the call into the active payload only.
    let target: &mut dyn RenderTarget = &mut kind;
    assert!(target.draw_scene(&scene));
    kind.resize(1024, 768);
    kind.set_scale(2.0);
    kind.set_base_color(RED);
    assert!(!kind.is_cpu());
    let RenderTargetKind::WebGpu(gpu) = &kind else {
        unreachable!("constructed as WebGpu");
    };
    assert_eq!(gpu.draw_scene_calls, 1);
    assert_eq!(gpu.resized_to, Some((1024, 768)));
    assert_eq!(gpu.scale_to, Some(2.0));
    assert_eq!(gpu.base_color_to, Some(RED));
}

#[test]
fn cpu_variant_dispatches_to_active_variant() {
    let scene = Scene::new();
    let mut kind: RenderTargetKind<GpuStub, CpuStub> = RenderTargetKind::Cpu(CpuStub::default());
    let target: &mut dyn RenderTarget = &mut kind;
    assert!(target.draw_scene(&scene));
    kind.resize(640, 480);
    kind.set_scale(1.5);
    kind.set_base_color(RED);
    assert!(kind.is_cpu());
    let RenderTargetKind::Cpu(cpu) = &kind else {
        unreachable!("constructed as Cpu");
    };
    assert_eq!(cpu.draw_scene_calls, 1);
    assert_eq!(cpu.resized_to, Some((640, 480)));
    assert_eq!(cpu.scale_to, Some(1.5));
    assert_eq!(cpu.base_color_to, Some(RED));
}

