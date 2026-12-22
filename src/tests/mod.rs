#[cfg(target_os = "linux")]
mod ambient;
pub(super) mod capture;
mod following;
mod review;
mod tutorial;

use super::*;
use brain::{Action, Action::*, DT, Intent};
use glam::{Vec2, Vec3};
use std::{collections::BTreeMap, path::PathBuf, sync::OnceLock};

#[test]
fn surface_format_handles_mesa_listing_16_bit_unorm_first() {
    use wgpu::TextureFormat::*;

    let formats = [
        Bgra8UnormSrgb,
        Rgba8UnormSrgb,
        Rgba16Unorm,
        Rgb10a2Unorm,
        Bgra8Unorm,
        Rgba8Unorm,
        Rgba16Float,
    ];
    for transparent in [false, true] {
        assert_eq!(surface_format(&formats, transparent), Some(Bgra8Unorm));
        assert_eq!(
            surface_format(&[Rgba16Unorm, Rgba8Unorm], transparent),
            Some(Rgba8Unorm)
        );
        assert_eq!(surface_format(&[Rgba16Unorm], transparent), None);
    }
}

#[test]
fn surface_format_preserves_overlay_alpha() {
    use wgpu::TextureFormat::*;

    let formats = [Rgb10a2Unorm, Rgba16Float, Bgra8UnormSrgb];
    assert_eq!(surface_format(&formats, true), Some(Bgra8UnormSrgb));
    assert_eq!(surface_format(&formats[..2], true), Some(Rgba16Float));
    assert_eq!(surface_format(&[Rgb10a2Unorm], true), None);
    assert_eq!(surface_format(&[Rgb10a2Unorm], false), Some(Rgb10a2Unorm));
}

fn rig() -> &'static Rig {
    static R: OnceLock<Rig> = OnceLock::new();
    R.get_or_init(|| Rig::load().unwrap())
}
fn pet() -> Pet {
    Pet::new(rig(), 987654321, View::new(1024, 704, 1.).limits())
}
fn steps(p: &mut Pet, n: usize) {
    for _ in 0..n {
        p.step(rig());
    }
}
fn check(p: &Pet) {
    let (lo, hi) = p.drawing.bounds();
    let l = p.brain.limits;
    assert!(p.drawing.points.iter().all(|q| q.is_finite()));
    assert!(
        lo.y >= -1e-4 && hi.y <= l.y + 1e-4 && lo.x >= -l.x - 1e-4 && hi.x <= l.x + 1e-4,
        "{:?} {lo} {hi}",
        p.brain.act
    );
}
#[test]
fn imported_animation_drape_and_contacts() {
    let r = rig();
    let mut contacts = contact::Contacts::new(r);
    let mut pts = vec![Vec3::ZERO; r.skin.len()];
    let mut frames = 0;
    for name in [
        "StandUp", "SitDown", "Idle", "Sit", "Run", "Walk", "Wave", "Jump", "Brush.L", "Brush.R",
    ] {
        for f in 0..=(r.duration(name) * 24.).round() as usize {
            let pose = r.sample(name, f as f32 / 24.);
            assert!(pose.keys.iter().all(|k| k.is_finite()));
            let g = r.globals(&pose);
            r.deform(&pose, &g, &mut pts);
            let bad = contacts.conflicts(r, &pts);
            assert!(bad.is_empty(), "{name} {f} {bad:?}");
            let ids = r.parts[16].vertices.clone();
            let before = pts[ids.start].distance(pts[ids.end - 1]);
            r.bend_knees(&g, &mut pts);
            let after = pts[ids.start].distance(pts[ids.end - 1]);
            assert!((after - before).abs() < 1e-5);
            frames += 1;
        }
    }
    assert_eq!(frames, 482);
}
#[test]
fn leg_silhouette() {
    let r = rig();
    let pose = r.sample("Idle", 0.);
    let g = r.globals(&pose);
    let mut pts = vec![Vec3::ZERO; r.skin.len()];
    r.deform(&pose, &g, &mut pts);
    let bottom = |i: usize, pts: &[Vec3]| {
        pts[r.parts[i].vertices.clone()]
            .iter()
            .fold(f32::MAX, |v, p| v.min(p.y))
    };
    // The visible leg below the skirt was 79% of the original 29 cm.
    let visible = bottom(13, &pts) - bottom(16, &pts);
    assert!((visible - 0.229).abs() < 0.006, "{visible}");
    let seated = r.globals(&r.sample("Sit", 0.));
    for side in ["L", "R"] {
        let [hip, knee, foot] = ["Thigh", "Shin", "Foot"].map(|n| r.id(&format!("{n}.{side}")));
        for (a, b, delta) in [(hip, knee, 0.027), (knee, foot, 0.047)] {
            let length = |m: &[glam::Mat4]| m[a].w_axis.distance(m[b].w_axis);
            assert!((length(&seated) - length(&g) - delta * rig::BODY_SCALE).abs() < 1e-5);
        }
    }
    let boot = pts[r.parts[16].vertices.clone()].to_vec();
    r.bend_knees(&g, &mut pts);
    assert_eq!(&pts[r.parts[16].vertices.clone()], &boot);
}

#[test]
fn uniform_and_stockings_use_the_embedded_print() {
    let r = rig();
    let print = &r.images[1];
    let swatch = |i: usize| {
        let [u, v] = r.fabric[i].print_uv;
        assert!((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v));
        let [w, h] = print.size;
        let pixel = (v * h as f32) as usize * w as usize + (u * w as f32) as usize;
        &print.pixels[pixel * 4..pixel * 4 + 3]
    };
    for mat in [6, 7] {
        let mut panel = r.parts[rig::VEST]
            .vertices
            .clone()
            .filter(|&i| r.fabric[i].mat == mat)
            .peekable();
        assert!(panel.peek().is_some());
        assert!(panel.all(|i| swatch(i).iter().all(|&c| c > 245)));
    }
    for part in rig::LEGS {
        let ring = |height: f32| {
            let range = r.parts[part].vertices.clone();
            let error = |i: usize| (r.skin[i].stocking_height - height).abs();
            swatch(
                range
                    .min_by(|&a, &b| error(a).total_cmp(&error(b)))
                    .unwrap(),
            )
        };
        assert!(ring(0.27)[0] > 245);
        assert!(ring(0.232)[0] < 80 && ring(0.232)[1] > 180);
        assert!(ring(0.19)[0] > 120 && ring(0.19)[1] < 150);
    }
}

#[test]
fn body_proportions_follow_the_standing_and_seated_references() {
    let r = rig();
    for (act, ratio) in [(Stand, 0.67), (Rest, 0.47)] {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.view_angle = Some(0.);
        p.brain.enter(act);
        steps(&mut p, 16);
        let heights = |part: usize| {
            p.drawing.points[r.parts[part].vertices.clone()]
                .iter()
                .map(|v| v.y)
        };
        let crown = heights(rig::CAP).fold(f32::MIN, f32::max);
        let chin = heights(rig::FACE).fold(f32::MAX, f32::min);
        let sole = rig::BOOTS
            .into_iter()
            .flat_map(heights)
            .fold(f32::MAX, f32::min);
        let body = (chin - sole) / (crown - chin);
        assert!((body - ratio).abs() < 0.04, "{act:?}: {body}");
    }
}
#[test]
fn bent_legs_keep_a_soft_knee_curve() {
    let r = rig();
    let pose = r.looping("Run", 0.21);
    let mut g = r.globals(&pose);
    let mut pts = vec![Vec3::ZERO; r.skin.len()];
    r.deform(&pose, &g, &mut pts);
    r.bend_knees(&g, &mut pts);
    r.fit_capsules(&mut g);
    for (part, side) in rig::LEGS.into_iter().zip(["L", "R"]) {
        let [hip, knee, ankle] = ["Thigh", "Shin", "Foot"]
            .map(|name| g[r.id(&format!("{name}.{side}"))].w_axis.truncate());
        let axis = (ankle - hip).normalize();
        let bend = |v: Vec3| (v - hip).cross(axis).length();
        let ring = r.parts[part]
            .vertices
            .clone()
            .filter(|&i| (r.skin[i].stocking_height - 0.306).abs() < 0.009);
        let center = ring.clone().map(|i| pts[i]).sum::<Vec3>() / ring.count() as f32;
        assert!(
            bend(center) < bend(knee),
            "{side}: {} vs {}",
            bend(center),
            bend(knee)
        );
    }
}
#[test]
fn drawing_clock_and_coordinate_spaces() {
    let mut p = pet();
    let clock = p.drawing.points.clone();
    p.advance(rig(), DT * 0.5, DT * 0.5);
    assert_eq!(clock, p.drawing.points);
    p.advance(rig(), DT * 0.5, DT);
    assert_ne!(clock, p.drawing.points);
    for size in [[512, 400], [2048, 1408], [670, 935]] {
        let v = View::new(size[0], size[1], 1.);
        let q = Vec2::new(0.13, 0.6);
        assert!(v.world(v.screen(q)).distance(q) < 1e-5);
    }
}

#[test]
fn desktop_picking_matches_the_visible_pet_and_leaves_gaps_clear() -> Result<()> {
    let r = rig();
    let mut cam = capture::Camera::new(r, 960, 600, 1.)?;
    cam.view = desktop::view(960, 600, 1., 1.);
    let mut p = Pet::new(r, 12, cam.view.limits());
    p.brain.x = p.brain.edge() * 0.82;
    p.brain.view_angle = Some(0.);
    steps(&mut p, 8);
    let face = visible(&p, rig::FACE);
    let (lo, hi) = p.drawing.bounds();
    let gap = Vec2::new(lo.x + 0.06, hi.y - 0.06);
    for offset in [Vec2::ZERO, Vec2::new(-3., 1.)] {
        p.drawing.shift = offset;
        let pixels = cam.frame(&p.drawing)?;
        for (q, hit) in [
            (face + offset, true),
            (gap + offset, false),
            (lo - Vec2::X, false),
        ] {
            let pos = cam.view.screen(q);
            assert_eq!(desktop::on_pet(&p.drawing, r, cam.view.world(pos)), hit);
            let index = pos.y as usize * 960 + pos.x as usize;
            assert_eq!(pixels[index * 4 + 3], if hit { 255 } else { 0 });
        }
    }
    Ok(())
}

#[test]
fn desktop_size_tracks_dpi_and_zoom_while_the_floor_stays_put() {
    let normal = desktop::view(1440, 900, 1., 1.);
    let retina = desktop::view(2880, 1800, 2., 1.);
    let large = desktop::view(1440, 900, 1., 1.5);
    assert_eq!(normal.limits(), retina.limits());
    assert_eq!(normal.scale * 2., retina.scale);
    assert_eq!(normal.scale * 1.5, large.scale);
    assert_eq!(normal.origin, large.origin);
    assert_eq!(normal.origin.y, 897.);
}

fn grab_tie(p: &mut Pet) -> Vec2 {
    let start = visible(p, rig::TIE);
    p.moved(rig(), start, 0.);
    p.button(rig(), true, 0.);
    start
}
#[test]
fn drag_tracks_every_sample_but_publishes_twenty_drawings() {
    let r = rig();
    for hz in [60, 120, 144, 240] {
        let mut p = pet();
        let start = grab_tie(&mut p);
        let interval = 1. / hz as f32;
        for i in 1..=hz {
            let t = i as f32 * interval;
            let q = start + Vec2::new(0.11 + 0.8 * t, 0.55 + 0.3 * t);
            let grip = |p: &Pet| {
                p.brain
                    .hold
                    .unwrap()
                    .position(r, &p.physics_drawing().points)
                    .truncate()
                    + p.physics_drawing().shift
            };
            let displayed = p.drawing.screen_point(p.drawing.points[0].truncate());
            let frame = p.frame;
            assert!(p.moved(r, q, t));
            assert!(grip(&p).distance(q) < 2e-5);
            p.advance(r, interval, t);
            assert!(grip(&p).distance(q) < 2e-5);
            assert_eq!(p.frame, (i * crate::timing::FPS / hz) as u64);
            if p.frame == frame {
                assert_eq!(
                    displayed,
                    p.drawing.screen_point(p.drawing.points[0].truncate())
                );
            } else {
                let pin = p
                    .brain
                    .hold
                    .unwrap()
                    .position(r, &p.drawing.points)
                    .truncate();
                assert!(p.drawing.screen_point(pin).distance(q) < 2e-5);
            }
        }
        p.moved(r, Vec2::splat(10.), 1.01);
        check(&p);
    }
}
#[test]
fn hanging_tracks_each_cursor_sample_without_intermediate_redraws() {
    let mut p = pet();
    let q = Vec2::new(0., 1.43);
    p.moved(rig(), q, 0.);
    p.brain.enter(Hang);
    p.step(rig());
    let nudge = Vec2::new(0.01, 0.01);
    assert!(p.moved(rig(), q + nudge, 0.05));
    assert!(p.physics_drawing().shift.distance(nudge) < 2e-5);
    steps(&mut p, 5);
    assert_eq!(p.brain.act, Hang);
    let delta = Vec2::new(0.04, 0.03);
    assert!(p.moved(rig(), q + nudge + delta, 0.26));
    assert!(p.physics_drawing().shift.distance(delta) < 2e-5);
    assert_eq!(p.drawing.shift, Vec2::ZERO);
    assert_eq!(p.frame, 6);
}

fn playground(t: f32) -> Vec2 {
    let phase = t * std::f32::consts::TAU * 0.89;
    let x = 0.345 * phase.sin();
    Vec2::new(x, x * x * 0.51)
}

#[test]
fn a_gentle_swing_keeps_the_grip_until_rest_or_click() {
    for (hz, click) in [(60, false), (144, true)] {
        let r = rig();
        let mut p = pet();
        let base = Vec2::new(0., 1.72);
        p.moved(r, base, 0.);
        p.brain.enter(Hang);
        let mut extremes = [0.0_f32; 2];
        let mut late_calls = 0;
        for i in 1..=hz * 10 {
            let t = i as f32 / hz as f32;
            // Pointer events can be slower than the display.
            if hz == 60 || i % 2 == 0 {
                p.moved(r, base + playground(t), t);
            }
            let previous = p.voice.cue;
            p.advance(r, 1. / hz as f32, t);
            if t > 3.
                && p.voice.cue != previous
                && let Some(id) = p.voice.playing()
            {
                assert!(voice::TAKES[id].name.starts_with("swing_"));
                late_calls += 1;
            }
            assert_eq!(p.brain.act, Hang, "{hz} Hz at {t}s");
            assert_eq!(p.brain.spin.dizzy, 0.);
            assert!(!p.brain.spin.circling());
            assert!(p.brain.mood.irritation < 0.5);
            extremes[0] = extremes[0].min(p.brain.sway);
            extremes[1] = extremes[1].max(p.brain.sway);
        }
        assert!(extremes[0] < -0.16 && extremes[1] > 0.16, "{extremes:?}");
        assert!((1..=2).contains(&late_calls), "{hz} Hz, {late_calls} calls");
        if click {
            p.button(r, true, 10.01);
            assert_eq!(p.brain.act, Drop);
        } else {
            steps(&mut p, 60);
            assert_eq!(p.brain.act, Hang);
            steps(&mut p, 56);
            assert_ne!(p.brain.act, Hang);
        }
    }
}
#[test]
fn drag_and_release_inside_a_single_pose() -> Result<()> {
    let r = rig();
    let mut cam = capture::Camera::new(r, 640, 448, 1.)?;
    cam.view.scale = 170.;
    let mut p = Pet::new(r, 987654321, cam.view.limits());
    let start = grab_tie(&mut p);
    let centroid = |image: &[u8]| {
        let mut sum = Vec2::ZERO;
        let mut count = 0;
        for (i, rgba) in image.as_chunks::<4>().0.iter().enumerate() {
            if rgba[0] < 100 && rgba[1] < 100 && rgba[2] < 100 {
                sum += Vec2::new((i % 640) as f32, (i / 640) as f32);
                count += 1;
            }
        }
        sum / count as f32
    };
    let before = centroid(&cam.frame(&p.drawing)?);
    let delta = Vec2::new(48., -60.);
    let q = cam.view.world(cam.view.screen(start) + delta);
    assert!(p.moved(r, q, 0.006));
    assert_eq!(before, centroid(&cam.frame(&p.drawing)?));
    let after = centroid(&cam.frame(p.physics_drawing())?);
    assert!((after - before).distance(delta) < 0.25);
    let hit = p.physics_drawing().pick(r, q).unwrap();
    assert_eq!(hit.part, rig::TIE);
    assert!(hit.pos.truncate().distance(q) < 2e-5);
    p.button(r, false, 0.012);
    assert_eq!(p.frame, 0);
    assert_eq!(p.brain.act, Drop);
    assert!((p.brain.y - 60. / cam.view.scale).abs() < 2e-5);
    p.step(r);
    check(&p);
    Ok(())
}
fn wave(p: &mut Pet, goal: Vec2) {
    for (i, x) in [0., 0.25, -0.25, 0.25, -0.25, 0.25, 0.].iter().enumerate() {
        p.moved(rig(), goal + Vec2::X * *x, i as f32 * 0.11 + 1.);
        steps(p, 2);
    }
    assert!(p.brain.chase_active, "{:?}", p.brain.act);
}
#[test]
fn remote_pointer_shake_works_before_calibration_even_at_the_screen_edge() {
    for counts in [1., 10., 1000.] {
        for samples in [4, 10] {
            let mut p = pet();
            // The estimated position can stay clipped at the same pixel.
            // Only the raw device deltas contain every reversal.
            let target = Vec2::new(p.brain.edge(), 1.48);
            let mut t = 1.;
            for direction in [1., -1., 1., -1., 1., -1.] {
                for _ in 0..samples {
                    p.moved_remote(rig(), target, Vec2::X * direction * counts, t);
                    t += 0.12 / samples as f32;
                }
            }
            assert!(p.brain.chase_active, "{counts} counts, {samples} samples");
        }
    }
}

