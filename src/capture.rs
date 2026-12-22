//! Headless frame capture uses the application's actual wgpu render pipelines.
use crate::{
    render::{Drawing, Renderer, View},
    rig::Rig,
};
use anyhow::Result;
use std::sync::mpsc;
use wgpu::*;

pub struct Camera {
    pub renderer: Renderer,
    pub view: View,
    target: Texture,
    buffer: Buffer,
    pitch: u32,
}
impl Camera {
    #[cfg(test)]
    pub fn new(r: &Rig, w: u32, h: u32, zoom: f32) -> Result<Self> {
        let adapter = pollster::block_on(crate::render::adapter(&Instance::default(), None))?;
        let (d, q) = pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))?;
        Ok(Self::with_device(
            r,
            View::new(w, h, zoom),
            d,
            q,
            TextureFormat::Rgba8Unorm,
        ))
    }
    pub fn with_device(r: &Rig, view: View, d: Device, q: Queue, format: TextureFormat) -> Self {
        let [w, h] = view.size;
        let target = d.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            mip_level_count: 1,
            sample_count: 1,
            view_formats: &[],
        });
        let pitch = (w * 4).next_multiple_of(256);
        let buffer = d.create_buffer(&BufferDescriptor {
            label: None,
            size: (pitch * h) as u64,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            renderer: Renderer::new(d, q, r, format),
            target,
            buffer,
            pitch,
            view,
        }
    }
    pub fn frame(&mut self, drawing: &Drawing) -> Result<Vec<u8>> {
        self.record(|r, enc, target, view| r.paint(enc, target, view, drawing))
    }
    pub fn record(
        &mut self,
        paint: impl FnOnce(&mut Renderer, &mut CommandEncoder, &TextureView, &View),
    ) -> Result<Vec<u8>> {
        let r = &mut self.renderer;
        let mut enc = r.d.create_command_encoder(&Default::default());
        let target = self.target.create_view(&Default::default());
        paint(r, &mut enc, &target, &self.view);
        enc.copy_texture_to_buffer(
            self.target.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.pitch),
                    rows_per_image: None,
                },
            },
            self.target.size(),
        );
        r.q.submit([enc.finish()]);
        let (tx, rx) = mpsc::channel();
        let slice = self.buffer.slice(..);
        slice.map_async(MapMode::Read, move |v| {
            let _ = tx.send(v);
        });
        r.d.poll(PollType::wait_indefinitely())?;
        rx.recv()??;
        let bytes = slice
            .get_mapped_range()
            .chunks_exact(self.pitch as usize)
            .flat_map(|row| row[..(4 * self.view.size[0]) as usize].iter().copied())
            .collect();
        self.buffer.unmap();
        Ok(bytes)
    }
}
