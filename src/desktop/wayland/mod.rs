//! A full-output transparent overlay using wlr-layer-shell. It carries the
//! same wgpu renderer as the X11, Windows and macOS desktop windows, but
//! Wayland does not let a client position an ordinary window or pass clicks
//! through it selectively, so the overlay is its own protocol surface.
mod animation;
pub mod compositor;
pub mod input;
mod kwin;
mod sampler;

use self::compositor::Compositor;
use super::Event;
use crate::ledges::WindowRect;
use anyhow::{Context, Result, anyhow, bail};
use glam::Vec2;
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle, WaylandWindowHandle,
};
use std::{cell::RefCell, collections::VecDeque, ffi::c_void, ptr::NonNull, rc::Rc, time::Instant};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::WaylandError,
    protocol::{wl_compositor, wl_output, wl_pointer, wl_region, wl_registry, wl_seat, wl_surface},
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

const BTN_LEFT: u32 = 0x110;

/// No monitor is connected, or none that would take the overlay.
#[derive(Debug)]
pub struct NoOutput;

impl std::fmt::Display for NoOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("No monitor is available for the overlay")
    }
}

impl std::error::Error for NoOutput {}

struct OutputBinding {
    global: u32,
    proxy: wl_output::WlOutput,
    name: Option<String>,
    scale: i32,
}

#[derive(Default)]
struct State {
    registry: Option<wl_registry::WlRegistry>,
    globals: Vec<(u32, String, u32)>,
    compositor: Option<wl_compositor::WlCompositor>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    outputs: Vec<OutputBinding>,
    configure: Option<(u32, u32, u32)>,
    closed: bool,
    input: VecDeque<InputEvent>,
}

