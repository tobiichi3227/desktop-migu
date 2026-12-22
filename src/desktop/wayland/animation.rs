//! A synchronized child surface for autonomous play. The file-backed buffers
//! are immutable, so KWin can keep reading a frame through the next loop.
mod cache;

use self::cache::{Strip, Tile};
use super::{Layer, State};
use crate::{ambient::Frame, render::Renderer};
use anyhow::{Context, Result, ensure};
use glam::Vec2;
use std::{
    fs::File,
    os::{fd::AsFd, unix::fs::FileExt},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};
use wayland_client::{
    Proxy, QueueHandle, delegate_noop,
    protocol::{
        wl_buffer, wl_output::Transform, wl_shm, wl_shm_pool, wl_subcompositor,
        wl_subsurface::WlSubsurface, wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;

delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: ignore wl_subcompositor::WlSubcompositor);
delegate_noop!(State: ignore WlSubsurface);

impl Tile {
    // Position the edges independently, so a half-pixel size never moves
    // the feet or the mirror axis. Picking uses the same rounded rectangle.
    fn destination(&self, root: Vec2, flipped: bool, zoom: f32) -> Tile {
        let x = if flipped {
            -self.x - self.width
        } else {
            self.x
        };
        let point = |x: i32, y: i32| {
            (root + Vec2::new(x as f32, y as f32) * zoom)
                .round()
                .as_ivec2()
        };
        let start = point(x, self.y);
        let end = point(x + self.width, self.y + self.height);
        Tile {
            x: start.x,
            y: start.y,
            width: (end.x - start.x).max(1),
            height: (end.y - start.y).max(1),
        }
    }

    fn pixel(&self, dest: Tile, scale: i32, flipped: bool, pos: Vec2) -> Option<i32> {
        let width = self.width * scale;
        let height = self.height * scale;
        let x = ((pos.x - dest.x as f32) * width as f32 / dest.width as f32).floor() as i32;
        let y = ((pos.y - dest.y as f32) * height as f32 / dest.height as f32).floor() as i32;
        if !(0..width).contains(&x) || !(0..height).contains(&y) {
            return None;
        }
        let x = if flipped { width - 1 - x } else { x };
        Some(y * width + x)
    }
}

pub(super) struct Animation {
    surface: WlSurface,
    child: WlSubsurface,
    viewport: Option<WpViewport>,
    zoom: f32,
    shm: wl_shm::WlShm,
    frames: Vec<(Tile, wl_buffer::WlBuffer, i32)>,
    pixels: Option<(File, i32)>,
    visible: bool,
    requested: i32,
    worker: Option<JoinHandle<Result<Strip>>>,
    cancel: Arc<AtomicBool>,
}

impl Animation {
    pub fn new(layer: &Layer) -> Result<Self> {
        let state = &layer.state;
        let registry = state.registry.as_ref().context("missing registry")?;
        let global = |interface: &str| {
            state
                .globals
                .iter()
                .find(|(_, name, _)| name == interface)
                .map(|g| g.0)
                .with_context(|| format!("missing {interface}"))
        };
        ensure!(layer.surface.version() >= 3, "buffer scaling unavailable");
        let qh = &layer.qh;
        let shm = registry.bind(global("wl_shm")?, 1, qh, ());
        let sub: wl_subcompositor::WlSubcompositor =
            registry.bind(global("wl_subcompositor")?, 1, qh, ());
        let surface = layer.compositor.create_surface(qh, ());
        let child = sub.get_subsurface(&surface, &layer.surface, qh, ());
        sub.destroy();
        let viewport = state
            .viewporter
            .as_ref()
            .map(|v| v.get_viewport(&surface, qh, ()));
        // The parent owns pointer input, including the transition to picking.
        let empty = layer.compositor.create_region(qh, ());
        surface.set_input_region(Some(&empty));
        empty.destroy();
        Ok(Self {
            surface,
            child,
            viewport,
            zoom: 1.,
            shm,
            frames: Vec::new(),
            pixels: None,
            visible: false,
            requested: 0,
            worker: None,
            cancel: Arc::default(),
        })
    }

    // Rendering the strip is independent of the live rig. Neither a cache
    // miss nor a scale change should stall input or the first greeting.
    pub fn prepare(
        &mut self,
        renderer: &Renderer,
        dpi: f64,
        zoom: f32,
        qh: &QueueHandle<State>,
    ) -> Result<()> {
        self.zoom = zoom;
        if let Some(worker) = &self.worker {
            if !worker.is_finished() {
                return Ok(());
            }
            let strip = self
                .worker
                .take()
                .unwrap()
                .join()
                .map_err(|_| anyhow::anyhow!("desktop frame worker stopped"))??;
            self.install(strip, qh)?;
        }
        // Keep the sharper frames when shrinking or moving to a lower DPI.
        let scale = (dpi * f64::from(zoom)).ceil().clamp(2., 4.) as i32;
        if self.requested < scale {
            self.requested = scale;
            let (d, q) = (renderer.d.clone(), renderer.q.clone());
            let cancel = self.cancel.clone();
            self.worker = Some(
                thread::Builder::new()
                    .name("migu-precache".into())
                    .spawn(move || cache::prepare(d, q, scale, &cancel))?,
            );
        }
        Ok(())
    }

    fn install(&mut self, strip: Strip, qh: &QueueHandle<State>) -> Result<()> {
        let len = i32::try_from(strip.file.metadata()?.len())?;
        let pool = self.shm.create_pool(strip.file.as_fd(), len, qh, ());
        let mut offset = cache::offset();
        for (_, buffer, _) in self.frames.drain(..) {
            buffer.destroy();
        }
        self.requested = strip.scale;
        self.surface.set_buffer_scale(strip.scale);
        for tile in strip.tiles {
            let width = tile.width * strip.scale;
            let height = tile.height * strip.scale;
            let stride = width * 4;
            let buffer = pool.create_buffer(
                offset,
                width,
                height,
                stride,
                wl_shm::Format::Argb8888,
                qh,
                (),
            );
            self.frames.push((tile, buffer, offset));
            offset += stride * height;
        }
        pool.destroy();
        self.pixels = Some((strip.file, strip.scale));
        Ok(())
    }

    pub fn ready(&self) -> bool {
        !self.frames.is_empty() && (self.viewport.is_some() || (self.zoom - 1.).abs() < 0.001)
    }

    // A stationary pointer can still click as she walks past. Inspect one
    // premultiplied pixel instead of posing and picking the whole mesh.
    pub fn hit(&self, frame: Frame, root: Vec2, pos: Vec2) -> bool {
        let Some((file, scale)) = &self.pixels else {
            return false;
        };
        let (tile, _, offset) = &self.frames[frame.index];
        let dest = tile.destination(root, frame.flipped, self.zoom);
        let Some(index) = tile.pixel(dest, *scale, frame.flipped, pos) else {
            return false;
        };
        let at = offset + 4 * index;
        let mut pixel = [0; 4];
        file.read_exact_at(&mut pixel, at as u64).is_ok() && u32::from_ne_bytes(pixel) >> 24 >= 128
    }

    pub fn show(&mut self, frame: Frame, root: Vec2) -> bool {
        let (tile, buffer, _) = &self.frames[frame.index];
        let dest = tile.destination(root, frame.flipped, self.zoom);
        self.child.set_position(dest.x, dest.y);
        if let Some(viewport) = &self.viewport {
            viewport.set_destination(dest.width, dest.height);
        }
        self.surface.set_buffer_transform(if frame.flipped {
            Transform::Flipped
        } else {
            Transform::Normal
        });
        self.surface.attach(Some(buffer), 0, 0);
        self.surface.damage(0, 0, dest.width, dest.height);
        self.surface.commit();
        std::mem::replace(&mut self.visible, true)
    }

    pub fn hide(&mut self) {
        if std::mem::take(&mut self.visible) {
            self.surface.attach(None, 0, 0);
            self.surface.commit();
        }
    }
}

impl Drop for Animation {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.cancel.store(true, Ordering::Relaxed);
            let _ = worker.join();
        }
    }
}

#[test]
fn scaled_playback_and_picking_use_the_same_edges() {
    let tile = Tile {
        x: -71,
        y: -127,
        width: 145,
        height: 128,
    };
    let root = Vec2::new(312.333, 407.75);
    for percent in crate::settings::SIZES {
        let zoom = f32::from(percent) / 100.;
        for flipped in [false, true] {
            let dest = tile.destination(root, flipped, zoom);
            let edge = Vec2::new(dest.x as f32, dest.y as f32);
            let end = edge + Vec2::new(dest.width as f32, dest.height as f32);
            assert!(((end.y - root.y) - zoom).abs() <= 0.5);
            assert!((dest.width as f32 - tile.width as f32 * zoom).abs() <= 1.);
            assert_eq!(
                tile.pixel(dest, 2, flipped, edge),
                Some(if flipped { 289 } else { 0 })
            );
            assert!(
                tile.pixel(dest, 2, flipped, end - Vec2::splat(0.1))
                    .is_some()
            );
            assert!(tile.pixel(dest, 2, flipped, end).is_none());
            assert!(
                tile.pixel(dest, 2, flipped, edge - Vec2::splat(0.1))
                    .is_none()
            );
        }
    }
}
