use game::sound::{self, Audio, Track};
use game::{Feedback, Tune};

fn peak(a: &mut Audio, secs: f32) -> f32 {
    let mut buf = vec![0.0f32; (48_000.0 * secs) as usize * 2];
    a.render(&mut buf, 2);
    buf.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

#[test]
fn level_music_is_audible_after_mute_sync() {
    let mut a = Audio::new(48_000);
    sound::sync_mute(&mut a, false);
    sound::play(&mut a, Feedback::Music(Tune::Level(0)));
    assert_eq!(a.current_track(), Some(Track::Level1));
    let p = peak(&mut a, 2.0);
    assert!(p > 0.05, "peak {p}");
}
