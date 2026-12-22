pub use crate::capture::Camera;
use crate::render::View;
use anyhow::Result;
use std::path::Path;

pub fn save(path: impl AsRef<Path>, w: u32, h: u32, data: &[u8]) -> Result<()> {
    let mut encoder =
        png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(data)?;
    Ok(())
}

/// Draw the pointer for a recorded input replay. Native windows leave it to the OS.
pub fn pointer(frame: &mut [u8], view: &View, cursor: glam::Vec2, pressed: bool) {
    use glam::Vec2;
    let origin = view.screen(cursor);
    let shape = [
        (0., 0.),
        (0., 24.),
        (6., 18.),
        (10., 27.),
        (15., 25.),
        (11., 16.),
        (19., 16.),
        (0., 0.),
    ]
    .map(|(x, y)| Vec2::new(x, y));
    for y in -4..31 {
        for x in -4..24 {
            let q = Vec2::new(x as f32, y as f32);
            let dst = (origin + q).round().as_ivec2();
            if dst.x < 0
                || dst.y < 0
                || dst.x >= view.size[0] as i32
                || dst.y >= view.size[1] as i32
            {
                continue;
            }
            let mut inside = false;
            let mut distance = 100_f32;
            for edge in shape.windows(2) {
                let [a, b] = [edge[0], edge[1]];
                let d = b - a;
                let u = ((q - a).dot(d) / d.length_squared()).clamp(0., 1.);
                distance = distance.min(q.distance(a + d * u));
                if (a.y > q.y) != (b.y > q.y) && q.x < a.x + (q.y - a.y) * d.x / d.y {
                    inside = !inside;
                }
            }
            let i = (dst.y as usize * view.size[0] as usize + dst.x as usize) * 4;
            let fill = if pressed {
                [222., 82., 121.]
            } else {
                [45., 38., 44.]
            };
            let sd = if inside { -distance } else { distance };
            for k in 0..3 {
                let alpha = (0.5 - sd).clamp(0., 1.);
                let c = 255. + (fill[k] - 255.) * alpha;
                frame[i + k] = (c + (frame[i + k] as f32 - c) * (sd - 1.).clamp(0., 1.)) as u8;
            }
        }
    }
}
