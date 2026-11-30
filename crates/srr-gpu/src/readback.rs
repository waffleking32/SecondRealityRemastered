//! GPU to CPU frame transfer through a small ring of mappable buffers.

use std::collections::VecDeque;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::f16::f16_to_f32;
use crate::{Dither, Gpu, Target, Tonemap, shader_encode_format};

const RING: usize = 4;
/// Returned frame buffers kept for reuse ([`Readback::recycle`]).
const POOL: usize = 8;
const BYTES_PER_PIXEL: u32 = 4;

struct InFlight {
    slot: usize,
    frame: u64,
    submission: wgpu::SubmissionIndex,
    mapped: mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
}

/// Reads RGBA8 frames back from the GPU, keeping up to four transfers in flight.
///
/// Frames come out of [`Readback::next_ready`] in submit order, tightly packed (the 256-byte row
/// padding that copies need is removed).
pub struct Readback {
    width: u32,
    height: u32,
    padded_row: u32,
    buffers: Vec<wgpu::Buffer>,
    free: VecDeque<usize>,
    in_flight: VecDeque<InFlight>,
    ready: VecDeque<(u64, Vec<u8>)>,
    /// Frame buffers handed back, filled again before a new one is allocated.
    pool: Vec<Vec<u8>>,
    stats: ReadbackStats,
}

/// Where a [`Readback`]'s time went, for an export's profile.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReadbackStats {
    /// Blocked on the device for a frame to land.
    pub waited: Duration,
    /// Copying mapped frames out (and removing the row padding).
    pub unpacked: Duration,
}

impl Readback {
    pub fn new(gpu: &Gpu, width: u32, height: u32) -> Readback {
        let padded_row = (width * BYTES_PER_PIXEL).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffers = (0..RING)
            .map(|_| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("srr readback"),
                    size: u64::from(padded_row) * u64::from(height),
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            })
            .collect();
        Readback {
            width,
            height,
            padded_row,
            buffers,
            free: (0..RING).collect(),
            in_flight: VecDeque::new(),
            ready: VecDeque::new(),
            pool: Vec::new(),
            stats: ReadbackStats::default(),
        }
    }

    /// Takes back a frame's buffer that [`Readback::next_ready`] handed out, to be filled again:
    /// a 4K frame is 33 MB, and a fresh one per frame costs its allocation and page faults.
    /// Buffers beyond a small pool are dropped.
    pub fn recycle(&mut self, buffer: Vec<u8>) {
        if self.pool.len() < POOL {
            self.pool.push(buffer);
        }
    }

    /// The time spent so far waiting and unpacking.
    pub fn stats(&self) -> ReadbackStats {
        self.stats
    }

    /// Appends a copy of `src` (a 4-byte-per-pixel texture of this ring's size, with `COPY_SRC`)
    /// to `enc`, submits it, and starts mapping. Blocks only when all four buffers are in flight.
    pub fn submit(
        &mut self,
        gpu: &Gpu,
        mut enc: wgpu::CommandEncoder,
        src: &wgpu::Texture,
        frame: u64,
    ) {
        if self.free.is_empty() {
            let oldest = self
                .in_flight
                .pop_front()
                .expect("ring full but nothing in flight");
            self.complete(gpu, oldest);
        }
        let slot = self.free.pop_front().expect("a free slot");
        let buffer = &self.buffers[slot];
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: src,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.padded_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        let submission = gpu.queue.submit([enc.finish()]);
        let (tx, mapped) = mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |r| {
            // The receiver only goes away with the ring itself.
            let _ = tx.send(r);
        });
        self.in_flight.push_back(InFlight {
            slot,
            frame,
            submission,
            mapped,
        });
    }

    /// The oldest outstanding frame, if it has arrived. With `block`, waits for it on the device
    /// (never spinning). Returns `None` once nothing is outstanding.
    pub fn next_ready(&mut self, gpu: &Gpu, block: bool) -> Option<(u64, Vec<u8>)> {
        if let Some(f) = self.ready.pop_front() {
            return Some(f);
        }
        let oldest = self.in_flight.front()?;
        if !block {
            gpu.device
                .poll(wgpu::PollType::Poll)
                .expect("device poll failed");
            match oldest.mapped.try_recv() {
                Ok(r) => {
                    let oldest = self.in_flight.pop_front().expect("front");
                    return Some(self.unpack(oldest.slot, oldest.frame, r));
                }
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => panic!("readback map callback dropped"),
            }
        }
        // `complete` waits, so the wait counts in `stats.waited`.
        let oldest = self.in_flight.pop_front().expect("front");
        self.complete(gpu, oldest);
        self.ready.pop_front()
    }

    /// Waits for `f` and queues its pixels on `ready`.
    fn complete(&mut self, gpu: &Gpu, f: InFlight) {
        let t = Instant::now();
        wait(gpu, &f.submission);
        let r = f.mapped.recv().expect("readback map callback dropped");
        self.stats.waited += t.elapsed();
        let px = self.unpack(f.slot, f.frame, r);
        self.ready.push_back(px);
    }

    fn unpack(
        &mut self,
        slot: usize,
        frame: u64,
        mapped: Result<(), wgpu::BufferAsyncError>,
    ) -> (u64, Vec<u8>) {
        mapped.expect("readback buffer failed to map");
        let t = Instant::now();
        let buffer = &self.buffers[slot];
        let row = (self.width * BYTES_PER_PIXEL) as usize;
        let mut out = self.pool.pop().unwrap_or_default();
        out.clear();
        out.reserve_exact(row * self.height as usize);
        {
            let view = buffer.get_mapped_range(..).expect("mapped range");
            if row == self.padded_row as usize {
                // No padding to remove: one copy.
                out.extend_from_slice(&view);
            } else {
                for chunk in view.chunks(self.padded_row as usize) {
                    out.extend_from_slice(&chunk[..row]);
                }
            }
        }
        buffer.unmap();
        self.free.push_back(slot);
        self.stats.unpacked += t.elapsed();
        (frame, out)
    }
}

