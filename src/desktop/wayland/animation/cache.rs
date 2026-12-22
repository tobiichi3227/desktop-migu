//! A single replaceable file doubles as the wl_shm pool. Only the index is
//! read into the process on subsequent launches. KWin pages in the pixels.
use crate::{
    ambient::{BASE, CLIPS, HEIGHT, SCALE, WIDTH},
    brain::Action::{Lie, Rest, Rise, Wave},
    capture::Camera,
    pet::Pet,
    render::View,
    rig::Rig,
    strings::APP_ID,
};
use anyhow::{Context, Result, ensure};
use glam::Vec2;
use std::{
    fs::{self, File},
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    os::unix::fs::MetadataExt,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::NamedTempFile;

// Positions and extents in logical pixels, even on a fractional-scale desktop.
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
#[repr(C)]
pub(super) struct Tile {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub(super) struct Strip {
    pub file: File,
    pub tiles: Vec<Tile>,
    pub scale: i32,
}

fn path() -> Option<PathBuf> {
    let absolute = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let dir = absolute("XDG_CACHE_HOME").or_else(|| Some(absolute("HOME")?.join(".cache")))?;
    Some(dir.join(APP_ID).join("animation.shm"))
}

// Rebuild after a binary (including its embedded rig and shaders) changes.
fn key(scale: i32) -> Result<[u64; 5]> {
    let exe = fs::metadata(std::env::current_exe()?)?;
    Ok([
        u64::from_ne_bytes(*b"MIGU0001"),
        scale as u64,
        exe.len(),
        exe.mtime() as u64,
        exe.mtime_nsec() as u64,
    ])
}

fn count() -> usize {
    CLIPS.iter().map(|clip| clip.2).sum()
}

pub(super) fn offset() -> i32 {
    (size_of::<[u64; 5]>() + count() * size_of::<Tile>()) as i32
}

fn read(mut file: File, minimum: i32) -> Result<Strip> {
    let mut header = [0u64; 5];
    file.read_exact(bytemuck::bytes_of_mut(&mut header))?;
    let scale = i32::try_from(header[1])?;
    ensure!(
        (minimum..=4).contains(&scale) && header == key(scale)?,
        "stale animation cache"
    );
    let mut tiles = vec![Tile::default(); count()];
    file.read_exact(bytemuck::cast_slice_mut(&mut tiles))?;
    let mut size = i64::from(offset());
    for tile in &tiles {
        let (x, y) = (
            tile.x.checked_add(WIDTH as i32 / 2),
            tile.y.checked_add(BASE as i32),
        );
        ensure!(
            (1..=WIDTH as i32).contains(&tile.width)
                && (1..=HEIGHT as i32).contains(&tile.height)
                && x.is_some_and(|v| (0..=WIDTH as i32 - tile.width).contains(&v))
                && y.is_some_and(|v| (0..=HEIGHT as i32 - tile.height).contains(&v)),
            "invalid animation rectangle"
        );
        size += i64::from(tile.width * tile.height * scale * scale * 4);
    }
    ensure!(
        size <= i32::MAX as i64 && file.metadata()?.len() == size as u64,
        "invalid animation length"
    );
    Ok(Strip { file, tiles, scale })
}

pub(super) fn prepare(
    d: wgpu::Device,
    q: wgpu::Queue,
    scale: i32,
    cancel: &AtomicBool,
) -> Result<Strip> {
    // Each Wayland connection needs its own wl_buffers. Only the first
    // pet should bake their shared backing file, even on concurrent launches.
    static BAKER: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = loop {
        ensure!(!cancel.load(Ordering::Relaxed), "animation cancelled");
        match BAKER.try_lock() {
            Ok(guard) => break guard,
            Err(std::sync::TryLockError::Poisoned(e)) => break e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
        }
    };
    let path = path();
    if let Some(path) = &path
        && let Ok(file) = File::options().read(true).write(true).open(path)
        && let Ok(strip) = read(file, scale)
    {
        return Ok(strip);
    }
    let draft = path.as_ref().and_then(|p| {
        let dir = p.parent()?;
        fs::create_dir_all(dir).ok()?;
        NamedTempFile::new_in(dir).ok()
    });
    // An unwritable cache directory still permits playback for this session.
    let mut file = match &draft {
        Some(temp) => temp.as_file().try_clone()?,
        None => tempfile::tempfile()?,
    };
    let start = std::time::Instant::now();
    file.seek(SeekFrom::Start(offset() as u64))?;
    let tiles = bake(d, q, scale as usize, &mut file, cancel)?;
    file.rewind()?;
    file.write_all(bytemuck::bytes_of(&key(scale)?))?;
    file.write_all(bytemuck::cast_slice(&tiles))?;
    file.rewind()?;
    let strip = read(file, scale)?;
    if let (Some(temp), Some(path)) = (draft, path)
        && let Err(e) = temp.persist(&path)
    {
        eprintln!("Could not save {}: {e}", path.display());
    }
    eprintln!(
        "Prepared {} desktop frames at {scale}x in {:.1}s",
        count(),
        start.elapsed().as_secs_f32()
    );
    Ok(strip)
}

fn bake(
    d: wgpu::Device,
    q: wgpu::Queue,
    scale: usize,
    file: &mut File,
    cancel: &AtomicBool,
) -> Result<Vec<Tile>> {
    let rig = Rig::load()?;
    let view = View {
        size: [(WIDTH * scale) as u32, (HEIGHT * scale) as u32],
        origin: Vec2::ZERO,
        scale: SCALE * scale as f32,
        paper: wgpu::Color::TRANSPARENT,
    };
    let mut camera = Camera::with_device(&rig, view, d, q, wgpu::TextureFormat::Bgra8Unorm);
    let mut out = BufWriter::with_capacity(1024 * 1024, file);
    let mut tiles = Vec::with_capacity(count());
    for &(from, act, frames) in CLIPS {
        let mut pet = Pet::new(&rig, 987654321, Vec2::splat(16.));
        // Travel toward the default destination (zero) without reaching it.
        pet.brain.x = -6.;
        let greeting = (from, act) == (Rise, Wave);
        pet.brain.enter(if greeting { Rest } else { from });
        for _ in 0..if from == Lie { 56 } else { 16 } {
            ensure!(!cancel.load(Ordering::Relaxed), "animation cancelled");
            pet.step(&rig);
        }
        if greeting {
            pet.brain.greet(-1.);
            while pet.brain.act == Rise {
                ensure!(!cancel.load(Ordering::Relaxed), "animation cancelled");
                pet.step(&rig);
            }
        } else {
            pet.brain.enter(act);
        }
        pet.brain.manual = !act.travels();
        pet.pose(&rig);
        for i in 0..frames {
            ensure!(!cancel.load(Ordering::Relaxed), "animation cancelled");
            if i > 0 {
                pet.step(&rig);
            }
            ensure!(pet.brain.act == act, "unexpected animation transition");
            camera.view.origin =
                Vec2::new(WIDTH as f32 / 2. - pet.brain.x * SCALE, BASE as f32) * scale as f32;
            let pixels = camera.frame(&pet.drawing)?;
            tiles.push(
                crop(&pixels, scale, &mut out).with_context(|| format!("{act:?} frame {i}"))?,
            );
        }
    }
    out.flush()?;
    Ok(tiles)
}

// Round the crop outwards to whole logical pixels so the anchor doesn't
// jitter and every buffer is divisible by its Wayland buffer scale.
fn crop(pixels: &[u8], scale: usize, out: &mut impl Write) -> Result<Tile> {
    let width = WIDTH * scale;
    let (mut left, mut top, mut right, mut bottom) = (width, HEIGHT * scale, 0, 0);
    for (y, row) in pixels.chunks_exact(width * 4).enumerate() {
        let (row, _) = row.as_chunks::<4>();
        if let Some(x) = row.iter().position(|p| p[3] != 0) {
            left = left.min(x);
            top = top.min(y);
            right = right.max(row.iter().rposition(|p| p[3] != 0).unwrap() + 1);
            bottom = y + 1;
        }
    }
    ensure!(
        bottom > top && top > 0 && left > 0 && right < width && bottom < HEIGHT * scale,
        "empty or clipped desktop frame"
    );
    let (x, y) = (left / scale, top / scale);
    let (w, h) = (right.div_ceil(scale) - x, bottom.div_ceil(scale) - y);
    for row in y * scale..(y + h) * scale {
        let start = (row * width + x * scale) * 4;
        let bytes = &pixels[start..start + w * scale * 4];
        #[cfg(target_endian = "little")]
        out.write_all(bytes)?;
        #[cfg(target_endian = "big")]
        for &[b, g, r, a] in bytes.as_chunks::<4>().0 {
            out.write_all(&[a, r, g, b])?;
        }
    }
    Ok(Tile {
        x: x as i32 - WIDTH as i32 / 2,
        y: y as i32 - BASE as i32,
        width: w as i32,
        height: h as i32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_keeps_subpixel_edges_and_the_same_anchor_at_every_scale() -> Result<()> {
        for scale in 2..=4 {
            let mut pixels = vec![0; WIDTH * HEIGHT * scale * scale * 4];
            let width = WIDTH * scale;
            let x = (WIDTH / 2 - 3) * scale + 1;
            let y = (BASE - 2) * scale + 1;
            for i in [y * width + x, (y + scale) * width + x + 4 * scale] {
                pixels[4 * i..4 * i + 4].fill(255);
            }
            let mut cropped = Vec::new();
            let tile = crop(&pixels, scale, &mut cropped)?;
            assert_eq!((tile.width, tile.height), (5, 2));
            assert_eq!(cropped.len(), 5 * 2 * 4 * scale * scale);
            assert_eq!(cropped.iter().filter(|&&c| c != 0).count(), 8);
            let root = Vec2::new(216., 58.);
            let normal = tile.destination(root, false, 1.);
            let mirrored = tile.destination(root, true, 1.);
            assert_eq!((normal.x, normal.y), (213, 56));
            assert_eq!((mirrored.x, mirrored.y), (214, 56));
        }
        Ok(())
    }

    #[test]
    fn validate_the_index_before_sharing_the_file_with_wayland() -> Result<()> {
        let mut file = tempfile::tempfile()?;
        let mut tiles = vec![
            Tile {
                x: 0,
                y: -1,
                width: 1,
                height: 1
            };
            count()
        ];
        file.write_all(bytemuck::bytes_of(&key(2)?))?;
        file.write_all(bytemuck::cast_slice(&tiles))?;
        let check = |f: &mut File, scale| -> Result<Strip> {
            f.rewind()?;
            read(f.try_clone()?, scale)
        };
        assert!(check(&mut file, 2).is_err(), "truncated pixel data");
        file.set_len(offset() as u64 + 16 * count() as u64)?;
        assert_eq!(check(&mut file, 2)?.tiles.len(), count());
        assert!(check(&mut file, 3).is_err(), "wrong resolution");
        tiles[0].x = i32::MAX;
        file.seek(SeekFrom::Start(size_of::<[u64; 5]>() as u64))?;
        file.write_all(bytemuck::cast_slice(&tiles))?;
        assert!(check(&mut file, 2).is_err(), "invalid crop");
        Ok(())
    }
}
