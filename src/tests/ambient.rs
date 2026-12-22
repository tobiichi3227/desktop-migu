use crate::brain::{Action::*, Brain};
use glam::Vec2;

#[test]
fn autonomous_play_keeps_the_live_action_clock_and_motion() {
    let mut pet = super::pet();
    let mut reference = Brain::new(987654321, pet.brain.limits);
    pet.enable_playback(super::rig(), true);
    let mut previous = None;
    let mut travelled = false;
    for i in 1..=2400 {
        reference.tick();
        pet.step(super::rig());
        let b = &pet.brain;
        assert_eq!((b.act, b.t, b.x), (reference.act, reference.t, reference.x));
        assert_eq!(pet.frame, i);
        let frame = pet.cached.expect("autonomous pose missing");
        assert_ne!(previous, Some(frame), "stopped at {:?} {}", b.act, b.t);
        previous = Some(frame);
        if b.act.travels() && b.speed != 0. {
            travelled = true;
            assert_eq!(frame.flipped, b.speed < 0.);
        }
    }
    assert!(travelled);
}

#[test]
fn approaching_after_a_walk_picks_the_current_pose() {
    let r = super::rig();
    let mut pet = super::pet();
    pet.brain.x = -2.;
    pet.brain.enter(Walk);
    pet.enable_playback(r, true);
    super::steps(&mut pet, 42);
    assert!(pet.playing_cached());
    let root = Vec2::new(pet.brain.x, pet.brain.y);
    pet.moved(r, root + Vec2::Y, 2.2);
    assert!(!pet.playing_cached());
    super::check(&pet);
    let face = super::visible(&pet, crate::rig::FACE);
    assert!((face.x - root.x).abs() < 0.6);
    pet.moved(r, face, 2.3);
    pet.button(r, true, 2.31);
    pet.button(r, false, 2.39);
    assert_eq!(pet.brain.act, Poke);
}

#[test]
fn distant_wave_switches_from_playback_to_pursuit() {
    let mut pet = super::pet();
    pet.enable_playback(super::rig(), true);
    pet.step(super::rig());
    assert!(pet.playing_cached());
    super::wave(&mut pet, Vec2::new(2., 1.4));
    assert!(!pet.playing_cached());
}

#[test]
fn cached_companions_turn_to_wave_at_each_other() {
    let wave = |direction| {
        let mut p = super::pet();
        p.enable_playback(super::rig(), true);
        super::steps(&mut p, 17);
        p.brain.greet(direction);
        super::steps(&mut p, 31);
        assert!(p.brain.is_greeting());
        assert_eq!(p.brain.act, Wave);
        p.cached.unwrap()
    };
    let left = wave(-1.);
    let right = wave(1.);
    assert_eq!(left.index, right.index);
    assert!(!left.flipped && right.flipped);
}
