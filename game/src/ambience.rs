//! What an arena sounds like by itself: waves and gulls, wind, machines.
use crate::VOLUMES;
use kumite_sdk as sdk;
use ok_doa3_converter::pack::{AGAIN, HEARD};
use serde::Deserialize;

/// Their voices, after the fighters'.
const VOICES: u8 = 100;

#[derive(Deserialize)]
pub struct Sound {
    file: String,
    #[serde(rename = "loop")]
    back: Option<f64>,
    /// When, and how loud (0: it stops); after `HEARD` ticks it goes on as from `AGAIN`.
    at: Vec<(u32, f32)>,
}
impl Sound {
    #[cfg(test)]
    pub fn path(&self) -> &str {
        &self.file
    }
    fn play(&self, i: usize, volume: f32) {
        let path = if volume > 0. { format!("assets/{}", self.file) } else { String::new() };
        sdk::sound_file(sdk::SoundFile {
            path: &path,
            volume: volume * VOLUMES[1],
            speed: 1.,
            voice: Some(VOICES + i as u8),
            loop_at: self.back,
        });
    }
}

/// The arena that is heard, and how long.
#[derive(Default)]
pub struct Ambience {
    arena: Option<usize>,
    tick: u32,
    /// How loud those without an end are now.
    on: Vec<f32>,
    quiet: bool,
}
impl Ambience {
    /// `now`: the arena the fight is in; none while it is paused, or there is none.
    pub fn tick(&mut self, now: Option<(usize, &[Sound])>) {
        let Some((arena, sounds)) = now else {
            if !self.quiet {
                self.hush();
            }
            return;
        };
        if self.arena != Some(arena) {
            self.hush();
            *self = Self { arena: Some(arena), tick: 0, on: vec![0.; sounds.len()], quiet: false };
        }
        for (i, s) in sounds.iter().enumerate() {
            // (what was on before a pause goes on)
            if self.quiet && self.on[i] > 0. {
                s.play(i, self.on[i]);
            }
            for &(_, volume) in s.at.iter().filter(|a| a.0 == self.tick) {
                if s.back.is_none() || self.on[i] != volume {
                    s.play(i, volume);
                }
                if s.back.is_some() {
                    self.on[i] = volume;
                }
            }
        }
        self.quiet = false;
        self.tick = if self.tick + 1 == HEARD { AGAIN } else { self.tick + 1 };
    }
    fn hush(&mut self) {
        for i in 0..self.on.len() {
            sdk::sound_file(sdk::SoundFile {
                path: "",
                volume: 0.,
                speed: 1.,
                voice: Some(VOICES + i as u8),
                loop_at: None,
            });
        }
        self.quiet = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loop_goes_on_after_a_pause() {
        let sounds = [
            Sound { file: "waves".into(), back: Some(1.), at: vec![(0, 1.), (700, 1.)] },
            Sound { file: "gull".into(), back: None, at: vec![(700, 0.5)] },
        ];
        let mut a = Ambience::default();
        for _ in 0..3 * HEARD {
            a.tick(Some((4, &sounds)));
            assert!(a.tick >= 1 && a.tick < HEARD && a.on == [1., 0.]);
        }
        a.tick(None);
        assert!(a.quiet && a.on == [1., 0.]);
        a.tick(Some((4, &sounds)));
        assert!(!a.quiet);
        a.tick(Some((5, &sounds[1..])));
        assert_eq!((a.arena, a.tick, a.on.len()), (Some(5), 1, 1));
    }
}