fn wait(gpu: &Gpu, submission: &wgpu::SubmissionIndex) {
    gpu.device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission.clone()),
            timeout: None,
        })
        .expect("device poll failed");
}

/// One-shot render for tests: `f` draws into a fresh single-sample [`Target`], which is tonemapped
/// (no dither) to `Rgba8UnormSrgb` and read back as tightly packed RGBA8.
///
/// The sRGB encode happens in the tonemap shader, written through an `Rgba8Unorm` view of the
/// `Rgba8UnormSrgb` texture, so goldens do not depend on a driver's fixed-function encoder
/// (lavapipe's turns linear 0.5 into 187 where the exact value is 187.52, so 188).
pub fn render_to_rgba(
    gpu: &Gpu,
    w: u32,
    h: u32,
    f: impl FnOnce(&mut wgpu::CommandEncoder, &Target),
) -> Vec<u8> {
    render_to_rgba_samples(gpu, w, h, 1, f)
}

/// [`render_to_rgba`] into a fresh [`Target`] with `samples` samples ([`crate::SAMPLES`] for an effect that draws
/// into `msaa_view` and resolves into `view`). The tonemap reads the resolved `view`.
pub fn render_to_rgba_samples(
    gpu: &Gpu,
    w: u32,
    h: u32,
    samples: u32,
    f: impl FnOnce(&mut wgpu::CommandEncoder, &Target),
) -> Vec<u8> {
    let target = Target::new(gpu, w, h, samples);
    let out = RgbaOut::new(gpu, w, h);
    let mut enc = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("srr render_to_rgba"),
        });
    f(&mut enc, &target);
    out.tonemap(gpu, &mut enc, &target);
    let mut ring = Readback::new(gpu, w, h);
    ring.submit(gpu, enc, out.texture(), 0);
    ring.next_ready(gpu, true).expect("submitted frame").1
}

/// The 8-bit destination that readback copies from: an `Rgba8UnormSrgb` texture, tonemapped (no
/// dither, unless an export asks with [`RgbaOut::tonemap_dithered`]) through its `Rgba8Unorm`
/// view so the sRGB encode happens in the shader.
///
/// [`render_to_rgba_samples`] (and so every golden) and the exporter both go through this, so
/// exported frames are the golden path's pixels exactly.
pub struct RgbaOut {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    tonemap: Tonemap,
}

impl RgbaOut {
    pub fn new(gpu: &Gpu, w: u32, h: u32) -> RgbaOut {
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let encode_as = shader_encode_format(format);
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("srr rgba out"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[encode_as],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(encode_as),
            ..Default::default()
        });
        RgbaOut {
            texture,
            view,
            tonemap: Tonemap::new(gpu, encode_as),
        }
    }

    /// Records the tonemap of `src` (this output's size) into the texture.
    pub fn tonemap(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, src: &Target) {
        self.tonemap_dithered(gpu, enc, src, Dither::Off);
    }

    /// [`RgbaOut::tonemap`] with `dither` (one 8-bit step): an export's `--dither`.
    /// [`Dither::Off`] is the plain tonemap, byte for byte.
    pub fn tonemap_dithered(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        src: &Target,
        dither: Dither,
    ) {
        self.tonemap.run(gpu, enc, src, &self.view, dither);
    }

    /// The texture to hand to [`Readback::submit`].
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }
}

/// Reads one mip level of a float texture back as `f32` values.
///
/// Returns the level's width and height, then `channels × width × height` values in row-major
/// order, the channels interleaved. The channel count comes from the format: `R16Float` 1,
/// `Rg16Float` 2, `Rgba16Float` 4; any other format panics. The texture needs `COPY_SRC`.
/// Blocks on the device until the copy lands.
pub fn read_f16(gpu: &Gpu, texture: &wgpu::Texture, mip: u32) -> (u32, u32, Vec<f32>) {
    let channels: u32 = match texture.format() {
        wgpu::TextureFormat::R16Float => 1,
        wgpu::TextureFormat::Rg16Float => 2,
        wgpu::TextureFormat::Rgba16Float => 4,
        other => panic!(
            "read_f16: unsupported format {other:?} (need R16Float, Rg16Float or Rgba16Float)"
        ),
    };
    assert!(
        mip < texture.mip_level_count(),
        "read_f16: mip {mip} out of range ({} levels)",
        texture.mip_level_count()
    );
    let size = texture.size().mip_level_size(mip, texture.dimension());
    let (w, h) = (size.width, size.height);
    let row = w * channels * 2;
    let padded_row = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("read_f16"),
        size: u64::from(padded_row) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("read_f16"),
        });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: mip,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    let submission = gpu.queue.submit([enc.finish()]);
    let (tx, rx) = mpsc::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |r| {
        let _ = tx.send(r);
    });
    wait(gpu, &submission);
    rx.recv()
        .expect("read_f16 map callback dropped")
        .expect("read_f16 buffer failed to map");
    let mut out = Vec::with_capacity((w * h * channels) as usize);
    {
        let view = buffer.get_mapped_range(..).expect("mapped range");
        for chunk in view.chunks(padded_row as usize) {
            out.extend(
                chunk[..row as usize]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&b| f16_to_f32(u16::from_le_bytes(b))),
            );
        }
    }
    buffer.unmap();
    (w, h, out)
}