enum InputEvent {
    Enter(f64, f64),
    Motion(f64, f64),
    Leave,
    Button(bool),
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => state.globals.push((name, interface, version)),
            wl_registry::Event::GlobalRemove { name } => {
                state.outputs.retain(|output| output.global != name);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_region::WlRegion, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_region::WlRegion,
        _: wl_region::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_viewport::WpViewport, ()> for State {
    fn event(
        _: &mut Self,
        _: &wp_viewport::WpViewport,
        _: wp_viewport::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _: zwlr_layer_shell_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wp_viewporter::WpViewporter, ()> for State {
    fn event(
        _: &mut Self,
        _: &wp_viewporter::WpViewporter,
        _: wp_viewporter::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, u32> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        data: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.outputs.iter_mut().find(|o| o.global == *data) else {
            return;
        };
        match event {
            wl_output::Event::Name { name } => output.name = Some(name),
            wl_output::Event::Scale { factor } => output.scale = factor,
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities } = event
            && let WEnum::Value(capabilities) = capabilities
            && capabilities.contains(wl_seat::Capability::Pointer)
            && state.pointer.is_none()
        {
            state.pointer = Some(seat.get_pointer(qh, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            } => state
                .input
                .push_back(InputEvent::Enter(surface_x, surface_y)),
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => state
                .input
                .push_back(InputEvent::Motion(surface_x, surface_y)),
            wl_pointer::Event::Leave { .. } => state.input.push_back(InputEvent::Leave),
            wl_pointer::Event::Button {
                button,
                state: value,
                ..
            } if button == BTN_LEFT => {
                let pressed = matches!(value, WEnum::Value(wl_pointer::ButtonState::Pressed));
                state.input.push_back(InputEvent::Button(pressed));
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
                ..
            } => state.configure = Some((serial, width, height)),
            zwlr_layer_surface_v1::Event::Closed => state.closed = true,
            _ => {}
        }
    }
}

pub struct Layer {
    conn: Connection,
    queue: EventQueue<State>,
    qh: QueueHandle<State>,
    state: State,
    surface: wl_surface::WlSurface,
    layer_surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    compositor: wl_compositor::WlCompositor,
    viewport: Option<wp_viewport::WpViewport>,
    compositor_ipc: Compositor,
    animation: Option<animation::Animation>,
    output_global: Option<u32>,
    output_name: String,
    output_origin: Vec2,
    logical: (u32, u32),
    physical: (u32, u32),
    scale: f64,
    dpi: f64,
    buffer_scale: i32,
    last_region: Option<Vec<(i32, i32, i32, i32)>>,
    pointer_inside: bool,
    pointer_pos: Option<Vec2>,
    pointer_down: bool,
    handover_hold: bool,
    override_cursor: Option<Vec2>,
    global_cursor: Option<Vec2>,
    motion: Option<input::PointerInput>,
    motion_cursor: Option<Vec2>,
    motion_scale: f32,
    calib_raw: f32,
    calib_screen: f32,
    motion_delta: Vec2,
    input_warned: bool,
    own_window: Option<compositor::LogicalRect>,
    window_revision: Option<u64>,
    pending_events: VecDeque<Event>,
}

impl Layer {
    pub fn new() -> Result<Self> {
        let conn = Connection::connect_to_env().context("connect to the Wayland display")?;
        let mut queue = conn.new_event_queue::<State>();
        let qh = queue.handle();
        let mut state = State::default();
        let registry = conn.display().get_registry(&qh, ());
        state.registry = Some(registry.clone());
        queue
            .roundtrip(&mut state)
            .map_err(|e| anyhow!("Wayland registry: {e}"))?;

        let global = |state: &State, interface: &str| {
            state
                .globals
                .iter()
                .find(|(_, name, _)| name == interface)
                .map(|(name, _, version)| (*name, *version))
        };
        let Some((compositor_name, compositor_version)) = global(&state, "wl_compositor") else {
            bail!("Wayland compositor has no wl_compositor");
        };
        let Some((layer_name, layer_version)) = global(&state, "zwlr_layer_shell_v1") else {
            bail!("Wayland compositor has no zwlr_layer_shell_v1");
        };
        state.compositor = Some(registry.bind(compositor_name, compositor_version.min(6), &qh, ()));
        state.layer_shell = Some(registry.bind(layer_name, layer_version.min(4), &qh, ()));
        if let Some((name, version)) = global(&state, "wp_viewporter") {
            state.viewporter = Some(registry.bind(name, version.min(1), &qh, ()));
        }
        let seat = global(&state, "wl_seat").map(|(name, version)| {
            registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(9), &qh, ())
        });
        for (name, interface, version) in state.globals.clone() {
            if interface == "wl_output" {
                let proxy = registry.bind::<wl_output::WlOutput, u32, State>(
                    name,
                    version.min(4),
                    &qh,
                    name,
                );
                state.outputs.push(OutputBinding {
                    global: name,
                    proxy,
                    name: None,
                    scale: 1,
                });
            }
        }
        state.seat = seat;
        queue
            .roundtrip(&mut state)
            .map_err(|e| anyhow!("Wayland globals: {e}"))?;

        if state.outputs.is_empty() {
            return Err(NoOutput.into());
        }

        let compositor_ipc = Compositor::detect();
        let preferred = compositor_ipc.focused_output();
        let chosen = preferred.as_ref().and_then(|preferred| {
            state
                .outputs
                .iter()
                .position(|o| o.name.as_deref() == Some(preferred.name.as_str()))
        });
        let (output_name, output_origin, scale) = match (&preferred, chosen) {
            (Some(preferred), Some(_)) => {
                (preferred.name.clone(), preferred.origin, preferred.scale)
            }
            (Some(preferred), None) => (preferred.name.clone(), preferred.origin, preferred.scale),
            (None, Some(index)) => {
                let output = &state.outputs[index];
                (
                    output.name.clone().unwrap_or_default(),
                    Vec2::ZERO,
                    f64::from(output.scale.max(1)),
                )
            }
            (None, None) => (String::new(), Vec2::ZERO, 1.),
        };
        let output = chosen
            .map(|index| &state.outputs[index])
            .or_else(|| state.outputs.first());
        let output_global = output.map(|o| o.global);
        let scale = if compositor_ipc.supports_surfaces() || preferred.is_some() {
            scale
        } else {
            f64::from(output.map_or(1, |o| o.scale).max(1))
        };

        let compositor = state.compositor.as_ref().unwrap().clone();
        let layer_shell = state.layer_shell.as_ref().unwrap().clone();
        let surface = compositor.create_surface(&qh, ());
        let output_proxy = output.map(|o| &o.proxy);
        let layer_surface = layer_shell.get_layer_surface(
            &surface,
            output_proxy,
            zwlr_layer_shell_v1::Layer::Overlay,
            "net.mercen.migu".into(),
            &qh,
            (),
        );
        layer_surface.set_anchor(
            zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Bottom
                | zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Right,
        );
        // Zero stands on top of the panels, -1 covers them.
        layer_surface.set_exclusive_zone(if compositor_ipc.respects_panels() {
            0
        } else {
            -1
        });
        layer_surface
            .set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::None);
        layer_surface.set_size(0, 0);
        let viewport = state
            .viewporter
            .as_ref()
            .map(|viewporter| viewporter.get_viewport(&surface, &qh, ()));
        let buffer_scale = if viewport.is_some() {
            1
        } else {
            scale.ceil().max(1.0) as i32
        };
        surface.set_buffer_scale(buffer_scale);
        // An explicit empty region is what makes the uncovered surface
        // click-through; a null region means the whole surface.
        let empty = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&empty));
        surface.commit();
        empty.destroy();
        let _ = conn.flush();

        let mut configure = None;
        for _ in 0..8 {
            queue
                .roundtrip(&mut state)
                .map_err(|e| anyhow!("Wayland layer configure: {e}"))?;
            if let Some((serial, width, height)) = state.configure.take() {
                layer_surface.ack_configure(serial);
                configure = Some((width, height));
                break;
            }
        }
        let Some((width, height)) = configure else {
            return Err(NoOutput.into());
        };
        let fallback = preferred.as_ref().map(|o| (o.width, o.height));
        let logical = match (width, height, fallback) {
            (w, h, _) if w > 0 && h > 0 => (w, h),
            (_, _, Some((w, h))) if w > 0. && h > 0. => (w.round() as u32, h.round() as u32),
            _ => (1, 1),
        };
        if let Some(viewport) = &viewport {
            viewport.set_destination(logical.0 as i32, logical.1 as i32);
        }
        let physical = physical_size(logical, scale, viewport.is_some());
        let dpi = if viewport.is_some() {
            scale
        } else {
            f64::from(buffer_scale)
        };
        let _ = conn.flush();
        let motion = if compositor_ipc.supplies_cursor() {
            None
        } else {
            Some(input::PointerInput::new())
        };
        let mut layer = Self {
            conn,
            queue,
            qh,
            state,
            surface,
            layer_surface,
            compositor,
            viewport,
            compositor_ipc,
            animation: None,
            output_global,
            output_name,
            output_origin,
            logical,
            physical,
            scale,
            dpi,
            buffer_scale,
            last_region: None,
            pointer_inside: false,
            pointer_pos: None,
            pointer_down: false,
            handover_hold: false,
            override_cursor: None,
            global_cursor: None,
            motion,
            motion_cursor: None,
            motion_scale: 1.,
            calib_raw: 0.,
            calib_screen: 0.,
            motion_delta: Vec2::ZERO,
            input_warned: false,
            own_window: None,
            window_revision: None,
            pending_events: VecDeque::new(),
        };
        if matches!(layer.compositor_ipc, Compositor::Kwin(_))
            && !std::env::args_os().any(|s| s == "--full-physics")
        {
            match animation::Animation::new(&layer) {
                Ok(animation) => layer.animation = Some(animation),
                Err(error) => eprintln!("Using live desktop animation: {error}"),
            }
        }
        layer.refresh_cursor();
        Ok(layer)
    }

    pub fn physical_size(&self) -> (u32, u32) {
        self.physical
    }

    pub fn dpi(&self) -> f64 {
        self.dpi
    }

    pub fn prepare_animation(&mut self, renderer: &crate::render::Renderer, zoom: f32) {
        if let Some(animation) = self.animation.as_mut()
            && let Err(e) = animation.prepare(renderer, self.dpi, zoom, &self.qh)
        {
            eprintln!("Could not prepare desktop animation: {e:#}");
        }
    }
    pub fn stop_animation(&mut self) {
        self.animation = None;
    }

    pub fn has_animation(&self) -> bool {
        self.animation
            .as_ref()
            .is_some_and(animation::Animation::ready)
    }

    // A change of renderer takes effect on the same parent commit as the
    // GPU clear or paint. Between changes, no GPU presentation is needed.
    pub fn animate(&mut self, frame: crate::ambient::Frame, origin: Vec2) -> bool {
        let dpi = self.dpi as f32;
        let root = origin / dpi;
        let region = self
            .cursor()
            .filter(|&pos| {
                self.animation
                    .as_ref()
                    .is_some_and(|a| a.hit(frame, root, pos / dpi))
            })
            .map(|p| [(p.x - dpi, p.y - dpi, p.x + dpi, p.y + dpi)]);
        self.set_pointer_region(region.as_ref().map(|r| r.as_slice()));
        let animation = self.animation.as_mut().expect("animation enabled");
        if animation.show(frame, root) {
            self.surface.commit();
            let _ = self.conn.flush();
            return true;
        }
        false
    }

    pub fn hide_animation(&mut self) {
        if let Some(animation) = &mut self.animation {
            animation.hide();
        }
    }

    pub fn raw_handles(&self) -> Result<(NonNull<c_void>, NonNull<c_void>)> {
        let display = self.conn.backend().display_ptr();
        let display = NonNull::new(display.cast())
            .ok_or_else(|| anyhow!("Wayland display pointer is null"))?;
        let surface = self.surface.id().as_ptr();
        let surface = NonNull::new(surface.cast())
            .ok_or_else(|| anyhow!("Wayland surface pointer is null"))?;
        Ok((display, surface))
    }

    fn drain(&mut self) -> Result<usize> {
        let mut total = 0;
        for _ in 0..16 {
            let dispatched = self
                .queue
                .dispatch_pending(&mut self.state)
                .map_err(|e| anyhow!("Wayland dispatch: {e}"))?;
            total += dispatched;
            let _ = self.conn.flush();
            let backend = self.conn.backend();
            let fd = backend.poll_fd();
            let mut poll = libc::pollfd {
                fd: std::os::fd::AsRawFd::as_raw_fd(&fd),
                events: libc::POLLIN,
                revents: 0,
            };
            let ready = unsafe { libc::poll(&mut poll, 1, 0) };
            if ready <= 0 || poll.revents & libc::POLLIN == 0 {
                break;
            }
            if let Some(guard) = self.conn.prepare_read() {
                match guard.read() {
                    Ok(count) => total += count,
                    Err(WaylandError::Io(error))
                        if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(error) => return Err(anyhow!("Wayland read: {error}")),
                }
            } else if dispatched == 0 {
                break;
            }
        }
        Ok(total)
    }

    pub fn poll(&mut self) -> Vec<Event> {
        if let Err(error) = self.drain() {
            eprintln!("Wayland connection: {error}");
            self.pending_events.push_back(Event::Closed);
        }
        let now = Instant::now();
        let raw_delta = self
            .motion
            .as_mut()
            .map(|motion| motion.poll(now))
            .unwrap_or(Vec2::ZERO);
        let motion_active = self
            .motion
            .as_ref()
            .is_some_and(input::PointerInput::active);
        if !self.input_warned
            && self
                .motion
                .as_ref()
                .is_some_and(input::PointerInput::blocked)
        {
            self.input_warned = true;
            eprintln!(
                "Desktop Migu: mouse input is not readable for Wayland cursor tracking. \
                 Run the installer with --input-access."
            );
        }
        self.motion_delta = Vec2::ZERO;
        let pointer_was_inside = self.pointer_inside;
        let mut exact_motion = Vec2::ZERO;
        let mut events = Vec::new();
        let factor = self.dpi as f32;
        while let Some(input) = self.state.input.pop_front() {
            match input {
                InputEvent::Enter(x, y) | InputEvent::Motion(x, y) => {
                    let logical = Vec2::new(x as f32, y as f32);
                    let pos = logical * factor;
                    if self.pointer_inside
                        && let Some(previous) = self.pointer_pos
                    {
                        exact_motion += (pos - previous) / factor;
                    }
                    self.motion_cursor = Some(logical);
                    self.pointer_pos = Some(pos);
                    self.pointer_inside = true;
                    self.override_cursor = None;
                    events.push(Event::PointerMoved(pos));
                }
                InputEvent::Leave => {
                    if self.pointer_inside || self.pointer_down {
                        self.pointer_inside = false;
                        if !self.pointer_down {
                            self.pointer_pos = None;
                        }
                        events.push(Event::PointerLeft);
                    }
                }
                InputEvent::Button(pressed) => {
                    self.pointer_down = pressed;
                    self.handover_hold = false;
                    events.push(Event::Button(pressed));
                }
            }
        }
        if motion_active
            && !pointer_was_inside
            && self.override_cursor.is_none()
            && !self.pointer_inside
            && !self.pointer_down
            && raw_delta != Vec2::ZERO
        {
            let size = Vec2::new(self.logical.0 as f32, self.logical.1 as f32);
            let base = self.motion_cursor.unwrap_or(size * 0.5);
            let max = (size - Vec2::ONE).max(Vec2::ZERO);
            // Raw counts are not pixels. Limit the estimated chase target's
            // travel, but let the recognizer see the entire relative stroke.
            self.motion_delta = raw_delta;
            let step = (raw_delta * self.motion_scale).clamp_length_max(16.);
            self.motion_cursor = Some((base + step).clamp(Vec2::ZERO, max));
        }
        if self.pointer_inside
            && pointer_was_inside
            && exact_motion.length() > 0.01
            && raw_delta.length() > 0.01
        {
            self.calib_raw += raw_delta.length();
            self.calib_screen += exact_motion.length();
            if self.calib_raw >= 60. && self.calib_screen >= 30. {
                let ratio = self.calib_screen / self.calib_raw;
                if (0.02..=20.).contains(&ratio) {
                    self.motion_scale = self.motion_scale * 0.65 + ratio * 0.35;
                }
                self.calib_raw = 0.;
                self.calib_screen = 0.;
            }
        } else if !self.pointer_inside {
            self.calib_raw = 0.;
            self.calib_screen = 0.;
        }
        if let Some((serial, width, height)) = self.state.configure.take() {
            self.layer_surface.ack_configure(serial);
            let logical = match (width, height) {
                (w, h) if w > 0 && h > 0 => (w, h),
                _ => self.logical,
            };
            let changed = logical != self.logical;
            self.logical = logical;
            self.update_output_geometry();
            if changed {
                events.push(Event::Resized);
            }
        }
        if !self.compositor_ipc.supports_surfaces()
            && let Some(factor) = self.output_scale()
            && self.set_scale(f64::from(factor.max(1)))
        {
            events.push(Event::Resized);
        }
        self.refresh_cursor();
        while let Some(event) = self.pending_events.pop_front() {
            events.push(event);
        }
        if self.state.closed {
            events.push(Event::Closed);
            self.state.closed = false;
        }
        events
    }

    pub(super) fn same_output(&self, other: &Self) -> bool {
        self.output_global.is_some() && self.output_global == other.output_global
    }

    fn output_scale(&self) -> Option<i32> {
        let output = self
            .state
            .outputs
            .iter()
            .find(|o| Some(o.global) == self.output_global)
            .or_else(|| self.state.outputs.first())?;
        Some(output.scale)
    }

    fn set_scale(&mut self, scale: f64) -> bool {
        let scale = scale.max(1.0);
        if (scale - self.scale).abs() < 1e-3 {
            return false;
        }
        self.scale = scale;
        self.update_output_geometry();
        true
    }

    fn update_output_geometry(&mut self) {
        let logical = self.logical;
        self.physical = physical_size(logical, self.scale, self.viewport.is_some());
        self.buffer_scale = if self.viewport.is_some() {
            1
        } else {
            self.scale.ceil().max(1.0) as i32
        };
        self.dpi = if self.viewport.is_some() {
            self.scale
        } else {
            f64::from(self.buffer_scale)
        };
        self.surface.set_buffer_scale(self.buffer_scale);
        if let Some(viewport) = &self.viewport {
            viewport.set_destination(logical.0 as i32, logical.1 as i32);
        }
        if let Some(cursor) = &mut self.motion_cursor {
            let size = Vec2::new(logical.0 as f32, logical.1 as f32);
            *cursor = cursor.clamp(Vec2::ZERO, (size - Vec2::ONE).max(Vec2::ZERO));
        }
    }

    fn refresh_cursor(&mut self) {
        if self.compositor_ipc.supports_surfaces() {
            self.global_cursor = self
                .compositor_ipc
                .cursor()
                .map(|global| (global - self.output_origin) * self.dpi as f32);
        } else {
            self.global_cursor = None;
        }
    }

    pub fn reports_windows(&self) -> bool {
        matches!(self.compositor_ipc, Compositor::Kwin(_))
    }

    pub fn has_global_cursor(&self) -> bool {
        self.compositor_ipc.supplies_cursor() && self.global_cursor.is_some()
    }

    pub fn remote_motion(&self) -> Option<(Vec2, Vec2)> {
        if self.pointer_inside
            || self.pointer_down
            || self.handover_hold
            || self.override_cursor.is_some()
            || self.global_cursor.is_some()
            || !self.motion.as_ref()?.active()
        {
            return None;
        }
        Some((self.motion_cursor? * self.dpi as f32, self.motion_delta))
    }

    pub fn cursor(&self) -> Option<Vec2> {
        if let Some(cursor) = self.global_cursor {
            return Some(cursor);
        }
        if let Some(cursor) = self.override_cursor {
            return Some(cursor);
        }
        if self.pointer_inside || self.pointer_down {
            self.pointer_pos
        } else {
            None
        }
    }

    pub fn button(&self) -> bool {
        self.pointer_down || self.handover_hold
    }

    pub fn begin_handover(&mut self) {
        self.handover_hold = true;
    }

    pub fn end_handover(&mut self) {
        self.handover_hold = false;
        self.override_cursor = None;
    }

    pub fn set_cursor_override(&mut self, cursor: Option<Vec2>) {
        self.override_cursor = cursor;
        if let Some(cursor) = cursor {
            self.motion_cursor = Some(cursor / self.dpi as f32);
        }
    }

    fn snapshot_windows(&mut self, seen: Option<u64>) -> Option<(Option<u64>, Vec<WindowRect>)> {
        if !self.compositor_ipc.supports_surfaces() {
            return None;
        }
        let (revision, snapshot) = self.compositor_ipc.snapshot(&self.output_name, seen)?;
        if let Some(output) = &snapshot.output {
            self.output_origin = output.origin;
            if output.scale > 0. && self.set_scale(output.scale) {
                self.pending_events.push_back(Event::Resized);
            }
        }
        self.own_window = snapshot.own;
        if let Some(cursor) = snapshot.cursor {
            self.global_cursor = Some((cursor - self.output_origin) * self.dpi as f32);
        }
        Some((
            revision,
            compositor::physical_windows(&snapshot, self.output_origin, self.dpi),
        ))
    }

    pub fn windows(&mut self) -> Option<Vec<WindowRect>> {
        let (revision, windows) = self.snapshot_windows(self.window_revision)?;
        self.window_revision = revision;
        Some(windows)
    }

    /// Convert a point in the tutorial window's physical pixels into the
    /// overlay's physical pixels. Hyprland knows the real pointer position;
    /// niri exposes our own window's geometry instead.
    pub fn locate_window_point(&mut self, point: Vec2, window_dpi: f64) -> Option<Vec2> {
        if self.own_window.is_none() && self.compositor_ipc.supports_surfaces() {
            // This one-off lookup supplies the tutorial geometry. Let the
            // desktop scan consume the same KWin generation afterwards.
            self.snapshot_windows(None);
        }
        if let Some(cursor) = self.global_cursor {
            return Some(cursor);
        }
        let own = self.own_window?;
        let logical = point / window_dpi as f32;
        let global = Vec2::new(own.left, own.top) + logical;
        Some((global - self.output_origin) * self.dpi as f32)
    }

    pub fn set_pointer_region(&mut self, rects: Option<&[(f32, f32, f32, f32)]>) {
        let factor = self.dpi as f32;
        let mut known = Vec::new();
        for &(left, top, right, bottom) in rects.unwrap_or_default() {
            if !left.is_finite() || !top.is_finite() || !right.is_finite() || !bottom.is_finite() {
                continue;
            }
            let x = (left / factor).floor().max(0.0) as i32;
            let y = (top / factor).floor().max(0.0) as i32;
            let right = (right / factor).ceil().min(self.logical.0 as f32) as i32;
            let bottom = (bottom / factor).ceil().min(self.logical.1 as f32) as i32;
            let width = right - x;
            let height = bottom - y;
            if width > 0 && height > 0 {
                known.push((x, y, width, height));
            }
        }
        known.sort_unstable();
        known.dedup();
        if self.last_region.as_ref() == Some(&known) {
            return;
        }
        let region = self.compositor.create_region(&self.qh, ());
        for &(x, y, width, height) in &known {
            region.add(x, y, width, height);
        }
        self.surface.set_input_region(Some(&region));
        self.surface.commit();
        region.destroy();
        self.last_region = Some(known);
        let _ = self.conn.flush();
    }
}

fn physical_size(logical: (u32, u32), scale: f64, viewporter: bool) -> (u32, u32) {
    if viewporter {
        (
            ((logical.0 as f64 * scale).round() as u32).max(1),
            ((logical.1 as f64 * scale).round() as u32).max(1),
        )
    } else {
        let factor = scale.ceil().max(1.0) as u32;
        ((logical.0 * factor).max(1), (logical.1 * factor).max(1))
    }
}

/// Create a wgpu surface over a layer-shell surface. The layer must outlive
/// the returned surface; `Pane` and `Desktop` both hold the same handle.
pub fn create_wgpu_surface(
    instance: &wgpu::Instance,
    layer: &Rc<RefCell<Layer>>,
) -> Result<wgpu::Surface<'static>> {
    let layer = layer.borrow();
    let (display, surface) = layer.raw_handles()?;
    let raw_display = RawDisplayHandle::Wayland(WaylandDisplayHandle::new(display));
    let raw_window = RawWindowHandle::Wayland(WaylandWindowHandle::new(surface));
    // SAFETY: the Wayland connection and wl_surface are owned by `Layer`,
    // which is kept alive by the `Rc` held alongside the returned surface.
    unsafe {
        instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: raw_display,
                raw_window_handle: raw_window,
            })
            .map_err(|e| anyhow!("Wayland wgpu surface: {e}"))
    }
}
