//! Adapter and device creation, plus the GPU-test skip policy.

use std::sync::{Once, OnceLock};

use anyhow::Context;

/// The device and queue every effect renders with.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter_info: wgpu::AdapterInfo,
    /// Kept for surface capabilities.
    pub adapter: wgpu::Adapter,
}

impl srr_core::GpuContext for Gpu {
    type Target = crate::Target;
}

/// The process-wide instance every [`Gpu`] comes from: primary backends only.
///
/// - Mesa's Dozen (Vulkan on D3D12, used under WSL2) reports conformance version 0, which wgpu
///   hides unless `ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER` is set, so it is set here. `WGPU_*`
///   environment flags still apply on top.
/// - The instance is created once and never dropped: with Dozen loaded, destroying a `VkInstance`
///   makes the process segfault when it exits (Mesa 26.2.6, WSL2). Pass this instance to
///   [`Gpu::for_surface`] too.
pub fn instance() -> &'static wgpu::Instance {
    static INSTANCE: OnceLock<wgpu::Instance> = OnceLock::new();
    INSTANCE.get_or_init(|| {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::PRIMARY;
        desc.flags =
            (desc.flags | wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER).with_env();
        wgpu::Instance::new(desc)
    })
}

impl Gpu {
    /// A device with no surface, for export and tests.
    pub fn headless() -> anyhow::Result<Gpu> {
        Self::open(instance(), None)
    }

    /// A device that can present to `surface`.
    pub fn for_surface(instance: &wgpu::Instance, surface: &wgpu::Surface) -> anyhow::Result<Gpu> {
        Self::open(instance, Some(surface))
    }

    /// Records `record` into a new command encoder labelled `label` and submits it at once.
    pub fn submit<R>(&self, label: &str, record: impl FnOnce(&mut wgpu::CommandEncoder) -> R) -> R {
        let mut enc = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        let out = record(&mut enc);
        self.queue.submit([enc.finish()]);
        out
    }

    /// The largest width or height a texture, and so a [`crate::Target`], may have here.
    pub fn max_texture_side(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }

    /// Fails when a `width x height` picture does not fit this device's textures, so a caller
    /// can refuse a size before it writes anything (wgpu would panic later).
    pub fn check_size(&self, (width, height): (u32, u32)) -> anyhow::Result<()> {
        let max = self.max_texture_side();
        anyhow::ensure!(
            width.max(height) <= max,
            "{width}x{height} is larger than this GPU's largest texture side, {max}"
        );
        Ok(())
    }

    /// The high-performance adapter (never the fallback) that can present to `surface`, if
    /// given, and its device.
    fn open(instance: &wgpu::Instance, surface: Option<&wgpu::Surface>) -> anyhow::Result<Gpu> {
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: surface,
            ..Default::default()
        };
        let adapter =
            pollster::block_on(instance.request_adapter(&options)).context("no GPU adapter")?;
        let adapter_info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("srr"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .with_context(|| format!("request_device on {}", adapter_info.name))?;
        Ok(Gpu {
            device,
            queue,
            adapter_info,
            adapter,
        })
    }
}

/// Opens a headless device for a GPU test, following the skip policy.
///
/// With no adapter it prints `skipped: no adapter` and returns `None`, unless
/// `SRR_REQUIRE_GPU=1`, in which case it panics. The adapter in use is logged to stderr once per
/// process.
pub fn require_adapter() -> Option<Gpu> {
    match Gpu::headless() {
        Ok(gpu) => {
            static LOG: Once = Once::new();
            LOG.call_once(|| {
                let i = &gpu.adapter_info;
                eprintln!(
                    "srr-gpu adapter: {} ({:?}, {:?}) driver: {} {}",
                    i.name, i.device_type, i.backend, i.driver, i.driver_info
                );
            });
            Some(gpu)
        }
        Err(e) => {
            if std::env::var("SRR_REQUIRE_GPU").as_deref() == Ok("1") {
                panic!("SRR_REQUIRE_GPU=1 but no GPU adapter: {e:#}");
            }
            eprintln!("skipped: no adapter ({e:#})");
            None
        }
    }
}