#[test]
fn estimated_motion_over_the_pet_cannot_pat_or_call_on_noise() {
    let mut p = pet();
    for i in 0..40 {
        let sign = if i % 2 == 0 { 1. } else { -1. };
        p.moved_remote(
            rig(),
            Vec2::new(0.56 + sign * 0.05, 1.48),
            Vec2::X * sign,
            1. + i as f32 * 0.06,
        );
        assert!(!p.brain.chase_active && !matches!(p.brain.act, Pat | Hold | Press));
    }
}

#[test]
fn remote_one_way_travel_does_not_call() {
    let mut p = pet();
    for i in 0..120 {
        p.moved_remote(
            rig(),
            Vec2::new(0.56, 1.48),
            Vec2::new(120., 3.),
            1. + i as f32 / 60.,
        );
    }
    assert!(!p.brain.chase_active);
}
#[test]
fn ordinary_pointer_activity_never_summons_the_pet() {
    // Keep attention high both inside the greeting radius and across the
    // stage. Neither proximity nor an idle decision is a shake gesture.
    for x in [0.62, 2.1] {
        for seed in 1..=16 {
            let mut b = brain::Brain::new(seed, View::new(1024, 704, 1.).limits());
            for i in 0..2400 {
                b.pointer_event(Vec2::new(x, 1.28), Vec2::ZERO);
                b.tick();
                assert!(
                    !b.chase_active && !matches!(b.act, Notice | Chase | Tiptoe | Leap | Hang),
                    "x={x}, seed={seed}, frame={i}, action={:?}",
                    b.act
                );
            }
        }
    }
}
#[test]
fn returning_after_a_cancelled_call_does_not_restart_the_chase() {
    for phase in [Notice, Rise, Leap] {
        let mut b = pet().brain;
        let goal = Vec2::new(0., 1.48);
        b.pointer_event(goal, Vec2::ZERO);
        b.respond(Intent::Call);
        for _ in 0..80 {
            if b.act == phase {
                break;
            }
            b.tick();
        }
        assert_eq!(b.act, phase);
        b.lost_pointer();
        b.pointer_event(goal, Vec2::ZERO);
        for _ in 0..100 {
            b.tick();
            assert!(
                !b.chase_active && !matches!(b.act, Chase | Tiptoe | Hang),
                "{phase:?} -> {:?}",
                b.act
            );
        }
    }
}
#[test]
fn summon_reach_and_drop() {
    let mut p = pet();
    wave(&mut p, Vec2::new(1.48, 1.52));
    for _ in 0..160 {
        if p.brain.act == Hang {
            break;
        }
        p.step(rig());
    }
    assert_eq!(p.brain.act, Hang);
    assert!(
        voice::TAKES[p.voice.playing().unwrap()]
            .name
            .starts_with("hang_")
    );
    steps(&mut p, 6);
    assert!(p.brain.y > 0.43);
    p.cancel();
    assert_eq!(p.brain.act, Drop);
    steps(&mut p, 28);
    assert_eq!(p.brain.y, 0.);
    check(&p);
}
#[test]
fn high_cursor_is_tiring() {
    let mut p = pet();
    wave(&mut p, Vec2::new(-1.87, 3.24));
    for _ in 0..230 {
        p.step(rig());
        if p.brain.act == Pant {
            break;
        }
    }
    assert_eq!(p.brain.act, Pant);
    assert_eq!(p.brain.efforts, 2);
    assert!(
        voice::TAKES[p.voice.playing().unwrap()]
            .name
            .starts_with("pant_")
    );
    p.moved(rig(), Vec2::new(-1.87, 1.24), 10.);
    for _ in 0..120 {
        p.step(rig());
        if p.brain.act == Hang {
            break;
        }
    }
    assert_eq!(p.brain.act, Hang);
}
fn visible(p: &Pet, id: usize) -> Vec2 {
    let r = rig();
    let pts = &p.drawing.points;
    let range = r.parts[id].vertices.clone();
    let mean = pts[range.clone()].iter().copied().sum::<Vec3>() / range.len() as f32;
    let mut sorted = range.step_by(25).map(|i| pts[i]).collect::<Vec<_>>();
    sorted.sort_by(|a, b| {
        a.distance_squared(mean)
            .total_cmp(&b.distance_squared(mean))
    });
    sorted
        .iter()
        .filter_map(|v| r.pick(pts, v.truncate()))
        .find(|h| h.part == id)
        .expect("visible part")
        .pos
        .truncate()
}
fn bang_tip(p: &Pet) -> Vec2 {
    let r = rig();
    let idx = r.parts[rig::BANG]
        .vertices
        .clone()
        .min_by(|&a, &b| {
            let d = |i: usize| {
                r.skin[i]
                    .bind
                    .distance_squared(Vec3::new(0.036, 1.086, 0.424))
            };
            d(a).total_cmp(&d(b))
        })
        .unwrap();
    let q = p.drawing.points[idx].truncate() + p.drawing.shift;
    assert!(p.drawing.pick(r, q).unwrap().on_fringe(r));
    q
}
#[test]
fn forelock_is_a_prank() {
    let mut p = pet();
    let r = rig();
    let q = bang_tip(&p);
    p.moved(r, q, 0.);
    p.button(r, true, 0.);
    p.moved(r, q + Vec2::new(0.08, 0.44), 0.26);
    assert_eq!(p.brain.act, Brush);
    steps(&mut p, 6);
    p.button(r, false, 0.3);
    assert_eq!(p.brain.act, Fix);
    steps(&mut p, 41);
    assert_eq!(p.brain.act, Stamp);
    steps(&mut p, 22);
    assert_eq!(p.brain.act, Sulk);
    p.brain.respond(Intent::Pat);
    let upset = p.brain.mood.irritation;
    assert_eq!(p.brain.act, Sulk);
    steps(&mut p, 13);
    assert_eq!(p.brain.act, Sulk);
    assert!(p.brain.mood.irritation < upset);
    steps(&mut p, 15);
    assert_eq!(p.brain.act, Rest);
    assert!(p.brain.yaw.abs() < 0.20);
    assert!(p.brain.mood.irritation < 0.2);
}
#[test]
fn distinct_gestures() {
    let r = rig();
    for down in [false, true] {
        let mut p = pet();
        p.moved(r, Vec2::new(-0.18, 1.02), 0.);
        if down {
            p.button(r, true, 0.);
        }
        for i in 1..=12 {
            p.moved(
                r,
                Vec2::new(
                    -0.18 + 0.03 * (if down { i.min(12 - i) } else { i }) as f32,
                    1.02,
                ),
                0.035 * i as f32,
            );
        }
        assert_eq!(p.brain.act, Pat);
    }
    let mut p = pet();
    let original = p.drawing.bounds().1.y;
    let q = visible(&p, rig::CAP);
    p.moved(r, q, 0.);
    p.button(r, true, 0.);
    p.moved(r, q - Vec2::Y * 0.25, 0.2);
    assert_eq!(p.brain.act, Press);
    steps(&mut p, 8);
    let compressed = p.drawing.bounds().1.y;
    println!("pressed from {original} to {compressed}");
    assert!(compressed < original * 0.955);
    p.button(r, false, 0.4);
    assert_eq!(p.brain.act, Delight);
    let mut p = pet();
    let q = visible(&p, rig::TIE);
    p.moved(r, q, 0.);
    p.button(r, true, 0.);
    let held = q + Vec2::new(0.8, 1.32);
    p.moved(r, held, 0.2);
    steps(&mut p, 8);
    assert_eq!(p.brain.act, Hold);
    assert!(
        p.brain
            .hold
            .unwrap()
            .position(r, &p.drawing.points)
            .truncate()
            .distance(held)
            < 0.001
    );
    p.button(r, false, 0.51);
    steps(&mut p, 36);
    check(&p);
}
#[test]
fn all_views() {
    let r = rig();
    let tabs: Vec<_> = r.parts[rig::WAIST_RIBBON]
        .vertices
        .clone()
        .filter(|&i| matches!(r.fabric[i].uv[0], 0. | 1.))
        .collect();
    for u in [0., 1.] {
        assert!(tabs.iter().any(|&i| r.fabric[i].uv[0] == u));
    }
    let mut p = pet();
    let mut bad = BTreeMap::new();
    for act in Action::ALL {
        p.brain.enter(act);
        p.brain.manual = true;
        for f in 0..=48 {
            p.brain.view_angle = Some(((f % 24) as f32 * 15.).to_radians());
            p.step(r);
            check(&p);
            // Allow for vertex spacing across the stitched seam, even under cuff pressure.
            let points = &p.drawing.points;
            let skirt = &points[r.parts[rig::SKIRT].vertices.clone()];
            for &i in &tabs {
                assert!(
                    skirt
                        .iter()
                        .any(|q| points[i].distance_squared(*q) < 0.009_f32.powi(2)),
                    "{act:?} frame {f}, loose ribbon tab at vertex {i}"
                );
            }
            for pair in &p.collisions {
                *bad.entry((format!("{act:?}"), *pair)).or_insert(0) += 1;
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
#[test]
fn spontaneous_play() {
    let mut p = pet();
    let mut bad = BTreeMap::new();
    let mut visited = vec![];
    let n = std::env::var("MIGU_TEST_STEPS")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(1100);
    for f in 0..n {
        if f % 419 == 100 {
            p.brain.pointer_event(Vec2::new(1.8, 1.32), Vec2::ZERO);
            p.brain.respond(Intent::Call);
        }
        if f % 711 == 320 {
            p.cancel();
        }
        p.step(rig());
        check(&p);
        if !visited.contains(&p.brain.act) {
            visited.push(p.brain.act);
        }
        for pair in &p.collisions {
            *bad.entry((format!("{:?}", p.brain.act), *pair))
                .or_insert(0) += 1;
        }
    }
    println!("{n} steps, visited {visited:?}");
    assert!(visited.len() >= 8);
    assert!(bad.is_empty(), "{bad:?}");
}
#[test]
fn rendered_face_and_back() {
    let r = rig();
    let mut p = pet();
    let mut cam = capture::Camera::new(r, 456, 416, 2.).unwrap();
    for degrees in (0..360).step_by(15) {
        p.brain.view_angle = Some((degrees as f32).to_radians());
        p.step(r);
        let img = cam.frame(&p.drawing).unwrap();
        assert!(
            img.as_chunks::<4>()
                .0
                .iter()
                .filter(|c| c[0] < 85 && c[1] > 160 && c[2] > 160)
                .count()
                > 2500
        );
        if degrees == 180 {
            assert!(r.pick(&p.drawing.points, Vec2::new(0., 0.67)).unwrap().part != rig::FACE);
        }
    }
}

// Regenerate QA media on the same GPU path as the app. Only invoked explicitly.

#[test]
fn cheek_locks_fan_out_below_the_stitching() {
    let r = rig();
    for i in rig::LOCKS {
        let front = |band: std::ops::Range<f32>| {
            r.skin[r.parts[i].vertices.clone()]
                .iter()
                .filter(|v| band.contains(&v.bind.y))
                .map(|v| v.bind.z)
                .fold(f32::NEG_INFINITY, f32::max)
        };
        assert!((front(1.30..1.32) - 0.2803).abs() < 0.001, "root moved");
        assert!((front(1.03..1.12) - 0.3527).abs() < 0.001, "cheek lock {i}");
    }
}

#[test]
fn soles_widen_when_seated() {
    let r = rig();
    let mut pose = r.rest.clone();
    let g = r.globals(&pose);
    let mut pts = vec![Vec3::ZERO; r.skin.len()];
    let mut widths = |seated| {
        pose.keys[5] = seated;
        r.deform(&pose, &g, &mut pts);
        rig::BOOTS.map(|boot| {
            let (lo, hi) = rig::bounds(&pts[r.parts[boot].vertices.clone()]);
            hi.x - lo.x
        })
    };
    let standing = widths(0.);
    let sitting = widths(1.);
    for (narrow, wide) in standing.into_iter().zip(sitting) {
        assert!(wide > narrow * 1.08, "{narrow} -> {wide}");
    }
}

#[test]
fn centre_folds_on_a_shared_row() {
    let r = rig();
    let bang = &r.parts[rig::BANG];
    let mut neighbours = BTreeMap::new();
    for tri in r.indices[bang.indices.clone()].as_chunks::<3>().0 {
        let heights = tri.map(|i| r.skin[i as usize].bind.y - rig::FOLD);
        let above = heights.iter().any(|&y| y > 0.);
        let below = heights.iter().any(|&y| y < 0.);
        assert!(!(above && below), "triangle spans the fold");
        for (&i, h) in tri.iter().zip(heights) {
            if h == 0. {
                let pair = neighbours.entry(i as usize).or_insert((false, false));
                pair.0 |= above;
                pair.1 |= below;
            }
        }
    }
    assert!(!neighbours.is_empty());
    assert!(neighbours.values().all(|&pair| pair == (true, true)));
    let tip = bang
        .vertices
        .clone()
        .min_by(|&i, &j| r.skin[i].bind.y.total_cmp(&r.skin[j].bind.y))
        .unwrap();
    let mut pose = r.rest.clone();
    let g = r.globals(&pose);
    let mut rest = vec![Vec3::ZERO; r.skin.len()];
    r.deform(&pose, &g, &mut rest);
    let mut points = rest.clone();
    for direction in [-1., 1.] {
        for i in 0..=20 {
            pose.brush(direction * i as f32 / 20.);
            r.deform(&pose, &g, &mut points);
            // The same head pose must keep the crown, wings and cheek locks fixed.
            for id in [rig::CAP, rig::LOCKS[0], rig::LOCKS[1]] {
                let range = r.parts[id].vertices.clone();
                assert_eq!(rest[range.clone()], points[range]);
            }
            for &k in neighbours.keys() {
                assert!((rest[k].y - points[k].y).abs() < 1e-5);
            }
        }
        let base = *neighbours.keys().next().unwrap();
        assert!(rest[tip].y < rest[base].y - 0.2);
        assert!(points[tip].y > points[base].y + 0.3);
        pose.brush(0.);
        r.deform(&pose, &g, &mut points);
        assert_eq!(rest, points);
    }
}

#[test]
fn lifted_edge_meets_the_forehead() {
    let r = rig();
    let mut cam = capture::Camera::new(r, 336, 336, 1.).unwrap();
    cam.view.scale = 316.;
    let mut crease = r.parts[rig::BANG]
        .vertices
        .clone()
        .filter(|&k| r.skin[k].bind.y == rig::FOLD)
        .collect::<Vec<_>>();
    crease.sort_by(|&i, &j| r.skin[i].bind.x.total_cmp(&r.skin[j].bind.x));
    for side in [-1., 1.] {
        let mut p = pet();
        p.brain.view_angle = Some(0.);
        for i in 0..=20 {
            p.brain.respond(Intent::Brush(side * i as f32 / 20.));
            steps(&mut p, 2);
            assert!(p.collisions.is_empty(), "{side} {i} {:?}", p.collisions);
        }
        let [a, b] = [crease[0], *crease.last().unwrap()].map(|i| p.drawing.points[i].truncate());
        let centre = (a + b) * 0.5;
        cam.view.origin = Vec2::new(
            168. - centre.x * cam.view.scale,
            168. + centre.y * cam.view.scale,
        );
        let data = cam.frame(&p.drawing).unwrap();
        let pixel = |q: Vec2| {
            let s = cam.view.screen(q).round().as_uvec2();
            let k = (s.y * 336 + s.x) as usize * 4;
            &data[k..k + 3]
        };
        // No extra contours where the folded cloth covers its own root.
        let tip = r.parts[rig::BANG]
            .vertices
            .clone()
            .min_by(|&i, &j| r.skin[i].bind.y.total_cmp(&r.skin[j].bind.y))
            .unwrap();
        for i in 1..9 {
            let q = centre.lerp(p.drawing.points[tip].truncate(), i as f32 / 10.);
            let c = pixel(q);
            assert!(c[0] < 100 && c[1] > 150, "{q} {c:?}");
        }
        // A single ink line joining the two wings, mint immediately above it
        // and the uncovered forehead immediately underneath it.
        for i in 1..10 {
            let q = a.lerp(b, i as f32 / 10.);
            let above = pixel(q + Vec2::Y * 0.036);
            let below = pixel(q - Vec2::Y * 0.036);
            assert!(above[0] < 100 && above[1] > 150, "{q} {above:?}");
            assert!(below[0] > 230 && below[1] > 200, "{q} {below:?}");
            assert!(pixel(q)[1] < 100, "{q} {:?}", pixel(q));
        }
    }
}

#[test]
fn shaking_is_independent_of_pointer_rate() {
    for rate in [30, 120, 240] {
        let mut p = pet();
        let r = rig();
        let hit = visible(&p, rig::TIE);
        p.moved(r, hit, 0.);
        p.button(r, true, 0.);
        let up = hit + Vec2::Y;
        p.moved(r, up, 0.16);
        for n in 0..rate {
            let t = n as f32 / rate as f32;
            let x = 0.33 * (t * std::f32::consts::TAU * 3.25).sin();
            p.moved(r, up + Vec2::X * x, 0.2 + t);
        }
        assert_eq!(p.brain.act, Hold);
        assert!(p.brain.mood.irritation > 0.8);
        p.button(r, false, 1.38);
        assert!(p.brain.hard_landing);
    }
}

#[test]
fn only_centre_starts_a_fold() {
    let r = rig();
    let nearest = |part: usize, q: Vec3| {
        r.parts[part]
            .vertices
            .clone()
            .min_by(|&a, &b| {
                r.skin[a]
                    .bind
                    .distance_squared(q)
                    .total_cmp(&r.skin[b].bind.distance_squared(q))
            })
            .unwrap()
    };
    for (part, anchor, folds) in [
        (rig::CAP, Vec3::new(-0.26, 1.245, 0.327), false),
        (rig::BANG, Vec3::new(0., 1.18, 0.42), false),
        (rig::BANG, Vec3::new(0.04, 1.252, 0.412), false),
        (rig::BANG, Vec3::new(0.034, 1.083, 0.42), true),
        (rig::CAP, Vec3::new(0.255, 1.261, 0.29), false),
    ] {
        let mut p = pet();
        p.brain.view_angle = Some(0.);
        steps(&mut p, 10);
        let q = p.drawing.points[nearest(part, anchor)].truncate();
        let hit = r.pick(&p.drawing.points, q).unwrap();
        assert_eq!(hit.part, part);
        assert_eq!(hit.on_fringe(r), folds);
        p.moved(r, q, 0.5);
        p.button(r, true, 0.5);
        p.moved(r, q + Vec2::Y * 0.45, 0.85);
        assert_eq!(p.brain.act, if folds { Brush } else { Hold });
        if folds {
            let initial = p.brain.fringe;
            p.moved(r, q + Vec2::new(-0.15 * initial, 0.45), 0.90);
            assert_eq!(p.brain.fringe, initial);
        }
    }
}

#[test]
fn squeezed_eyes_face_inward() {
    let mut p = pet();
    p.brain.enter(Fix);
    p.brain.manual = true;
    p.brain.view_angle = Some(0.);
    steps(&mut p, crate::timing::FPS);
    assert_eq!(p.drawing.face[0], 7.);
    let r = rig();
    let mut cam = capture::Camera::new(r, 432, 408, 1.).unwrap();
    cam.view.scale = 380. / rig::HEAD_SCALE;
    let face = &p.drawing.points[r.parts[rig::FACE].vertices.clone()];
    let c = face.iter().copied().sum::<Vec3>() / face.len() as f32;
    cam.view.origin = Vec2::new(216. - c.x * cam.view.scale, 250. + c.y * cam.view.scale);
    let data = cam.frame(&p.drawing).unwrap();
    if let Some(root) = std::env::var_os("MIGU_OUT") {
        std::fs::create_dir_all(&root).unwrap();
        capture::save(PathBuf::from(root).join("squeeze.png"), 432, 408, &data).unwrap();
    }
    // Compare the middle and outer rows of each eyelid in the rendered image.
    for sign in [-1, 1] {
        let mut tips = Vec::new();
        let mut ends = Vec::new();
        for y in 263_usize..308 {
            for d in 30..90 {
                let x = (216 + sign * d) as usize;
                let k = 4 * (y * 432 + x);
                if data[k] < 130 && data[k + 1] < 110 {
                    match y.abs_diff(285) {
                        0..=2 => tips.push(d),
                        9.. => ends.push(d),
                        _ => {}
                    }
                }
            }
        }
        let mean = |ds: &[i32]| ds.iter().sum::<i32>() as f32 / ds.len() as f32;
        assert!(mean(&tips) + 8. < mean(&ends), "lid {sign} points outward");
    }
}

#[test]
fn effects_follow_motion_without_repeating_on_redraw() {
    use foley::Sound::*;
    let track = |action, rate| {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.enter(action);
        let mut heard = vec![];
        let mut previous = foley::Cue::default();
        let mut saw_ink = false;
        for n in 1..=rate * 2 {
            let t = n as f32 / rate as f32;
            p.advance(rig(), 1. / rate as f32, t);
            let cue = p.effects.cue;
            if previous != cue
                && let Some(sound) = cue.sound()
            {
                heard.push((p.frame, sound));
            }
            previous = cue;
            saw_ink |= !p.drawing.sprites.is_empty();
        }
        (heard, saw_ink)
    };
    let held = track(Hold, 20);
    for hz in [60, 120, 144, 240] {
        assert_eq!(held, track(Hold, hz));
    }
    assert_eq!(held.0[0].1, Catch);
    assert_eq!(held.0.iter().filter(|v| v.1 == Kick).count(), 6);
    assert!(held.1);
    let (run, dust) = track(Run, 60);
    assert_eq!(
        run,
        vec![
            (7, Scurry),
            (14, Scurry),
            (20, Scurry),
            (27, Scurry),
            (34, Scurry),
            (40, Scurry)
        ]
    );
    assert!(dust);
    let (hop, _) = track(Hop, 60);
    assert_eq!(hop[..2], [(6, Boing), (19, Plop)]);
    assert_eq!(track(Trip, 20).0, vec![(1, Slip), (7, Tumble)]);
    assert_eq!(track(Bump, 20).0, vec![(1, Plop), (10, Plop)]);
    for action in [Rest, Stand, Watch] {
        assert_eq!(track(action, 20), (vec![], false));
    }
}

#[test]
fn effects_mix_with_the_voice_and_respect_the_controls() {
    use audio::{Mix, Player};
    let mut p = pet();
    p.brain.enter(Pat);
    p.brain.manual = true;
    steps(&mut p, 3);
    let mix = Mix::for_output(&p, false, false);
    assert!(mix.voice.take().is_some() && mix.effect.sound().is_some());
    let render = |command: Mix| {
        let mut player = Player::new(voice::RATE);
        let mut block = vec![0f32; 48000];
        player.render(&mut block, 1, command);
        block
    };
    let together = render(mix);
    let sound = render(Mix { volume: 0., ..mix });
    let voice = render(Mix { effects: 0., ..mix });
    assert!(together.iter().all(|v| v.abs() < 1.));
    let energy = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>();
    let residue: Vec<_> = together.iter().zip(&voice).map(|(a, b)| a - b).collect();
    assert!(energy(&voice) > 1. && energy(&residue) > 0.1);
    assert!(energy(&residue) < 0.75 * energy(&sound));
    assert_eq!(energy(&render(Mix::for_output(&p, true, false))), 0.);
    assert_eq!(energy(&render(Mix::for_output(&p, false, true))), 0.);
    assert_eq!(
        energy(&render(Mix::for_output(&p, false, false))),
        energy(&together)
    );
    let mut player = Player::new(voice::RATE);
    let mut block = [0.; 1024];
    let sfx = Mix { volume: 0., ..mix };
    player.render(&mut block, 1, sfx);
    player.render(&mut block, 1, Mix { pause: true, ..sfx });
    assert!(block[300..].iter().all(|&x| x == 0.));
    player.render(&mut block, 1, sfx);
    assert!(energy(&block) > 0.001);
}
#[test]
fn comic_toggle_only_changes_the_overlay() -> Result<()> {
    let mut p = pet();
    p.brain.manual = true;
    p.brain.enter(Pat);
    steps(&mut p, 8);
    let mut cam = capture::Camera::new(rig(), 512, 448, 1.44)?;
    let hearts = cam.frame(&p.drawing)?;
    let cue = p.effects.cue;
    p.drawing.comics = false;
    let plain = cam.frame(&p.drawing)?;
    assert!(hearts.iter().zip(&plain).filter(|(a, b)| a != b).count() > 500);
    assert_eq!(cue, p.effects.cue);
    p.drawing.comics = true;
    assert_eq!(hearts, cam.frame(&p.drawing)?);
    Ok(())
}

// Pick a visible surface point at a fraction of the bind-space panel height.
fn tail_point(p: &Pet, part: usize, depth: f32) -> Vec2 {
    let r = rig();
    let range = r.parts[part].vertices.clone();
    let mut count = 0;
    let mut pt = Vec2::ZERO;
    for i in range {
        if ((1.46 - r.skin[i].bind.y) / 1.01 - depth).abs() < 0.047 {
            pt += p.drawing.points[i].truncate();
            count += 1;
        }
    }
    pt /= count as f32;
    let hit = p.drawing.pick(r, pt).expect("expected a visible tail");
    assert_eq!(hit.part, part, "{pt}");
    pt
}
#[test]
fn a_light_tug_uses_the_slack_before_lifting() {
    let r = rig();
    for (part, sign, act) in [(5, 1., Rest), (6, -1., Stand)] {
        let mut p = pet();
        p.brain.enter(act);
        p.brain.view_angle = Some(0.);
        steps(&mut p, 14);
        let origin = tail_point(&p, part, 0.846);
        let hit = p.drawing.pick(r, origin).unwrap();
        let on_screen = |p: &Pet| hit.position(r, &p.physics_drawing().points).truncate();
        let target = origin + Vec2::new(sign * 0.13, 0.115);
        let start = p.brain.x;
        let initial = p.drawing.points.clone();
        p.moved(r, origin, 0.);
        p.button(r, true, 0.);
        assert!(p.moved(r, target, 0.008));
        assert_eq!(p.brain.tail_grip.unwrap().part, part);
        assert_eq!(p.frame, 14);
        assert_eq!(p.drawing.points, initial);
        let range = &r.parts[part].vertices;
        assert_eq!(
            p.physics_drawing().points[..range.start],
            initial[..range.start]
        );
        assert_eq!(
            p.physics_drawing().points[range.end..],
            initial[range.end..]
        );
        assert!(
            on_screen(&p).distance(target) < 0.065,
            "{act:?} live {} vs {target}",
            on_screen(&p)
        );
        let current = p.physics_drawing().points.clone();
        for i in 1..=6 {
            p.moved(r, target, 0.008 + i as f32 * 0.002);
        }
        assert_eq!(
            p.physics_drawing().points,
            current,
            "repeated events must not integrate physics"
        );
        steps(&mut p, 12);
        check(&p);
        assert_eq!(p.brain.act, act);
        assert_eq!(p.brain.x, start);
        assert_eq!(p.brain.y, 0.);
        assert!(p.brain.hold.is_none());
        assert_eq!(p.drawing.shift, Vec2::ZERO);
        let held = on_screen(&p);
        assert!(
            held.distance(target) < 0.065,
            "{act:?} held {held} vs {target}"
        );
        p.button(r, false, 0.51);
        assert!(p.brain.tail_grip.is_none());
        assert_eq!(on_screen(&p), held);
        p.step(r);
        assert!(on_screen(&p).distance(held) < 0.16);
        steps(&mut p, (0.80 * brain::FPS) as usize);
        assert_eq!(p.brain.act, act);
        assert_eq!(p.brain.x, start);
        assert_eq!(p.brain.y, 0.);
        assert!(
            on_screen(&p).distance(origin) < 0.14,
            "{act:?} after {} vs {origin}",
            on_screen(&p)
        );
    }
}

#[test]
fn middle_grip_leaves_the_tip_free_and_handles_cancel() {
    let r = rig();
    let mut p = pet();
    p.brain.view_angle = Some(0.);
    steps(&mut p, 14);
    let origin = tail_point(&p, 5, 0.56);
    let tip = p.drawing.pick(r, tail_point(&p, 5, 0.95)).unwrap();
    let grip = p.drawing.pick(r, origin).unwrap();
    p.moved(r, origin, 0.);
    p.button(r, true, 0.);
    p.moved(r, origin + Vec2::new(0.13, 0.14), 0.08);
    steps(&mut p, 10);
    let mid = grip.position(r, &p.drawing.points);
    let end = tip.position(r, &p.drawing.points);
    assert!(
        mid.y > origin.y + 0.08 && end.y < mid.y - 0.17,
        "{origin} {mid} {end}"
    );
    let mut c = contact::Contacts::new(r);
    for target in [
        Vec2::new(0.8, 2.),
        Vec2::new(3., 0.),
        Vec2::new(-1., 0.6),
        Vec2::new(0.35, -2.),
    ] {
        p.moved(r, target, p.brain.clock);
        for _ in 0..4 {
            p.step(r);
            check(&p);
            assert_eq!(p.brain.act, Hold);
            c.refresh(&p.drawing.points);
            assert!(c.tail_clear(r, &p.drawing.points, 5));
        }
    }
    p.cancel();
    assert!(p.brain.tail_grip.is_none() && p.brain.pointer.is_none());
    assert_eq!(p.brain.act, Drop);
    steps(&mut p, 24);
    check(&p);
}

#[test]
fn free_tips_lag_the_clasps_then_settle() {
    let r = rig();
    let mut p = pet();
    p.brain.manual = true;
    p.brain.view_angle = Some(0.);
    steps(&mut p, 20);
    let hit = p.drawing.pick(r, tail_point(&p, 6, 0.89)).unwrap();
    let start = hit.position(r, &p.drawing.points);
    let dx = 0.26;
    p.brain.x += dx;
    p.step(r);
    let behind = |p: &Pet| start.x + dx - hit.position(r, &p.drawing.points).x;
    assert!(behind(&p) > 0.1, "initial lag {}", behind(&p));
    steps(&mut p, 31);
    assert!(behind(&p).abs() < 0.075, "settled lag {}", behind(&p));
}

#[test]
fn sweeping_a_tail_across_the_face_stays_inside_the_window() {
    let r = rig();
    let mut c = contact::Contacts::new(r);
    let mut visible = 0;
    for i in 0..8 {
        let mut p = pet();
        p.brain.view_angle = Some(std::f32::consts::TAU * i as f32 / 8.);
        p.brain.enter(if i % 2 == 0 { Stand } else { Rest });
        steps(&mut p, 12);
        // Look for a visible tuft in the same final geometry the window picks.
        let grab = (0..200).find_map(|j| {
            let q = Vec2::new(-1. + (j % 20) as f32 * 0.11, 0.29 + (j / 20) as f32 * 0.08);
            p.drawing
                .pick(r, q)
                .filter(|h| rig::TAILS.contains(&h.part))
                .map(|h| (q, h.part))
        });
        let Some((q, part)) = grab else { continue };
        visible += 1;
        p.moved(r, q, 0.);
        p.button(r, true, 0.);
        for j in 0..96 {
            let angle = j as f32 * 0.159;
            let t = (j + 1) as f32 / 72.;
            let target = Vec2::new(1.75 * angle.cos(), 0.93 + 0.90 * (angle * 1.19).sin());
            p.moved(r, target, t);
            p.advance(r, 1. / 72., t);
            assert_eq!(p.brain.hold.unwrap().part, part);
            check(&p);
            c.refresh(&p.drawing.points);
            assert!(
                c.tail_clear(r, &p.drawing.points, part),
                "view {i}, sample {j}, part {part}"
            );
        }
    }
    assert_eq!(visible, 8);
}

fn grip_point(p: &Pet, part: usize, side: f32) -> Vec2 {
    let r = rig();
    if rig::TAILS.contains(&part) {
        return tail_point(p, part, 0.87);
    }
    if part != rig::SKIN {
        return visible(p, part);
    }
    let range = r.parts[part].vertices.clone();
    let mut candidates = range
        .filter(|&i| r.skin[i].bind.x * side > 0.16)
        .map(|i| p.drawing.points[i].truncate())
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.y.total_cmp(&b.y));
    candidates
        .into_iter()
        .find(|&q| p.drawing.pick(r, q).is_some_and(|h| h.part == part))
        .expect("visible hand")
}

#[test]
fn both_sides_hang_from_the_selected_material_point() {
    let r = rig();
    for (part, side) in [
        (19, 1.),
        (20, -1.),
        (18, 1.),
        (18, -1.),
        (14, 1.),
        (15, -1.),
        (16, 1.),
        (17, -1.),
        (5, 1.),
        (6, -1.),
        (3, 1.),
        (4, -1.),
        (1, 1.),
        (0, -1.),
        (2, 1.),
    ] {
        let mut p = pet();
        p.brain.enter(Stand);
        p.brain.view_angle = Some(0.);
        steps(&mut p, 14);
        let q = grip_point(&p, part, side);
        let target = Vec2::new(q.x + 0.33, 2.51);
        p.moved(r, q, 0.);
        p.button(r, true, 0.);
        p.moved(r, q + Vec2::new(0.34, 0.02), 0.085);
        p.moved(r, target, 0.24);
        for _ in 0..21 {
            p.step(r);
            check(&p);
            assert!(
                p.collisions.is_empty(),
                "pickup part {part} {:?}",
                p.collisions
            );
        }
        let hit = p.brain.hold.expect("held");
        assert_eq!(hit.part, part);
        let at = hit.position(r, &p.drawing.points).truncate();
        assert!(at.distance(target) < 0.0001, "{part} {at} {target}");
        assert!(p.brain.y > 0.1, "{part}");
        let center = |id: usize| {
            let range = r.parts[id].vertices.clone();
            let n = range.len();
            p.drawing.points[range].iter().copied().sum::<Vec3>() / n as f32
        };
        let top = center(rig::CAP);
        let bottom = (center(16) + center(17)) * 0.5;

        if rig::BOOTS.contains(&part) || rig::LEGS.contains(&part) {
            assert!(top.y < bottom.y - 0.5);
        }
        if rig::SLEEVES.contains(&part) || part == rig::SKIN {
            assert!((bottom.x - top.x) * side > 0.55);
        }
        if rig::TAILS.contains(&part) {
            assert!((bottom.x - top.x) * side > 0.28);
        }
        let delta = Vec2::new(-0.03, 0.05);
        p.moved(r, target + delta, 1.2);
        assert!(
            (hit.position(r, &p.physics_drawing().points).truncate() + p.physics_drawing().shift)
                .distance(target + delta)
                < 0.0001
        );
        p.button(r, false, 1.6);
        assert_eq!(p.brain.act, Drop);
        for _ in 0..32 {
            p.step(r);
            check(&p);
        }
    }
}

#[test]
fn spinning_with_coalesced_mouse_events_preserves_direction_and_speed() {
    use std::f32::consts::TAU;
    for (render, pointer) in [(60, 60), (120, 60), (144, 90), (120, 120), (240, 120)] {
        let mut spin = crate::suspension::Spin::default();
        let mut angle = 0.;
        for i in 0..=2 * render {
            let sample = i * pointer / render;
            let q = Vec2::from_angle(TAU * 2. * sample as f32 / pointer as f32) * 0.39;
            let a = spin.angle;
            spin.advance(
                Some(q),
                Vec2::from_angle(a).rotate(Vec2::Y) * 0.28,
                1. / render as f32,
                false,
            );
            if i > render {
                angle += brain::wrap(spin.angle - a);
            }
        }
        assert!(
            (angle / TAU - 2.).abs() < 0.30,
            "{render}/{pointer}: {} revolutions",
            angle / TAU
        );
    }
}

#[test]
fn spinning_requires_curvature_in_both_grip_modes() {
    let r = rig();
    for (mode, sign, rate) in [
        (Hang, -1., 60),
        (Hold, 1., 120),
        (Hang, 1., 144),
        (Hold, -1., 240),
    ] {
        let mut p = pet();
        let center = Vec2::new(0., 1.92);
        let start = center + Vec2::X * 0.40;
        if mode == Hang {
            p.moved(r, start, 0.);
            p.brain.enter(Hang);
        } else {
            grab_tie(&mut p);
            p.moved(r, start, 0.001);
        }
        steps(&mut p, 10);
        let mut angle = 0.;
        let mut peak = 0f32;
        for i in 1..=rate * 3 / 2 {
            let t = i as f32 / rate as f32;
            let q = center + Vec2::from_angle(sign * std::f32::consts::TAU * 2. * t) * 0.4;
            let old = p.brain.spin.angle;
            p.moved(r, q, t);
            p.advance(r, 1. / rate as f32, t);
            angle += brain::wrap(p.brain.spin.angle - old);
            peak = peak.max(p.brain.spin.angular_velocity().abs());
            assert_eq!(p.brain.act, mode);
            if i <= rate {
                assert!(!p.brain.dizzy(), "{mode:?} at {rate} Hz, t={t}");
            }
            check(&p);
        }
        assert!(peak > 6. && angle * sign > 8., "angle={angle}, peak={peak}");
        assert_eq!(
            p.drawing.face[0], 8.,
            "{mode:?} at {rate} Hz, angle={angle}"
        );
        p.button(r, mode == Hang, 1.5);
        assert_eq!(p.brain.act, Drop);
        if mode == Hold {
            // Releasing a moving grip throws her at the tangent of the last turn.
            assert!(p.brain.hard_landing);
        }
        let mut landed = false;
        let mut tears = false;
        for _ in 0..68 {
            p.step(r);
            landed |= p.brain.act == Land;
            if p.brain.act == Cry {
                assert!(landed && p.brain.seated);
                let (lo, hi) = p.drawing.bounds();
                assert!(lo.y < 0.02 && hi.y < 1.50, "cry pose: {lo} {hi}");
                tears |= p.drawing.face[0] == 9. && p.drawing.face[3] > 0.8;
            }
        }
        assert!(tears, "{mode:?} at {rate} Hz");
        assert_eq!(p.brain.spin.dizzy, 0.);
        assert!(p.brain.spin.angle.abs() < 0.01);
    }
    let mut spin = crate::suspension::Spin::default();
    for i in 0..72 {
        spin.advance(
            Some(Vec2::X * (i as f32 * 0.53).cos() * 0.51),
            Vec2::Y * 0.34,
            DT,
            false,
        );
        assert_eq!(spin.angle, 0.);
        assert_eq!(spin.dizzy, 0.);
    }
}

#[test]
fn a_short_one_way_drag_never_becomes_a_pat_or_poke() {
    let r = rig();
    for pause in [false, true] {
        let mut p = pet();
        let start = Vec2::new(-0.18, 1.02);
        let target = start + Vec2::X * 0.18;
        let hit = p.drawing.pick(r, start).unwrap();
        p.moved(r, start, 0.);
        p.button(r, true, 0.);
        for i in 1..=6 {
            let t = i as f32 * 0.035;
            p.moved(r, start.lerp(target, i as f32 / 6.), t);
            p.advance(r, 0.035, t);
        }
        if pause {
            p.advance(r, 0.16, 0.37);
            assert_eq!(p.brain.act, Hold);
        }
        p.button(r, false, if pause { 0.38 } else { 0.22 });
        assert_eq!(p.brain.act, Drop);
        let actual = p
            .physics_drawing()
            .screen_point(hit.position(r, &p.physics_drawing().points).truncate());
        // A seated doll can settle against the ground by a few millimetres.
        assert!((actual.x - target.x).abs() < 0.0001);
        assert!(
            (actual.y - target.y).abs() < 0.025,
            "{pause} {actual} {target}"
        );
    }
}

#[test]
fn high_reach_alternates_and_the_loaded_arm_switches_sides() {
    let r = rig();
    let mut b = pet().brain;
    let mut animator = acting::Animator::default();
    let mut measure = |b: &brain::Brain| {
        let pose = animator.act(r, b, 0.).pose;
        let g = r.globals(&pose);
        ["L", "R"].map(|suffix| {
            let pos = |bone| g[r.id(&format!("{bone}.{suffix}"))].w_axis.truncate();
            let shoulder = pos("UpperArm");
            let elbow = pos("Forearm");
            let wrist = pos("Hand");
            let length = shoulder.distance(elbow) + elbow.distance(wrist);
            (
                wrist.y,
                wrist.y - shoulder.y,
                shoulder.distance(wrist) / length,
            )
        })
    };
    b.enter(Tiptoe);
    b.t = 0.4;
    for i in [1, 3] {
        b.clock = i as f32 / (4. * 2.8);
        let arms = measure(&b);
        let lead = usize::from(i == 1);
        assert!(
            arms.iter().all(|arm| arm.1 > 0.15 && arm.2 > 0.96),
            "{arms:?}"
        );
        assert!(arms[lead].0 > arms[1 - lead].0 + 0.060, "{arms:?}");
    }
    b.enter(Hang);
    b.t = 0.6;
    for dir in [-1., 1.] {
        for (sway, yaw) in [(0.58, 0.28), (0., 1.30)] {
            b.sway = dir * sway;
            b.yaw = dir * yaw;
            let arms = measure(&b);
            let loaded = usize::from(dir > 0.);
            assert!(
                arms[loaded].2 > 0.98 && arms[1 - loaded].2 < 0.95,
                "{arms:?}"
            );
            assert!(arms[loaded].0 > arms[1 - loaded].0, "{arms:?}");
        }
    }
}
#[test]
fn moving_and_spinning_have_no_continuous_sound_channel() {
    let mut p = pet();
    let mut player = audio::Player::new(voice::RATE);
    let mut samples = [0.0; crate::timing::AUDIO_FRAME];
    for i in 0..160 {
        let phase = i as f32 * 0.125;
        p.brain.spin.advance(
            Some(Vec2::from_angle(phase) * 0.51),
            Vec2::Y * 0.3,
            physics::H,
            false,
        );
        player.render(&mut samples, 1, audio::Mix::from_pet(&p));
        assert!(samples.iter().all(|&v| v == 0.));
    }
    assert!(p.brain.spin.dizzy > 0.);
}

#[test]
fn reach_stays_clear_at_each_phase_of_the_wrist_wave() {
    let r = rig();
    let mut failures = vec![];
    for k in 0..16 {
        let mut p = pet();
        p.brain.enter(Stand);
        steps(&mut p, 8);
        let sign = if k % 2 == 0 { 1. } else { -1. };
        p.brain.clock += k as f32 / (16. * 2.8);
        p.brain.yaw = 1.28 * sign;
        p.brain.look.x = 0.43 * sign;
        p.brain.chase_active = true;
        p.brain.enter(Tiptoe);
        let target = Vec2::new(0.156 * sign, 2.64);
        p.moved(r, target, 0.);
        for i in 0..34 {
            p.step(r);
            if !p.collisions.is_empty() {
                failures.push((k, i, p.brain.act, p.collisions.clone()));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn blinking_keeps_both_cheeks_and_the_mouth_still() -> Result<()> {
    let r = rig();
    let mut p = pet();
    p.brain.enter(Stand);
    p.brain.view_angle = Some(0.);
    steps(&mut p, 18);
    let mut cam = capture::Camera::new(r, 512, 448, 1.)?;
    cam.view.scale = 416. / rig::HEAD_SCALE;
    let pts = &p.drawing.points[r.parts[rig::FACE].vertices.clone()];
    let center = pts.iter().copied().sum::<Vec3>() / pts.len() as f32;
    cam.view.origin =
        Vec2::new(256., 210.) - center.truncate() * Vec2::new(1., -1.) * cam.view.scale;
    let mut before = vec![];
    for (n, w) in [0., 0.45, 1.].into_iter().enumerate() {
        let mut p = pet();
        p.brain.enter(Stand);
        p.brain.view_angle = Some(0.);
        steps(&mut p, 18);
        p.brain.blink = w;
        p.pose(r);
        let pixels = cam.frame(&p.drawing)?;
        if let Some(root) = std::env::var_os("MIGU_OUT") {
            std::fs::create_dir_all(&root)?;
            capture::save(
                PathBuf::from(root).join(format!("blink{n}.png")),
                512,
                448,
                &pixels,
            )?;
        }
        if n == 0 {
            before = pixels;
            continue;
        }
        let mut changed = 0;
        for y in 130..344 {
            for x in 110..402 {
                let i = 4 * (y * 512 + x);
                if before[i..i + 3] != pixels[i..i + 3] {
                    let off = (x as i32 - 256).abs();
                    // At half closure the middle rows of both eyes, even
                    // the curved outside edges, retain their open pixels.
                    if n == 1 {
                        assert!(!(256..277).contains(&y), "rescaled at {x} {y}");
                    }
                    assert!(
                        (33..=102).contains(&off) && (216..316).contains(&y),
                        "lid {w} affected {x} {y}"
                    );
                    changed += 1;
                }
            }
        }
        assert!(changed > 700);
    }
    Ok(())
}

#[test]
fn angry_mouth_closes_to_a_chevron_and_opens_to_a_triangle() -> Result<()> {
    let r = rig();
    let mut p = pet();
    p.brain.enter(Stand);
    p.brain.view_angle = Some(0.);
    steps(&mut p, 18);
    let mut cam = capture::Camera::new(r, 320, 216, 1.)?;
    let scale = 840. / rig::HEAD_SCALE;
    cam.view.scale = scale;
    let face = &p.drawing.points[r.parts[rig::FACE].vertices.clone()];
    let center = face.iter().copied().sum::<Vec3>() / face.len() as f32;
    cam.view.origin = Vec2::new(160. - center.x * scale, -92. + center.y * scale);
    for (i, speech) in [0., 0.3, 0.65, 1.].into_iter().enumerate() {
        p.pose(r);
        p.drawing.face[0] = 3.;
        p.drawing.speech = speech;
        let pixels = cam.frame(&p.drawing)?;
        if let Some(root) = std::env::var_os("MIGU_OUT") {
            std::fs::create_dir_all(&root)?;
            capture::save(
                PathBuf::from(root).join(format!("mouth{i}.png")),
                320,
                216,
                &pixels,
            )?;
        }
        // Look for a continuous horizontal stroke and a light pink interior.
        // Two thickened diagonal strokes alone must not pass this check.
        let rgba = pixels.as_chunks::<4>().0;
        let ink = |&[r, g, b, _]: &[u8; 4]| r > 190 && g < 150 && b > 110;
        let base = rgba
            .as_chunks::<320>()
            .0
            .iter()
            .any(|row| row.windows(30).any(|w| w.iter().all(ink)));
        let fill = rgba
            .iter()
            .any(|&[r, g, b, _]| r > 245 && (170..190).contains(&g) && (180..200).contains(&b));
        assert_eq!((base, fill), (speech > 0., speech > 0.), "voice {speech}");
    }
    Ok(())
}

#[test]
fn both_dizzy_eyes_share_the_same_rotation_on_every_cel() -> Result<()> {
    let r = rig();
    let mut p = pet();
    p.brain.enter(Stand);
    p.brain.manual = true;
    p.brain.spin.dizzy = 2.35;
    let mut cam = capture::Camera::new(r, 240, 80, 1.)?;
    // Compare the shader output on the unfolded face print, so the
    // curvature of the cheeks cannot hide a mirror or phase mismatch.
    let mut d = render::Drawing::new(r);
    cam.view.scale = 112. / (2. * 0.160);
    cam.view.origin = Vec2::new(120., 40.);
    for i in r.parts[rig::FACE].vertices.clone() {
        let [u, v] = r.fabric[i].uv;
        d.points[i] = Vec3::new(u - 0.5, 0.632 - v, 0.);
    }
    let mut first = Vec::new();
    for i in 0..acting::DIZZY_FRAMES {
        p.step(r);
        d.face = p.drawing.face;
        assert_eq!(d.face[0], 8.);
        d.finish_pose(Vec2::splat(-0.6), Vec2::splat(0.6));
        let pixels = cam.frame(&d)?;
        let mut mismatch = 0;
        let mut mask = vec![];
        for y in 8..72 {
            for x in 32..96 {
                let j = (y * 240 + x) * 4;
                let left = pixels[j] < 144;
                let right = pixels[j + 112 * 4] < 144;
                mismatch += usize::from(left != right);
                mask.push(left);
            }
        }
        let ink = mask.iter().filter(|&&v| v).count();
        assert!(
            ink > 650 && mismatch * 20 < ink,
            "cel {i}, ink {ink}, mismatched {mismatch}"
        );
        if i == 0 {
            first = mask;
        } else if i == acting::DIZZY_FRAMES / 2 {
            assert!(first.iter().zip(&mask).filter(|(a, b)| a != b).count() > 220);
        }
    }
    Ok(())
}

#[test]
fn wave_tracks_a_stationary_master_and_follows_changes_in_height() {
    let r = rig();
    for s in [-1., 1.] {
        let mut p = pet();
        p.brain.enter(Stand);
        p.brain.pointer_event(Vec2::new(1.65 * s, 2.), Vec2::ZERO);
        // Wait beyond the ordinary attention timeout, then greet the same pointer.
        p.brain.manual = true;
        p.brain.clock += 8.;
        p.brain.enter(Wave);
        let hand = p.brain.side;
        let mut animator = acting::Animator::default();
        for (side, y) in [(s, 2.), (-s, 0.13)] {
            if side != s {
                p.brain.pointer_event(Vec2::new(1.65 * side, y), Vec2::ZERO);
            }
            for _ in 0..22 {
                p.step(r);
                assert!(
                    p.collisions.is_empty(),
                    "t={} look={} hand={hand} {:?}",
                    p.brain.t,
                    p.brain.look,
                    p.collisions
                );
                assert_eq!(p.brain.side, hand);
            }
            assert!(p.brain.yaw * side > 0.48);
            let a = animator.act(r, &p.brain, 0.);
            let head = r.globals(&a.pose)[r.id("Head")];
            let dir = a.rotation(p.brain.yaw) * head.transform_vector3(Vec3::Z).normalize();
            assert!(
                dir.x * side > 0.52 && dir.y * (y - 1.08) > 0.055,
                "{side} {y} {dir}"
            );
        }
    }
}

#[test]
fn straight_shakes_do_not_trigger_orbits_even_at_high_speed() {
    for rate in [24, 60, 120, 240] {
        let mut spin = crate::suspension::Spin::default();
        for i in 0..rate * 3 {
            let t = i as f32 / rate as f32;
            let phase = t * 3.5 * std::f32::consts::TAU;
            let q = Vec2::new(0.56 * phase.sin(), 1.8 + 0.04 * (phase * 2.).cos());
            spin.advance(Some(q), Vec2::Y * 0.4, 1. / rate as f32, false);
            assert_eq!(spin.dizzy, 0., "{rate} at {t}");
        }
    }
}

#[test]
fn secondary_motion_continues_between_drawings_and_stops_on_pause() {
    use physics::H;
    let r = rig();
    let mut p = pet();
    grab_tie(&mut p);
    let q = Vec2::new(0., 1.74);
    p.moved(r, q, 0.1);
    steps(&mut p, 18);
    assert_eq!(p.brain.act, Hold);
    let distance = |p: &Pet| {
        let head = p.physics_drawing().points[r.parts[rig::CAP].vertices.start].truncate();
        p.physics_drawing().tips.map(|tip| tip.edge.distance(head))
    };
    let cel = p.frame;
    let face = p.physics_drawing().face;
    let before = distance(&p);
    let frozen = p.drawing.points.clone();
    for i in 1..physics::SUBSTEPS {
        let t = 1. + i as f32 * H;
        p.moved(r, q + Vec2::X * 0.065 * i as f32, t);
        p.advance(r, H, t);
        assert_eq!(p.frame, cel);
        assert_eq!(p.physics_drawing().face, face);
        assert!(p.collisions.is_empty());
        assert_eq!(p.drawing.points, frozen);
        let tips = p.physics_drawing().tips;
        p.advance(r, 0., t);
        assert_eq!(tips, p.physics_drawing().tips);
    }
    // Translating or rolling a single rigid pose cannot change these lengths.
    let after = distance(&p);
    assert!(
        before
            .into_iter()
            .zip(after)
            .any(|(a, b)| (a - b).abs() > 0.004),
        "{before:?} {after:?}"
    );
    p.button(r, false, 1.05);
    assert_eq!(p.brain.act, Drop);
    p.advance(r, H, 1.05);
    let frame = p.frame;
    let cap = r.parts[rig::CAP].vertices.start;
    let y = p.physics_drawing().points[cap].y;
    p.advance(r, H, 1.05 + H);
    assert_eq!(frame, p.frame);
    assert!((p.physics_drawing().points[cap].y - y).abs() > 1e-6);
    let top = p.brain.y;
    p.brain.move_pin(Vec2::ZERO, H);
    let mid = p.brain.y;
    p.brain.move_pin(Vec2::ZERO, H);
    assert!((top - 2. * mid + p.brain.y + physics::GRAVITY * H * H).abs() < 1e-6);
}

#[test]
fn gravity_changes_the_speed_of_a_turn_and_release_preserves_momentum() {
    use physics::H;
    let mut spin = crate::suspension::Spin::default();
    for i in 0..55 {
        let q = Vec2::from_angle(i as f32 * 0.1) * 0.44;
        spin.advance(Some(q), Vec2::Y * 0.45, H, false);
    }
    let v = spin.angular_velocity();
    assert!(v > 6.);
    let q = Vec2::from_angle(54. * 0.1) * 0.44;
    spin.advance(Some(q), Vec2::X * 0.45, H, false);
    assert!(spin.angular_velocity() > v);
    spin.advance(Some(q), Vec2::NEG_X * 0.45, H, false);
    assert!((spin.angular_velocity() - v).abs() < 0.001);
    let a = spin.angle;
    spin.advance(None, Vec2::ZERO, H, true);
    assert!(spin.angular_velocity() > v * 0.96 && spin.angular_velocity() < v);
    assert!(brain::wrap(spin.angle - a) > v * 0.95 * H);
}

#[test]
fn skirt_keeps_its_original_widths_and_thin_trim_above_the_boot_cuffs() -> Result<()> {
    let r = rig();
    let mut cam = capture::Camera::new(r, 384, 256, 1.)?;
    cam.view.scale = 490.;
    cam.view.origin = Vec2::new(192., 240.);
    let mut widths = [0.; 2];
    let mut trim = [0i32; 2];
    for (i, act) in [Stand, Rest].into_iter().enumerate() {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.view_angle = Some(0.);
        p.brain.enter(act);
        steps(&mut p, 34);
        let skirt = &p.drawing.points[r.parts[rig::SKIRT].vertices.clone()];
        let xs = || skirt.iter().map(|q| q.x);
        widths[i] = xs().fold(f32::MIN, f32::max) - xs().fold(f32::MAX, f32::min);
        let pixels = cam.frame(&p.drawing)?;
        let rgb = |x, y| {
            let q = cam.view.screen(Vec2::new(x, y)).round().as_uvec2();
            let k = 4 * (q.x + q.y * 384) as usize;
            [pixels[k], pixels[k + 1], pixels[k + 2]]
        };
        // Measure in screen pixels at identical zoom, away from the tie and boots.
        let heights = if act == Stand {
            0.20..0.26
        } else {
            0.094..0.159
        };
        trim[i] = (0..240)
            .filter(|&px| {
                let y = px as f32 / cam.view.scale;
                let [r, g, b] = rgb(0., y);
                heights.contains(&y) && r < 110 && g > 155 && b > 150
            })
            .count() as i32;
        if act == Stand {
            for x in [-0.09, 0.09] {
                let [r, g, b] = rgb(x, 0.188);
                assert!(r > 245 && g > 225 && b < 245, "thigh {r} {g} {b}");
                let [r, g, b] = rgb(x, 0.10);
                assert!(r < 165 && g < 165 && b > r, "boot {r} {g} {b}");
            }
        } else {
            assert_eq!(rgb(0., 0.083), [64, 66, 83], "lining");
        }
    }
    // Front-view widths measured on the original standing and sitting poses.
    for (width, original) in widths.into_iter().zip([0.4235, 0.6416]) {
        assert!((width - original).abs() < 0.003, "widths {widths:?}");
    }
    assert!(
        trim.iter().all(|n| (2..=6).contains(n)) && (trim[0] - trim[1]).abs() <= 2,
        "trim {trim:?}"
    );
    Ok(())
}

#[test]
fn hanging_hem_has_one_continuous_lining() -> Result<()> {
    let r = rig();
    let mut p = pet();
    p.brain.manual = true;
    p.brain.view_angle = Some(0.);
    p.brain.enter(Hang);
    steps(&mut p, 16);
    p.drawing.comics = false;

    let skirt = &p.drawing.points[r.parts[rig::SKIRT].vertices.clone()];
    let lo = skirt.iter().copied().reduce(Vec3::min).unwrap();
    let hi = skirt.iter().copied().reduce(Vec3::max).unwrap();
    let mid = (lo + hi).truncate() * 0.5;
    let mut cam = capture::Camera::new(r, 248, 158, 1.)?;
    cam.view.scale = 397.;
    cam.view.origin = Vec2::new(118., 76.) - mid * Vec2::new(cam.view.scale, -cam.view.scale);
    cam.view.paper = wgpu::Color {
        r: 0.094,
        g: 0.094,
        b: 0.094,
        a: 1.,
    };
    let pixels = cam.frame(&p.drawing)?;
    if let Some(path) = std::env::var_os("MIGU_OUT") {
        std::fs::create_dir_all(&path)?;
        capture::save(
            PathBuf::from(path).join("skirt-lining.png"),
            248,
            158,
            &pixels,
        )?;
    }
    let rgb = |x: usize, y: usize| {
        let k = 4 * (y * 248 + x);
        &pixels[k..k + 3]
    };
    for y in 86..=119 {
        assert_eq!(rgb(118, y), [64, 66, 83], "center at {y}");
    }
    for x in [45, 191] {
        assert_eq!(rgb(x, 112), [64, 66, 83], "side at {x}");
    }
    for x in [100, 136] {
        assert!(rgb(x, 91)[0] > 245, "inner leg at {x}");
    }
    Ok(())
}

#[test]
fn seated_hem_covers_the_lap_from_both_sides() -> Result<()> {
    let r = rig();
    let mut cam = capture::Camera::new(r, 384, 240, 1.)?;
    cam.view.scale = 454.;
    cam.view.origin = Vec2::new(192., 224.);
    let mut errors = vec![];
    for (i, yaw) in [-0.70, -0.42, -0.22, -0.11, 0., 0.11, 0.22, 0.42, 0.70]
        .into_iter()
        .enumerate()
    {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.view_angle = Some(yaw);
        steps(&mut p, 16);
        let pixels = cam.frame(&p.drawing)?;
        if let Some(path) = std::env::var_os("MIGU_OUT") {
            std::fs::create_dir_all(&path)?;
            capture::save(
                PathBuf::from(path).join(format!("hem{i}.png")),
                384,
                240,
                &pixels,
            )?;
        }
        if !p.collisions.is_empty() {
            errors.push(format!("at {yaw} {:?}", p.collisions));
        }
        // Sample across the lap where the vest meets the two legs.
        for j in 0..5 {
            for k in -3i32..=3 {
                let q = Vec2::new(
                    k as f32 * 0.016 + yaw.sin() * 0.12,
                    0.167 + 0.015 * j as f32,
                );
                let xy = cam.view.screen(q).round().as_uvec2();
                let offset = 4 * (xy.x + xy.y * 384) as usize;
                let rgb = &pixels[offset..offset + 3];
                if rgb[0] > 219 && rgb[1] > 200 && rgb[2] > 200 {
                    errors.push(format!("gap at {yaw} {q}: {rgb:?}"));
                }
                if yaw == 0. && j <= 2 && k.abs() < 2 {
                    assert_eq!(p.drawing.pick(r, q).unwrap().part, rig::SKIRT, "{q}");
                }
            }
        }
    }
    assert!(errors.is_empty(), "{errors:?}");
    Ok(())
}

// The boots hold the calves off the ground. The skirt behind them has to
// reach the floor, or the desktop shows through a hole under her legs.
#[test]
fn seated_skirt_leaves_no_hole_under_the_legs() -> Result<()> {
    let r = rig();
    const W: u32 = 384;
    let mut cam = capture::Camera::new(r, W, 200, 1.)?;
    cam.view.scale = 400.;
    cam.view.origin = Vec2::new(192., 180.);
    cam.view.paper = wgpu::Color {
        r: 1.,
        g: 0.,
        b: 1.,
        a: 1.,
    };
    let mut holes = vec![];
    for act in [Rest, Watch, Pat] {
        for degrees in (-40..=40).step_by(5) {
            let mut p = pet();
            p.brain.manual = true;
            p.brain.enter(act);
            p.brain.view_angle = Some((degrees as f32).to_radians());
            steps(&mut p, 34);
            p.drawing.comics = false;
            let xs = || {
                rig::BOOTS.into_iter().flat_map(|id| {
                    p.drawing.points[r.parts[id].vertices.clone()]
                        .iter()
                        .map(|q| q.x)
                })
            };
            let (lo, hi) = (xs().fold(f32::MAX, f32::min), xs().fold(f32::MIN, f32::max));
            let pixels = cam.frame(&p.drawing)?;
            let mut hole = 0;
            for y in 2..24 {
                let from = cam.view.screen(Vec2::new(lo + 0.03, y as f32 / 400.));
                let to = cam.view.screen(Vec2::new(hi - 0.03, 0.));
                for x in from.x as u32..to.x as u32 {
                    let k = 4 * (x + from.y as u32 * W) as usize;
                    hole += (pixels[k] > 200 && pixels[k + 1] < 60 && pixels[k + 2] > 200) as u32;
                }
            }
            if hole > 12 {
                holes.push((format!("{act:?}"), degrees, hole));
            }
        }
    }
    assert!(holes.is_empty(), "{holes:?}");
    Ok(())
}

// Pick a point just to either side of the rendered forehead seam.
fn seam_point(p: &Pet, x: f32, hair: bool) -> Vec2 {
    let r = rig();
    let hit = |y| p.drawing.pick(r, Vec2::new(x, y));
    let range = r.parts[rig::FACE].vertices.clone();
    let max = p.drawing.points[range]
        .iter()
        .map(|v| v.y)
        .fold(f32::MIN, f32::max);
    let y = (0..70)
        .map(|k| max - 0.01 * k as f32)
        .find(|&y| {
            hit(y - 0.006).is_some_and(|h| h.part == rig::FACE)
                && hit(y + 0.006).is_some_and(|h| matches!(h.part, rig::CAP | rig::BANG))
        })
        .expect("forehead seam");
    let q = Vec2::new(x, y + if hair { 0.006 } else { -0.006 });
    let part = hit(q.y).unwrap().part;
    assert!(
        if hair {
            matches!(part, rig::CAP | rig::BANG)
        } else {
            part == rig::FACE
        },
        "{part} {q}"
    );
    q
}
#[test]
fn steady_forehead_grip_does_not_chatter() {
    let r = rig();
    for x in [-0.24, -0.095, 0.108, 0.23, 0.035, -0.015, 0.075] {
        for hair in [false, true] {
            let mut p = pet();
            p.brain.view_angle = Some(0.);
            p.brain.enter(Stand);
            steps(&mut p, 16);
            let q = seam_point(&p, x, hair);
            let hit = p.drawing.pick(r, q).unwrap();
            p.brain.view_angle = None;
            p.moved(r, q, 0.);
            p.button(r, true, 0.);
            let mut history = vec![];
            let mut held = vec![];
            let mut maxerr = 0f32;
            for i in 1..=204 {
                let t = i as f32 / 120.;
                let target = q + Vec2::new(if hit.on_fringe(r) { 0.97 } else { 0.03 }, 0.87)
                    * brain::ease(t, 0., 0.4);
                if i <= 48 {
                    p.moved(r, target, t);
                }
                p.advance(r, physics::H, t);
                if i > 72 {
                    assert_eq!(p.brain.act, Hold);
                    let d = p.physics_drawing();
                    let anchor = d.screen_point(hit.position(r, &d.points).truncate());
                    maxerr = maxerr.max(anchor.distance(target));
                    let point =
                        |k: usize| d.screen_point(d.points[r.parts[k].vertices.start].truncate());
                    let cap = point(rig::CAP);
                    history.push(cap);
                    if i % physics::SUBSTEPS == 0 {
                        held.push(p.drawing.screen_point(
                            p.drawing.points[r.parts[rig::CAP].vertices.start].truncate(),
                        ));
                    }
                }
            }
            let acceleration = |p: &[Vec2]| {
                p.windows(3)
                    .map(|v| (v[0] - 2. * v[1] + v[2]).length())
                    .fold(0f32, f32::max)
            };
            assert!(
                maxerr < 0.0001 && acceleration(&held) < 0.011 && acceleration(&history) < 0.009,
                "jitter at {x} hair={hair}: {maxerr} {} {}",
                acceleration(&history),
                acceleration(&held)
            );
        }
    }
}

fn finger(view: &View, id: u64, phase: winit::event::TouchPhase, q: Vec2) -> winit::event::Touch {
    let px = view.screen(q);
    winit::event::Touch {
        device_id: winit::event::DeviceId::dummy(),
        location: winit::dpi::PhysicalPosition::new(px.x as f64, px.y as f64),
        phase,
        id,
        force: None,
    }
}

// Extreme vertices give us a known contact point and a known miss distance,
// independent of the pose, the drawing's rotation or the size of the window.
fn outline_point(p: &Pet, dir: Vec2) -> Vec2 {
    p.drawing
        .points
        .iter()
        .map(|v| p.drawing.screen_point(v.truncate()))
        .max_by(|a, b| a.dot(dir).total_cmp(&b.dot(dir)))
        .unwrap()
}

#[test]
fn touch_taps_allow_a_small_miss_and_wobble_at_different_dpi() {
    use winit::event::TouchPhase::*;
    let r = rig();
    for (dpi, zoom) in [(1., 1.), (1.5, 0.8), (2., 1.6)] {
        let view = View::new((1024. * dpi) as u32, (704. * dpi) as u32, zoom);
        let px = dpi as f32 / view.scale;
        for dir in [Vec2::X, -Vec2::X] {
            let mut p = Pet::new(r, 7, view.limits());
            let edge = outline_point(&p, dir);
            let q = edge + dir * (9. * px);
            assert!(p.drawing.pick(r, q).is_none());
            p.moved(r, q, 0.);
            p.button(r, true, 0.);
            p.button(r, false, 0.08);
            assert!(p.brain.dent.is_none());

            let mut input = touch::TouchInput::default();
            let mut send = |p: &mut Pet, phase, q, t| {
                input.event(finger(&view, 5, phase, q), t, &view, dpi, r, p)
            };
            send(&mut p, Started, q, 0.2);
            send(&mut p, Moved, q + Vec2::new(3., 4.) * px, 0.25);
            assert!(p.brain.tail_grip.is_none());
            send(&mut p, Ended, q - Vec2::Y * (6. * px), 0.32);
            assert_eq!(p.brain.act, Poke);
            let hit = p.brain.dent.unwrap();
            assert!(rig::TAILS.contains(&hit.part));
            assert!(hit.pos.truncate().distance(edge) < 1e-4);

            let mut p = Pet::new(r, 7, view.limits());
            let blank = edge + dir * (14. * px);
            send(&mut p, Started, blank, 1.);
            send(&mut p, Ended, blank + Vec2::Y * (10. * px), 1.85);
            assert!(p.brain.dent.is_none());
        }
    }
}

#[test]
fn touch_drag_preserves_the_initial_edge_offset_and_returns_to_origin() {
    use winit::event::TouchPhase::*;
    let r = rig();
    let view = View::new(1024, 704, 1.);
    let mut input = touch::TouchInput::default();
    let mut p = pet();
    p.brain.enter(Stand);
    p.brain.view_angle = Some(0.);
    steps(&mut p, 16);
    let sole = outline_point(&p, -Vec2::Y);
    let start = sole - Vec2::Y * (8. / view.scale);
    let mut send =
        |p: &mut Pet, phase, q, t| input.event(finger(&view, 1, phase, q), t, &view, 1., r, p);
    send(&mut p, Started, start, 0.);
    let travel = Vec2::new(0.4, 1.9);
    send(&mut p, Moved, start + travel, 0.5);
    steps(&mut p, 8);
    assert_eq!(p.brain.act, Hold);
    let h = p.brain.hold.unwrap();
    assert!(rig::BOOTS.contains(&h.part));
    let pin = p
        .drawing
        .screen_point(h.position(r, &p.drawing.points).truncate());
    assert!(pin.distance(sole + travel) < 0.001, "{pin} {sole}");
    send(&mut p, Moved, start, 1.);
    assert!(p.brain.pointer.unwrap().distance(sole) < 1e-4);
    send(&mut p, Ended, start, 1.1);
    assert_eq!(p.brain.act, Drop);
}

#[test]
fn touch_halo_follows_the_pose_and_never_overrides_a_direct_hit() {
    let r = rig();
    let mut p = pet();
    p.brain.enter(Stand);
    p.brain.view_angle = Some(0.);
    steps(&mut p, 16);
    let targets = [
        bang_tip(&p),
        seam_point(&p, 0.108, false),
        visible(&p, rig::TIE),
    ];
    p.drawing.turn(0.73, Vec2::new(0., 0.71));
    p.drawing.shift = Vec2::new(0.62, 0.19);
    for target in targets {
        let q = p.drawing.screen_point(target);
        let exact = p.drawing.pick(r, q).unwrap();
        let wide = p.drawing.pick_near(r, q, 0.10).unwrap();
        assert_eq!(exact.tri, wide.tri);
        assert_eq!(exact.on_fringe(r), wide.on_fringe(r));
    }
    let dir = Vec2::from_angle(0.48);
    let edge = outline_point(&p, dir);
    let hit = p.drawing.pick_near(r, edge + dir * 0.065, 0.07).unwrap();
    assert!(hit.pos.truncate().distance(edge) < 1e-4);
    assert!(p.drawing.pick_near(r, edge + dir * 0.08, 0.07).is_none());
}

#[test]
fn touch_can_stroke_just_outside_the_curved_crown() {
    use winit::event::TouchPhase::*;
    let r = rig();
    let view = View::new(1024, 704, 1.);
    let mut p = pet();
    let top = p.drawing.points[r.parts[rig::CAP].vertices.clone()]
        .iter()
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    let q = p.drawing.screen_point(top.truncate()) + Vec2::Y * 0.018;
    let mut input = touch::TouchInput::default();
    for (phase, dx, t) in [(Started, 0., 0.), (Moved, 0.15, 0.16), (Moved, 0.05, 0.27)] {
        let pos = q + Vec2::X * dx;
        assert!(p.drawing.pick(r, pos).is_none());
        input.event(finger(&view, 1, phase, pos), t, &view, 1., r, &mut p);
    }
    assert_eq!(p.brain.act, Pat);
}

#[test]
fn touch_owns_the_grip_through_release_or_cancel() {
    use winit::event::TouchPhase::*;
    let r = rig();
    for zoom in [0.8, 1.6] {
        let view = View::new(1920, 1240, zoom);
        let mut input = touch::TouchInput::default();
        let mut p = Pet::new(r, 7, view.limits());
        let q = visible(&p, rig::TIE);
        let goal = q + Vec2::new(0.4, 0.91);
        for (i, (id, phase, pos)) in [
            (1, Started, q),
            (1, Moved, goal),
            (2, Started, q),
            (2, Moved, -q),
            (2, Ended, -q),
        ]
        .into_iter()
        .enumerate()
        {
            input.event(
                finger(&view, id, phase, pos),
                0.03 * i as f32,
                &view,
                1.,
                r,
                &mut p,
            );
        }
        steps(&mut p, 6);
        assert!(!input.accepts_mouse(0.42));
        assert_eq!(p.brain.act, Hold);
        assert!(p.drawing.pin.unwrap().distance(goal) < 1e-4);
        input.event(
            finger(&view, 1, Cancelled, goal),
            0.48,
            &view,
            1.,
            r,
            &mut p,
        );
        assert_eq!(p.brain.act, Drop);
        assert!(p.brain.pointer.is_none() && p.brain.hold.is_none());
        assert!(!input.accepts_mouse(0.49));
        assert!(input.accepts_mouse(1.0));
        steps(&mut p, 32);
        let q = visible(&p, rig::FACE);
        for phase in [Started, Ended] {
            input.event(finger(&view, 1, phase, q), 2., &view, 1., r, &mut p);
        }
        assert_eq!(p.brain.act, Poke);
        assert!(p.brain.pointer.is_none());
    }
}
#[test]
fn touch_supports_strokes_fringe_and_summons() {
    use winit::event::TouchPhase::*;
    let r = rig();
    let view = View::new(1024, 704, 1.);
    let mut input = touch::TouchInput::default();
    let mut send =
        |p: &mut Pet, phase, q, t| input.event(finger(&view, 11, phase, q), t, &view, 1., r, p);
    let mut p = pet();
    let q = bang_tip(&p);
    send(&mut p, Started, q, 0.);
    send(&mut p, Ended, q + Vec2::Y * 0.42, 0.25);
    assert_eq!(p.brain.act, Fix);
    let mut p = pet();
    for i in 0..=12 {
        let pos = Vec2::new(-0.18 + 0.03 * i.min(12 - i) as f32, 1.02);
        send(
            &mut p,
            if i == 0 { Started } else { Moved },
            pos,
            1. + i as f32 * 0.035,
        );
    }
    assert_eq!(p.brain.act, Pat);
    send(&mut p, Ended, Vec2::new(-0.18, 1.02), 1.5);
    let goal = Vec2::new(1.52, 1.48);
    send(&mut p, Started, goal, 2.);
    for (i, x) in [0.25, -0.25, 0.25, -0.25, 0.25, 0.].into_iter().enumerate() {
        send(&mut p, Moved, goal + Vec2::X * x, 2.1 + i as f32 * 0.1);
        steps(&mut p, 2);
    }
    for _ in 0..135 {
        if p.brain.act == Hang {
            break;
        }
        p.step(r);
    }
    assert_eq!(p.brain.act, Hang);
    send(&mut p, Ended, goal, 7.);
    assert!(p.brain.pointer.is_none() && p.brain.act == Drop);
    let blank = Vec2::new(-1.5, 2.5);
    send(&mut p, Started, blank, 8.);
    send(&mut p, Ended, blank, 8.85);
    assert!(p.brain.pointer.is_none());
    assert_eq!(p.brain.act, Drop);
    assert!(input.accepts_mouse(9.1));
}

#[test]
fn localized_sleeve_pressure_preserves_the_leg_and_releases_the_pleats() {
    use rig::*;
    let r = rig();
    let mut b = pet().brain;
    let mut animator = acting::Animator::default();
    let mut contacts = contact::Contacts::new(r);
    for act in [Lie, Stand, Rest] {
        b.enter(act);
        b.t = 1.7;
        let pose = animator.act(r, &b, 0.).pose;
        let g = r.globals(&pose);
        let mut raw = vec![Vec3::ZERO; r.skin.len()];
        r.deform(&pose, &g, &mut raw);
        r.bend_knees(&g, &mut raw);
        for sign in [-1., 1.] {
            let mut mesh = raw.clone();
            let id = SLEEVES[usize::from(sign > 0.)];
            for q in &mut mesh[r.parts[id].vertices.clone()] {
                q.y += 0.65;
            }
            contact::dress(r, &mut mesh, pose.keys[5]);
            let mut distance = [0f32; 2];
            for i in r.parts[SKIRT].vertices.clone() {
                let side = usize::from(sign * r.skin[i].bind.x < 0.);
                distance[side] = distance[side].max(raw[i].distance(mesh[i]));
            }
            assert!(
                distance[0] > 0.01 && distance[1] < 0.005,
                "{act:?} {distance:?}"
            );
            contacts.refresh(&mesh);
            for k in LEGS.into_iter().chain(BOOTS).chain(SLEEVES) {
                assert!(!contacts.overlaps(r, &mesh, SKIRT, k), "{act:?} {k}");
                if !SLEEVES.contains(&k) {
                    let range = r.parts[k].vertices.clone();
                    assert_eq!(mesh[range.clone()], raw[range]);
                }
            }
        }
    }
}

#[test]
fn sleeping_hair_stays_on_the_floor_on_both_sides() {
    let r = rig();
    for sign in [-1., 1.] {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.side = sign;
        p.brain.enter(Lie);
        steps(&mut p, 27);
        for _ in 0..87 {
            let before = p.drawing.points.clone();
            p.step(r);
            assert!(p.collisions.is_empty(), "{:?}", p.collisions);
            for id in rig::TAILS {
                let change = r.parts[id]
                    .vertices
                    .clone()
                    .map(|i| before[i].distance(p.drawing.points[i]))
                    .fold(0., f32::max);
                assert!(change < 0.010, "tail {id}, {}s: {change}", p.brain.t);
            }
        }
    }
}

fn bottom_y(p: &Pet, parts: impl IntoIterator<Item = usize>) -> f32 {
    let r = rig();
    parts
        .into_iter()
        .flat_map(|id| &p.drawing.points[r.parts[id].vertices.clone()])
        .map(|q| q.y)
        .fold(f32::MAX, f32::min)
}

#[test]
fn lying_and_seated_poses_rest_on_the_floor_without_bobbing() {
    let r = rig();
    let pixels = desktop::view(1800, 1051, 1., 1.).scale;
    for sign in [-1., 1.] {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.side = sign;
        p.brain.enter(Lie);
        steps(&mut p, 42);
        let parts = [rig::CAP, rig::SKIRT, rig::BOOTS[0], rig::BOOTS[1]];
        let mut range = [(f32::MAX, f32::MIN); 4];
        for _ in 0..75 {
            p.step(r);
            assert!(p.collisions.is_empty(), "sleep {sign}: {:?}", p.collisions);
            for (entry, part) in range.iter_mut().zip(parts) {
                let gap = bottom_y(&p, [part]) * pixels;
                entry.0 = entry.0.min(gap);
                entry.1 = entry.1.max(gap);
            }
        }
        for ((low, high), part) in range.into_iter().zip(parts) {
            assert!(low <= 3., "sleep {sign}, part {part} floats {low:.1}px");
            assert!(
                high - low <= 3.,
                "sleep {sign}, part {part} bobs {:.1}px",
                high - low
            );
        }
    }
    for act in [Rest, Watch] {
        for sign in [-1., 1.] {
            let mut p = pet();
            p.brain.manual = true;
            p.brain.enter(act);
            p.brain
                .pointer_event(Vec2::new(sign * 1.8, 1.32), Vec2::ZERO);
            steps(&mut p, 42);
            for _ in 0..75 {
                p.step(r);
                assert!(
                    p.collisions.is_empty(),
                    "{act:?} {sign}: {:?}",
                    p.collisions
                );
                // A grounded boot must not mask a gap under the seated body.
                for parts in [[rig::VEST, rig::SKIRT], rig::BOOTS] {
                    let gap = bottom_y(&p, parts) * pixels;
                    assert!(gap.abs() < 1., "{act:?} {sign} {parts:?}: {gap}px");
                }
            }
        }
    }
}

#[test]
fn grounded_poses_share_weight_between_head_hips_and_feet_when_lying_down() {
    for (act, settle, duration) in [(Lie, 32, 32), (Flop, 32, 32), (Trip, 12, 8)] {
        for sign in [-1., 1.] {
            let mut p = pet();
            p.brain.manual = true;
            p.brain.side = sign;
            p.brain.enter(act);
            steps(&mut p, settle);
            for _ in 0..duration {
                p.step(rig());
                check(&p);
                for parts in [[rig::CAP, rig::FACE], [rig::VEST, rig::SKIRT], rig::BOOTS] {
                    let gap = bottom_y(&p, parts);
                    assert!(gap.abs() < 0.006, "{act:?} {sign} {parts:?}: {gap}");
                }
            }
        }
    }
}

#[test]
fn grounded_gestures_and_strides_keep_a_supporting_shoe() {
    for act in [Stand, Wave, Stamp, Tiptoe, Walk, Run, Chase, Skip] {
        let mut p = pet();
        p.brain.manual = true;
        p.brain.enter(Stand);
        steps(&mut p, 8);
        p.brain.enter(act);
        let mut contacts = [0; 2];
        let mut airborne = 0;
        for _ in 0..40 {
            p.step(rig());
            check(&p);
            let soles = rig::BOOTS.map(|id| bottom_y(&p, [id]));
            for (count, y) in contacts.iter_mut().zip(soles) {
                *count += usize::from(y.abs() < 1e-4);
            }
            if soles[0].min(soles[1]) > 1e-4 {
                airborne += 1;
            }
        }
        assert!(contacts.iter().all(|&n| n > 0), "{act:?} {contacts:?}");
        match act {
            Run | Chase => assert!((1..=20).contains(&airborne), "{act:?} {airborne}"),
            Skip => assert!((1..=32).contains(&airborne), "{act:?} {airborne}"),
            _ => assert_eq!(airborne, 0, "{act:?}"),
        }
    }
}

#[test]
fn stumble_carries_running_momentum_and_stops_after_impact() {
    for s in [-1., 1.] {
        let mut p = pet();
        p.brain.enter(Chase);
        p.brain.speed = 1.21 * s;
        p.brain.yaw = s * 1.28;
        p.brain.stride = 0.38;
        p.brain.enter(Trip);
        steps(&mut p, 7);
        let impact = s * p.brain.x;
        assert!((0.33..0.43).contains(&impact));
        steps(&mut p, 7);
        let stop = s * p.brain.x;
        assert!((0.06..0.18).contains(&(stop - impact)));
        steps(&mut p, 6);
        assert_eq!(s * p.brain.x, stop);
        assert_eq!(p.brain.speed, 0.);
        assert_eq!(p.brain.side, s);
    }
}

#[test]
fn wrists_follow_low_targets_and_meet_at_the_pin() {
    let r = rig();
    let mut p = pet();
    p.brain.manual = true;
    p.brain.enter(Tiptoe);
    p.brain.t = 0.4;
    let hand = |p: &Pet, side: f32| {
        r.parts[rig::SKIN]
            .vertices
            .clone()
            .filter(|&i| {
                let q = r.skin[i].bind;
                q.x * side > 0.235 && q.y < 0.545 && q.z > 0.12
            })
            .map(|i| p.drawing.points[i].truncate())
            .collect::<Vec<_>>()
    };
    for s in [-1., 1.] {
        let mut last = 0.;
        for y in [0.21, 0.47, 0.64, 0.82, 1.3] {
            p.brain.pointer = Some(Vec2::new(0.25 * s, y));
            p.pose(r);
            let points = hand(&p, s);
            let mid = points.iter().sum::<Vec2>() / points.len() as f32;
            assert!(mid.y > last && mid.x * s > 0.16, "{mid} for height {y}");
            last = mid.y;
        }
    }
    p.brain.enter(Hang);
    for i in -12..=12 {
        let u = i as f32 / 12.;
        p.brain.sway = u * 0.7;
        p.brain.yaw = u * 0.51;
        p.brain.spin.angle = u * 4.1;
        let goal = Vec2::new(0.5 * u, 1.82);
        p.brain.pointer = Some(goal);
        p.pose(r);
        assert!(p.collisions.is_empty(), "{i}: {:?}", p.collisions);
        assert!(p.drawing.pin.unwrap().distance(goal) < 1e-4);
        for s in [-1., 1.] {
            let gap = hand(&p, s)
                .iter()
                .map(|pt| pt.distance(goal))
                .fold(f32::MAX, f32::min);
            assert!(gap < 0.015, "sway {u}, side {s}, gap {gap}");
        }
    }
}

#[test]
fn collar_and_hem_are_plain_white() -> Result<()> {
    let mut p = pet();
    p.brain.manual = true;
    p.brain.enter(Stand);
    p.brain.view_angle = Some(0.);
    steps(&mut p, 17);
    p.drawing.comics = false;
    // Render each panel in isolation so the tie and the skirt trim don't
    // count as coloured pixels on the shirt.
    let mut r = Rig::load()?;
    let vest = r.indices[r.parts[rig::VEST].indices.clone()].to_vec();
    for mat in [6, 7] {
        r.indices = vest
            .as_chunks::<3>()
            .0
            .iter()
            .filter(|tri| r.fabric[tri[0] as usize].mat == mat)
            .flatten()
            .copied()
            .collect();
        let mut cam = capture::Camera::new(&r, 320, 320, 1.)?;
        cam.view.scale = 520.;
        cam.view.origin = Vec2::new(160., 160. + 0.64 * cam.view.scale);
        cam.view.paper = wgpu::Color::TRANSPARENT;
        let image = cam.frame(&p.drawing)?;
        let mut white = 0;
        for &[r, g, b, a] in image.as_chunks::<4>().0 {
            if a > 245 {
                assert!(
                    g <= r.saturating_add(4) && b <= r.saturating_add(4),
                    "coloured trim on panel {mat}"
                );
                white += usize::from(r > 248 && g > 248 && b > 242);
            }
        }
        assert!(white > 400, "missing white cloth on panel {mat}");
    }
    Ok(())
}

#[test]
fn a_crown_press_squashes_then_sits_once_even_after_a_quick_release() {
    use winit::event::TouchPhase::*;
    let r = rig();
    let view = View::new(1024, 704, 1.);
    for touch in [false, true] {
        let mut p = pet();
        p.brain.enter(Stand);
        p.brain.view_angle = Some(0.);
        steps(&mut p, 12);
        let tall = p.drawing.bounds().1.y;
        let q = visible(&p, rig::CAP);
        let down = q - Vec2::Y * 0.31;
        if touch {
            // A touchscreen can report the entire downstroke on lift-off.
            let mut input = touch::TouchInput::default();
            for (phase, pt, t) in [(Started, q, 0.), (Ended, down, 0.08)] {
                input.event(finger(&view, 1, phase, pt), t, &view, 1., r, &mut p);
            }
        } else {
            p.moved(r, q, 0.);
            p.button(r, true, 0.);
            p.moved(r, down, 0.08);
            p.moved(r, q - Vec2::Y * 0.56, 0.10);
        }
        steps(&mut p, 4);
        assert_eq!(p.brain.act, Press);
        assert!(!p.brain.seated);
        let compressed = p.drawing.bounds().1.y;
        assert!(compressed < tall * 0.96);
        steps(&mut p, 6);
        assert_eq!(p.brain.act, Land);
        assert!(p.brain.seated && !p.brain.hard_landing);
        let impact = p.drawing.bounds().1.y;
        assert!(impact < compressed - 0.08);
        if !touch {
            p.moved(r, down, 0.61);
            p.button(r, false, 0.62);
        }
        assert_eq!(p.brain.act, Land);
        steps(&mut p, 4);
        assert!(p.drawing.bounds().1.y > impact + 0.1);
        steps(&mut p, 23);
        assert_eq!(p.brain.act, Rest);
        assert!(p.brain.seated);
        check(&p);
    }
}

#[test]
fn both_gentle_and_fast_drops_leave_the_plush_seated() {
    let r = rig();
    for fast in [false, true] {
        let mut p = pet();
        let grip = grab_tie(&mut p);
        p.moved(r, grip + Vec2::Y * 1.32, 0.17);
        steps(&mut p, 12);
        if fast {
            p.moved(r, grip + Vec2::Y * 1.08, 0.78);
            p.moved(r, grip + Vec2::Y * 0.85, 0.81);
        }
        p.button(r, false, 0.82);
        assert_eq!(p.brain.act, Drop);
        assert_eq!(p.brain.hard_landing, fast);
        for _ in 0..24 {
            p.step(r);
            if p.brain.act == Land {
                break;
            }
        }
        assert_eq!(p.brain.act, Land);
        let mut sulked = false;
        let mut glared = false;
        for _ in 0..92 {
            assert!(
                p.brain.seated && matches!(p.brain.act, Land | Sulk | Rest),
                "fast={fast}, {:?}",
                p.brain.act
            );
            sulked |= p.brain.act == Sulk;
            glared |= p.brain.act == Land && p.drawing.face[0] == 3.;
            check(&p);
            p.step(r);
        }
        assert_eq!(p.brain.act, Rest);
        assert_eq!(sulked, fast, "fast={fast}");
        assert_eq!(glared, fast, "fast={fast}");
        assert!(p.drawing.bounds().0.y < 0.02);
    }
}

#[test]
fn tears_build_and_dry_across_blinks_and_can_be_soothed_early() {
    let r = rig();
    for soothe in [false, true] {
        let mut p = pet();
        p.brain.enter(Stand);
        steps(&mut p, 10);
        p.brain.enter(Cry);
        let mut wet = 0.;
        let mut peak = 0_f32;
        let mut closed = [false; 2];
        for i in 0..57 {
            if soothe && i == 30 {
                p.brain.respond(Intent::Pat);
            }
            p.step(r);
            let face = p.drawing.face;
            let next = if face[0] == 9. { face[3] } else { 0. };
            assert!((next - wet).abs() < 0.26, "frame {i}: {wet} -> {next}");
            wet = next;
            peak = peak.max(wet);
            closed[usize::from(i >= 30)] |= p.drawing.blink[0] > 0.8;
        }
        assert!(closed.into_iter().all(|v| v));
        assert!(peak > 0.92 && wet == 0.);
        assert_eq!(p.brain.act, if soothe { Delight } else { Stand });
    }
}

#[test]
fn repeated_pokes_finish_with_a_standing_tearful_recovery() {
    let r = rig();
    let mut p = pet();
    for i in 0..3 {
        let t = i as f32 * 0.25;
        p.moved(r, visible(&p, rig::FACE), t);
        p.button(r, true, t);
        p.button(r, false, t + 0.05);
        steps(&mut p, 5);
    }
    assert_eq!(p.brain.act, Stamp);
    steps(&mut p, 20);
    assert_eq!(p.brain.act, Sulk);
    steps(&mut p, 50);
    assert_eq!(p.brain.act, Cry);
    assert!(!p.brain.seated);
    let start = p.drawing.face[3];
    steps(&mut p, 16);
    assert_eq!(p.drawing.face[0], 9.);
    assert!(p.drawing.face[3] > start);
    check(&p);
    steps(&mut p, 40);
    assert_eq!(p.brain.act, Stand);
    assert_eq!(p.drawing.face[0], 0.);
    check(&p);
}

#[test]
fn gravity_folds_the_fringe_during_a_feet_first_pickup() -> Result<()> {
    let r = rig();
    for part in [rig::BOOTS[0], rig::BOOTS[1], rig::CAP] {
        let mut p = pet();
        p.brain.enter(Stand);
        p.brain.view_angle = Some(0.);
        steps(&mut p, 14);
        let q = visible(&p, part);
        p.moved(r, q, 0.);
        p.button(r, true, 0.);
        let target = Vec2::new(q.x, 2.5);
        for n in 1..=32 {
            let t = n as f32 * DT;
            p.moved(r, q.lerp(target, brain::ease(t, 0., 0.65)), t);
            p.step(r);
            assert!(p.collisions.is_empty(), "{part}, {t} {:?}", p.collisions);
        }
        assert_eq!(p.brain.act, Hold);
        assert_eq!(p.brain.hold.unwrap().part, part);
        if part == rig::CAP {
            assert_eq!(p.drawing.fringe, 0.);
        } else {
            assert!(p.drawing.fringe > 0.99);
            let tip = r.parts[rig::BANG]
                .vertices
                .clone()
                .min_by(|&i, &j| r.skin[i].bind.y.total_cmp(&r.skin[j].bind.y))
                .unwrap();
            let brow = r.parts[rig::BANG]
                .vertices
                .clone()
                .find(|&i| r.skin[i].bind.y == rig::FOLD)
                .unwrap();
            assert!(p.drawing.points[tip].y < p.drawing.points[brow].y - 0.25);
        }
        if let Some(root) = std::env::var_os("MIGU_OUT") {
            std::fs::create_dir_all(&root)?;
            let mut cam = capture::Camera::new(r, 512, 512, 1.)?;
            let (lo, hi) = p.drawing.bounds();
            cam.view.scale = 448. / (hi - lo).max_element();
            cam.view.origin =
                Vec2::splat(256.) + (lo + hi) * 0.5 * Vec2::new(-1., 1.) * cam.view.scale;
            let mut data = cam.frame(&p.drawing)?;
            capture::pointer(&mut data, &cam.view, target, true);
            capture::save(
                PathBuf::from(root).join(format!("pickup{part}.png")),
                512,
                512,
                &data,
            )?;
        }
        p.button(r, false, 1.62);
        steps(&mut p, 32);
        assert_eq!(p.drawing.fringe, 0.);
    }
    Ok(())
}

fn ledge(id: u64, left: f32, right: f32, y: f32) -> ledges::Ledge {
    ledges::Ledge {
        id,
        left,
        right,
        y,
        anchor: left,
    }
}

#[test]
fn window_ledge_catches_a_release_follows_its_frame_and_drops_to_the_next() {
    let r = rig();
    let mut p = pet();
    let lower = ledge(1, -1.7, 1.7, 0.32);
    let upper = ledge(2, -1.3, 1.1, 0.74);
    p.brain.set_ledges(vec![lower, upper], 1.);
    let grip = grab_tie(&mut p);
    p.moved(r, grip + Vec2::Y * 1.34, 0.2);
    steps(&mut p, 14);
    assert_eq!(p.brain.act, Hold);
    assert!(p.brain.y > upper.y);
    p.button(r, false, 0.92);
    for _ in 0..20 {
        p.step(r);
        if p.brain.act == Land {
            break;
        }
    }
    assert_eq!((p.brain.act, p.brain.floor()), (Land, upper.y));
    steps(&mut p, 20);
    let initial = p.brain.x;
    let shifted = ledges::Ledge {
        anchor: upper.anchor + 0.44,
        left: -0.42,
        right: 1.54,
        y: 0.91,
        ..upper
    };
    p.brain.set_ledges(vec![lower, shifted], 1.);
    steps(&mut p, 4);
    assert_eq!(p.brain.act, Rest);
    assert!((p.brain.x - initial - 0.44).abs() < 0.001);
    let hip = bottom_y(&p, [rig::SKIRT, rig::VEST]);
    let sole = bottom_y(&p, rig::BOOTS);
    assert!((hip - shifted.y).abs() < 0.001, "hip {hip} at {shifted:?}");
    assert!(
        (0.01..0.07).contains(&(hip - sole)),
        "hip {hip}, sole {sole}"
    );
    let q = visible(&p, rig::TIE);
    assert!(desktop::on_pet(&p.drawing, r, q));
    assert!(!desktop::on_pet(&p.drawing, r, Vec2::new(q.x, lower.y)));
    // Another window covers the current contact, leaving just the far end.
    p.brain.set_ledges(
        vec![
            lower,
            ledges::Ledge {
                left: 1.,
                ..shifted
            },
        ],
        1.,
    );
    assert_eq!(p.brain.act, Drop);
    assert!((p.brain.y - shifted.y).abs() < 0.001);
    steps(&mut p, 14);
    assert_eq!(p.brain.floor(), lower.y);
    p.brain.set_ledges(vec![], 1.);
    steps(&mut p, 16);
    assert_eq!(p.brain.floor(), 0.);
    assert!(p.drawing.bounds().0.y < 0.05);
}

#[test]
fn window_ledge_is_one_way_and_a_hop_can_reach_it() {
    let r = rig();
    let mut p = pet();
    let sill = ledge(3, -1., 1., 0.26);
    p.brain.set_ledges(vec![sill], 1.);
    p.brain.enter(Hop);
    steps(&mut p, 12);
    assert_eq!(p.brain.floor(), 0.);
    assert!(p.drawing.bounds().0.y > sill.y);
    steps(&mut p, 6);
    assert_eq!((p.brain.act, p.brain.floor()), (Land, sill.y));
    steps(&mut p, 22);
    p.brain.enter(Lie);
    steps(&mut p, 34);
    assert!((p.drawing.bounds().0.y - sill.y).abs() < 0.01);
    assert!(p.drawing.points.iter().all(|q| q.y >= sill.y - 0.0001));
    // Holding her again detaches the ledge. Dragging through it and letting
    // go below it must not pull her back up.
    let tie = grab_tie(&mut p);
    p.moved(r, tie + Vec2::new(0.34, -0.55), 0.2);
    steps(&mut p, 8);
    assert_eq!(p.brain.act, Hold);
    assert_eq!(p.brain.floor(), 0.);
    p.button(r, false, 0.88);
    steps(&mut p, 18);
    assert_eq!(p.brain.floor(), 0.);
}

#[test]
fn window_ledge_sweep_uses_contact_x_and_preserves_throw_reactions() {
    let mut brain = brain::Brain::new(77, Vec2::new(5., 6.));
    let low = ledge(1, -1., 1., 0.67);
    let high = ledge(2, -0.78, -0.19, 1.5);
    brain.set_ledges(vec![low, high], 1.);
    brain.enter(Drop);
    brain.hard_landing = true;
    assert!(!brain.catch_ledge(Vec2::ZERO, Vec2::Y * 2.));
    assert!(brain.catch_ledge(Vec2::new(-1., 2.), Vec2::new(1., 0.)));
    assert_eq!((brain.x, brain.y, brain.floor()), (-0.5, 1.5, 1.5));
    for _ in 0..19 {
        brain.tick()
    }
    assert_eq!(brain.act, Sulk);
    assert_eq!(brain.y, 1.5);
    brain.enter(Hold);
    brain.enter(Drop);
    brain.dizzy_drop = true;
    assert!(brain.catch_ledge(Vec2::new(0., 2.), Vec2::ZERO));
    for _ in 0..19 {
        brain.tick()
    }
    assert_eq!(brain.act, Cry);
    assert_eq!(brain.floor(), low.y);
    assert!(brain.seated);
}

#[test]
fn window_ledge_catches_fast_and_soft_drops_between_exposures() {
    let r = rig();
    for fast in [false, true] {
        for y in [0.23, 0.44, 0.55, 0.72, 0.83, 0.97, 1.11] {
            let mut p = pet();
            let grip = grab_tie(&mut p);
            let lift = if fast { 1.95 } else { 1.68 };
            p.moved(r, grip + Vec2::Y * lift, 0.17);
            steps(&mut p, 12);
            if fast {
                p.moved(r, grip + Vec2::Y * 1.85, 0.78);
                p.moved(r, grip + Vec2::Y * 1.53, 0.81);
            }
            p.brain.set_ledges(vec![ledge(7, -1.4, 1.4, y)], 1.);
            p.button(r, false, 0.82);
            assert_eq!(p.brain.hard_landing, fast);
            assert!(p.brain.y > y, "release {} / {y}", p.brain.y);
            for i in 1..=96 {
                p.advance(r, physics::H, 0.82 + i as f32 * physics::H);
                if p.brain.act == Land {
                    break;
                }
            }
            assert_eq!(p.brain.floor(), y, "fast={fast}, y={y}");
            assert_eq!(p.brain.hard_landing, fast);
        }
    }
}

#[test]
fn window_ledge_walk_off_and_zoom_preserve_contact_until_the_edge() {
    let mut b = brain::Brain::new(12, Vec2::new(5., 6.));
    b.set_ledges(vec![ledge(1, -2., 0.6, 2.)], 1.);
    assert!(b.catch_ledge(Vec2::Y * 2.5, Vec2::Y));
    b.set_ledges(vec![ledge(1, -1., 0.3, 1.)], 0.5);
    assert_eq!((b.x, b.y), (0., 1.));
    b.enter(Stand);
    b.pointer_event(Vec2::new(2., 1.95), Vec2::ZERO);
    b.respond(Intent::Call);
    for _ in 0..50 {
        b.tick();
        if b.act == Drop {
            break;
        }
    }
    assert_eq!(b.act, Drop);
    assert!(b.x > 0.16 && b.y == 1.);
    b.move_pin(Vec2::ZERO, DT);
    assert!(b.y < 1.);
    assert_eq!(b.floor(), 0.);
}

// Exercise the real grip and release, including the moving silhouette.
fn throw_towards(mut p: Pet, side: f32, start: f32, expect_hit: bool) -> f32 {
    let r = rig();
    p.brain.x = start;
    p.brain.enter(Stand);
    steps(&mut p, 11);
    let up = grab_tie(&mut p) + Vec2::new(0., 1.32);
    p.moved(r, up, 0.20);
    steps(&mut p, 7);
    assert_eq!(p.brain.act, Hold);
    p.moved(r, up + Vec2::new(side * 0.32, 0.), 0.25);
    p.moved(r, up + Vec2::new(side * 0.64, 0.), 0.30);
    p.button(r, false, 0.301);
    assert_eq!(p.brain.act, Drop);

    let mut peak = p.brain.x * side;
    let mut reversed = false;
    for _ in 0..40 {
        p.step(r);
        check(&p);
        if p.brain.act == Land {
            break;
        }
        assert_eq!(p.brain.act, Drop);
        let x = p.brain.x * side;
        peak = peak.max(x);
        if let Some(hit) = p.brain.rebound {
            assert!(expect_hit);
            assert_eq!(hit.side, side);
            reversed |= peak - x > 0.025;
        }
    }
    assert_eq!(p.brain.act, Land);
    assert_eq!(reversed, expect_hit, "side={side}, start={start}");
    p.brain.x
}

#[test]
fn thrown_pet_rebounds_from_monitor_and_only_perched_window_walls() {
    for side in [-1., 1.] {
        let screen = pet();
        let edge_start = side * (screen.brain.limits.x - brain::SCREEN_MARGIN - 1.92);
        throw_towards(screen, side, edge_start, true);

        let wall = ledges::Wall {
            id: 9,
            x: side * 1.287,
            side,
            bottom: 0.,
            top: 4.2,
        };
        let start = wall.x - side * 1.55;
        let mut desktop = pet();
        desktop.brain.walls.push(wall);
        let x = throw_towards(desktop, side, start, false);
        assert!(x * side > wall.x * side);

        let mut perched = pet();
        perched
            .brain
            .set_ledges(vec![ledge(7, -1.8, 1.8, 0.66)], 1.);
        assert!(perched.brain.catch_ledge(Vec2::Y, Vec2::ZERO));
        steps(&mut perched, 20);
        assert_eq!(perched.brain.floor(), 0.66);
        perched.brain.walls.push(wall);
        let x = throw_towards(perched, side, start, true);
        assert!(x * side < wall.x * side);
    }
}

// However she is stroked, poked, pulled or called, she stays in her box.
#[test]
fn a_settled_pet_reacts_without_getting_up() {
    let r = rig();
    let mut p = pet();
    p.brain.settled = true;
    let mut seen = std::collections::BTreeSet::new();
    let mut held = false;
    let mut tip = Vec2::ZERO;
    for i in 0..60 * 35 {
        let t = i as f32 / 60.;
        // One game after another, each with a quiet spell at the end.
        let (game, u) = (i / 300, (i % 300) as f32 / 60.);
        if i == 4 * 300 {
            tip = bang_tip(&p);
        }
        let play = u < 2.4;
        let crown = Vec2::new(0.16 * (u * 9.).sin(), 1.18);
        let (q, down) = match game {
            0 => (Vec2::new(0.6 * (u * 17.).sin(), 1.9), false),
            1 => (Vec2::new(0.85 + u.min(1.5) * 0.5, 0.5), play),
            2 => (Vec2::new(0., 1.18 - u.min(1.) * 0.3), play),
            3 => (crown * Vec2::new(3., 1.), play),
            4 => (tip + Vec2::Y * u.min(1.) * 0.5, play),
            5 => (crown, false),
            _ => (Vec2::new(0., 0.78), u < 1.2 && u % 0.4 < 0.1),
        };
        p.moved(r, q, t);
        if down != held {
            p.button(r, down, t);
            held = down;
        }
        p.advance(r, 1. / 60., t);
        check(&p);
        let b = &p.brain;
        seen.insert(format!("{:?}", b.act));
        assert!(b.seated && b.hold.is_none(), "{:?} at {t}", b.act);
        assert_eq!((b.x, b.y), (0., 0.));
    }
    for act in [
        "Pat", "Delight", "Press", "Poke", "Brush", "Fix", "Stamp", "Sulk", "Notice", "Watch",
    ] {
        assert!(seen.contains(act), "{act} is missing from {seen:?}");
    }
}

#[test]
fn sitting_across_a_display_seam_keeps_the_unclipped_window_offset() {
    let left = desktop::view(1440, 900, 1., 1.);
    let right = desktop::view(2560, 1600, 2., 1.);
    let mut brain = brain::Brain::new(12, left.limits());
    let frame = |left: f32, scale: f32| ledges::WindowRect {
        id: 13,
        left,
        right: left + 520. * scale,
        top: 430. * scale,
        bottom: 810. * scale,
        platform: true,
        fullscreen: false,
    };
    let start = left.world(Vec2::new(1100., 430.));
    brain.set_ledges(ledges::visible(&[frame(900., 1.)], &left), 1.);
    assert!(brain.catch_ledge(start + Vec2::Y, start - Vec2::Y));
    for x in [1020., 1130., 1200., 1239.] {
        brain.set_ledges(ledges::visible(&[frame(x, 1.)], &left), 1.);
        let (id, d) = brain.window_contact().unwrap();
        assert_eq!(id, 13);
        assert!((d * left.scale - 200.).abs() < 0.001);
        assert!(brain.x <= brain.edge() + 1e-5);
    }
    // Move across the seam, then away from it. The same physical point on
    // the window becomes reachable again, even after a change of scale.
    brain.limits = right.limits();
    for (i, x) in [-198., -120., 50., 230.].into_iter().enumerate() {
        let ratio = if i == 0 { left.scale / right.scale } else { 1. };
        brain.set_ledges(ledges::visible(&[frame(x, 2.)], &right), ratio);
        assert_eq!(brain.act, Land);
        assert!((brain.window_contact().unwrap().1 * right.scale - 200.).abs() < 0.001);
    }
    let feet = right.screen(Vec2::new(brain.x, brain.floor()));
    assert!(feet.distance(Vec2::new(430., 860.)) < 0.001);
}

#[test]
fn resizing_and_moving_between_displays_preserves_a_live_grip_and_picking() {
    let r = rig();
    let mut view = desktop::view(1440, 900, 1., 1.);
    let mut p = Pet::new(r, 123, view.limits());
    let start = grab_tie(&mut p);
    let q = start + Vec2::Y * 2.4;
    p.moved(r, q, 0.17);
    steps(&mut p, 6);
    assert_eq!(p.brain.act, Hold);
    let mut pixel = view.screen(q);
    for (w, h, dpi, zoom, at) in [
        (1440, 900, 1., 0.5, None),
        (2560, 1800, 2., 1., Some(Vec2::new(1440., 820.))),
        (2560, 1800, 2., 2., None),
        (1920, 1080, 1.5, 1., Some(Vec2::new(540., 310.))),
    ] {
        let next = desktop::view(w, h, dpi, zoom);
        p.brain.limits = next.limits();
        reposition(&mut p, &view, &next, view.scale / next.scale, at);
        p.pose(r);
        pixel = at.unwrap_or(pixel);
        let hand = next.world(pixel);
        let hit = p.brain.hold.unwrap().position(r, &p.drawing.points);
        let grip = p.drawing.screen_point(hit.truncate());
        assert!(next.screen(grip).distance(pixel) < 0.1);
        assert!(desktop::on_pet(&p.drawing, r, hand));
        assert!(p.brain.pointer.unwrap().distance(hand) < 1e-4);
        view = next;
    }
    p.button(r, false, 1.);
    steps(&mut p, 20);
    assert_eq!(p.brain.floor(), 0.);
    check(&p);
}

#[test]
fn resizing_preserves_floor_position_and_a_usable_window_ledge() {
    let mut view = desktop::view(1600, 1000, 1., 1.);
    let mut p = Pet::new(rig(), 123, view.limits());
    let frame = ledges::WindowRect {
        id: 1,
        left: 450.,
        top: 510.,
        right: 1350.,
        bottom: 850.,
        platform: true,
        fullscreen: false,
    };
    for seated in [false, true] {
        p.brain.x = 150. / view.scale;
        if seated {
            p.brain.set_ledges(ledges::visible(&[frame], &view), 1.);
            let at = view.world(Vec2::new(950., frame.top));
            assert!(p.brain.catch_ledge(at + Vec2::Y, at - Vec2::Y));
        }
        for zoom in [0.5, 1.2, 2., 1.] {
            let next = desktop::view(1600, 1000, 1., zoom);
            let ratio = view.scale / next.scale;
            p.brain.limits = next.limits();
            reposition(&mut p, &view, &next, ratio, None);
            p.brain.set_ledges(ledges::visible(&[frame], &next), ratio);
            let expected = Vec2::new(950., if seated { frame.top } else { next.origin.y });
            let feet = next.screen(Vec2::new(p.brain.x, p.brain.floor()));
            assert!(feet.distance(expected) < 0.01, "{feet} vs {expected}");
            view = next;
        }
    }
}

#[test]
fn a_window_supports_either_end_of_the_sill_through_a_slow_display_crossing() {
    let view = desktop::view(1440, 900, 1., 1.);
    for rightward in [true, false] {
        let mut brain = brain::Brain::new(12, view.limits());
        let distance = if rightward { 40. } else { 480. };
        let x = |p: f32| if rightward { p } else { 1440. - p };
        let frame = |p: f32| {
            let left = x(p) - distance;
            ledges::WindowRect {
                id: 13,
                left,
                right: left + 520.,
                top: 430.,
                bottom: 810.,
                platform: true,
                fullscreen: false,
            }
        };
        let start = view.world(Vec2::new(x(940.), 430.));
        brain.set_ledges(ledges::visible(&[frame(940.)], &view), 1.);
        assert!(brain.catch_ledge(start + Vec2::Y, start - Vec2::Y));
        for p in [
            1060., 1170., 1240., 1340., 1360., 1380., 1400., 1420., 1439., 0., 1., 20., 60., 150.,
        ] {
            brain.set_ledges(ledges::visible(&[frame(p)], &view), 1.);
            brain.tick();
            let (id, offset) = brain
                .window_contact()
                .unwrap_or_else(|| panic!("lost contact at {p}, rightward={rightward}"));
            assert_eq!(id, 13);
            assert!((offset * view.scale - distance).abs() < 0.01);
            assert!(brain.x.abs() <= brain.edge() + 1e-5);
        }
        // Occlusion at the true contact still breaks support.
        let cover = ledges::WindowRect {
            id: 14,
            left: x(150.) - 30.,
            right: x(150.) + 30.,
            top: 350.,
            ..frame(150.)
        };
        brain.set_ledges(ledges::visible(&[cover, frame(150.)], &view), 1.);
        assert!(brain.window_contact().is_none());
    }
}
