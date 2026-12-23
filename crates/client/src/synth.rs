//! Makes all sounds and music from numbers: there are no audio files.

use std::f32::consts::TAU;

use world::Instrument;

/// Samples per second.
pub const RATE: f32 = 24_000.0;

/// What we hear up close, or from others with distance.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Break,
    Place,
    Pickup,
    Attack,
    Hurt,
    Groan,
    Hiss,
    Explosion,
    Step,
    Swim,
    Bleat,
    Bark,
    Moo,
    Oink,
    Cluck,
    Eat,
    Shoot,
    Thud,
    Rattle,
    Chirp,
    Warp,
    Moan,
    Snort,
    Squish,
    Roar,
    Hum,
    Cackle,
    Meow,
    Chime,
    Thunder,
}

struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mixed = (self.0 ^ (self.0 >> 15)).wrapping_mul(0x2c1b_3c6d);
        mixed ^ (mixed >> 13)
    }

    /// From -1 to 1.
    fn noise(&mut self) -> f32 {
        self.next() as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn below(&mut self, limit: usize) -> usize {
        self.next() as usize % limit
    }
}

/// Lets low sounds through. `strength` from 0 (nothing) to 1 (everything).
struct Muffle(f32);

impl Muffle {
    fn pass(&mut self, sample: f32, strength: f32) -> f32 {
        self.0 += (sample - self.0) * strength;
        self.0
    }
}

/// The highest peak of each effect. Those we hear all the time stay discreet.
fn loudness(effect: Effect) -> f32 {
    match effect {
        Effect::Step | Effect::Attack => 0.08,
        Effect::Swim
        | Effect::Pickup
        | Effect::Oink
        | Effect::Bark
        | Effect::Snort
        | Effect::Squish
        | Effect::Hum
        | Effect::Cackle
        | Effect::Meow
        | Effect::Chime
        | Effect::Cluck
        | Effect::Eat => 0.1,
        Effect::Shoot | Effect::Thud | Effect::Rattle | Effect::Chirp => 0.12,
        Effect::Place
        | Effect::Warp
        | Effect::Break
        | Effect::Bleat
        | Effect::Moo
        | Effect::Moan => 0.16,
        Effect::Hurt | Effect::Groan | Effect::Hiss | Effect::Thunder => 0.18,
        Effect::Roar => 0.3,
        Effect::Explosion => 0.4,
    }
}

pub fn effect(effect: Effect) -> Vec<f32> {
    let mut samples = raw_effect(effect);
    // Rounds off the harsh high sounds, twice for a steeper cut.
    for _ in 0..2 {
        let mut muffle = Muffle(0.0);
        for sample in &mut samples {
            *sample = muffle.pass(*sample, 0.3);
        }
    }
    let peak = samples.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    let gain = loudness(effect) / peak.max(1e-6);
    samples.iter_mut().for_each(|sample| *sample *= gain);
    samples
}

/// Of a note block. Each instrument has its own height and the way it fades.
pub fn note(instrument: Instrument, note: u8) -> Vec<f32> {
    const LOUDEST: f32 = 0.16;
    // How high the lowest note is, how fast it fades, and how much of the
    // tones above it there is.
    let (lowest, fading, bright) = match instrument {
        Instrument::Harp => (185.0, 5.0, 0.25),
        Instrument::Bass => (46.25, 5.0, 0.6),
        Instrument::Drum => (46.25, 18.0, 0.0),
        Instrument::Snare => (185.0, 20.0, 0.0),
        Instrument::Click => (740.0, 45.0, 0.0),
        Instrument::Bell => (740.0, 4.0, 0.2),
        Instrument::Flute => (370.0, 2.5, 0.08),
        Instrument::Guitar => (92.5, 4.0, 0.5),
        Instrument::Chime => (740.0, 2.5, 0.35),
    };
    let is_noisy = matches!(instrument, Instrument::Snare | Instrument::Click);
    let pitch = lowest * 2f32.powf(note.min(world::HIGHEST_NOTE) as f32 / 12.0);
    let (mut random, mut muffle) = (Random(note as u32 + 9), Muffle(0.0));
    let count = (RATE * 1.2) as usize;
    let mut samples: Vec<f32> = (0..count)
        .map(|i| {
            let t = i as f32 / RATE;
            let turn = |times: f32| (t * pitch * times * TAU).sin();
            // The high tones fade first.
            let high = bright * (-t * fading * 2.0).exp();
            let mut sound = turn(1.0) + turn(2.0) * high + turn(3.0) * high * 0.5;
            if is_noisy {
                sound = sound * 0.4 + muffle.pass(random.noise(), 0.35) * 1.5;
            }
            let ends = (t * 150.0).min((count - i) as f32 / 500.0).min(1.0);
            sound * (-t * fading).exp() * ends
        })
        .collect();
    let peak = samples.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    let gain = LOUDEST / peak.max(1e-6);
    samples.iter_mut().for_each(|sample| *sample *= gain);
    samples
}

/// Rain on the ground. It loops.
pub fn rain() -> Vec<f32> {
    const SECONDS: f32 = 5.0;
    /// The end fades into the start.
    const BLEND: usize = RATE as usize / 2;
    let mut random = Random(77);
    let (mut low, mut soft) = (Muffle(0.0), Muffle(0.0));
    let count = (SECONDS * RATE) as usize;
    let noise: Vec<f32> = (0..count + BLEND)
        .map(|_| {
            let noise = random.noise();
            soft.pass(noise - low.pass(noise, 0.02), 0.22)
        })
        .collect();
    let mut samples = noise[..count].to_vec();
    for i in 0..BLEND {
        let part = i as f32 / BLEND as f32;
        // Two noises together are quieter in the middle, without the roots.
        samples[i] = noise[i] * part.sqrt() + noise[count + i] * (1.0 - part).sqrt();
    }
    let peak = samples.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    samples.iter_mut().for_each(|sample| *sample /= peak);
    samples
}

fn raw_effect(effect: Effect) -> Vec<f32> {
    let mut random = Random(effect as u32 + 1);
    let mut muffle = Muffle(0.0);
    let mut turn = 0.0;
    // Calls a function with the time in seconds and the share already played.
    let mut play = |seconds: f32, sample: &mut dyn FnMut(f32, f32, &mut f32) -> f32| {
        let count = (seconds * RATE) as usize;
        (0..count)
            .map(|i| {
                let part = i as f32 / count as f32;
                // Fades at both ends, or we'd hear a click.
                let ends = (i as f32 / 200.0).min((count - i) as f32 / 500.0).min(1.0);
                sample(i as f32 / RATE, part, &mut turn) * ends
            })
            .collect::<Vec<f32>>()
    };
    // Adds up the frequency, so that it can change without a jump.
    let tone = |turn: &mut f32, frequency: f32| {
        *turn = (*turn + frequency / RATE) % 1.0;
        (*turn * TAU).sin()
    };
    match effect {
        Effect::Break => play(0.22, &mut |t, _, _| {
            let crackle = if (t * 34.0).fract() < 0.55 { 1.0 } else { 0.35 };
            muffle.pass(random.noise(), 0.3) * crackle * (-t * 13.0).exp() * 1.5
        }),
        Effect::Place => play(0.13, &mut |t, _, turn| {
            let thud = tone(turn, 150.0 - t * 500.0);
            (thud * 0.7 + muffle.pass(random.noise(), 0.25) * 0.6) * (-t * 26.0).exp()
        }),
        Effect::Pickup => play(0.12, &mut |_, part, turn| {
            tone(turn, 500.0 + part * 700.0) * (1.0 - part) * 0.35
        }),
        Effect::Attack => play(0.18, &mut |_, part, _| {
            let rise = 0.08 + 0.3 * (part * std::f32::consts::PI).sin();
            muffle.pass(random.noise(), rise) * (part * std::f32::consts::PI).sin() * 0.55
        }),
        Effect::Hurt => play(0.26, &mut |t, part, turn| {
            let voice = tone(turn, 220.0 - part * 90.0);
            voice * (-t * 8.0).exp()
        }),
        Effect::Groan => play(1.1, &mut |t, part, turn| {
            let voice = tone(turn, 88.0 + 14.0 * (t * 9.0).sin() - part * 24.0);
            let rough = voice.powi(3) + random.noise() * 0.2;
            muffle.pass(rough, 0.35) * (part * std::f32::consts::PI).sin() * 0.8
        }),
        Effect::Hiss => play(1.4, &mut |_, part, _| {
            let sample = random.noise();
            (sample - muffle.pass(sample, 0.4)) * (0.2 + part * 0.8) * 0.5
        }),
        Effect::Explosion => play(1.6, &mut |t, _, turn| {
            let boom = tone(turn, 62.0 * (-t * 1.6).exp() + 22.0);
            let blast = muffle.pass(random.noise(), 0.03 + 0.4 * (-t * 7.0).exp());
            (boom * 0.7 + blast * 1.6) * (-t * 2.8).exp()
        }),
        Effect::Bleat => play(0.7, &mut |t, part, turn| {
            // A voice that trembles.
            let voice = tone(turn, 330.0 - part * 50.0 + 12.0 * (t * 52.0).sin());
            let tremble = 0.7 + 0.3 * (t * 52.0).sin();
            let rich = voice * 0.6 + voice.powi(3) * 0.5;
            rich * tremble * (part * std::f32::consts::PI).sin()
        }),
        Effect::Moo => play(1.3, &mut |t, part, turn| {
            let swell = (part * std::f32::consts::PI).sin();
            let voice = tone(turn, 105.0 + 28.0 * swell + 2.0 * (t * 30.0).sin());
            (voice + voice.powi(3) * 0.6) * swell
        }),
        Effect::Bark => play(0.4, &mut |_, part, turn| {
            // Twice, the voice going down.
            let beat = (part * 2.0).fract();
            let voice = tone(turn, 300.0 - 130.0 * beat);
            let breath = muffle.pass(random.noise(), 0.25);
            (voice + breath * 0.5) * (beat * 30.0).min(1.0) * (-beat * 6.0).exp()
        }),
        Effect::Oink => play(0.4, &mut |t, part, turn| {
            // Two short grunts.
            let grunt = (part * std::f32::consts::TAU).sin().abs();
            let voice = tone(turn, 135.0 - 40.0 * (part * 2.0).fract());
            let snore = 0.6 + 0.4 * (t * 190.0).sin();
            muffle.pass(voice.powi(3) + random.noise() * 0.3, 0.4) * snore * grunt
        }),
        Effect::Cluck => play(0.34, &mut |_, part, turn| {
            let beat = (part * 3.0).fract();
            let voice = tone(turn, 520.0 + 160.0 * (1.0 - beat));
            voice * (-beat * 5.0).exp()
        }),
        Effect::Eat => play(0.28, &mut |_, part, _| {
            let bite = (part * 2.0).fract();
            muffle.pass(random.noise(), 0.22) * (-bite * 5.0).exp()
        }),
        Effect::Shoot => play(0.3, &mut |t, _, turn| {
            // The string, then the air.
            let string = tone(turn, 170.0 - t * 180.0) * (-t * 14.0).exp();
            string + muffle.pass(random.noise(), 0.3) * (-t * 9.0).exp() * 0.5
        }),
        Effect::Thud => play(0.16, &mut |t, _, turn| {
            let knock = tone(turn, 210.0 - t * 400.0);
            (knock + muffle.pass(random.noise(), 0.2)) * (-t * 28.0).exp()
        }),
        Effect::Rattle => play(0.7, &mut |t, part, turn| {
            // Bones that knock on each other.
            let beat = (t * 13.0 + (t * 5.0).sin() * 0.8).fract();
            tone(turn, 430.0 + 90.0 * (t * 31.0).sin()) * (-beat * 9.0).exp() * (1.0 - part)
        }),
        Effect::Chirp => play(0.6, &mut |t, part, turn| {
            let voice = tone(turn, 240.0 - part * 70.0);
            let buzz = 0.5 + 0.5 * (t * 160.0).sin();
            let air = muffle.pass(random.noise(), 0.4);
            (voice * 0.6 + air * 0.6) * buzz * (part * std::f32::consts::PI).sin()
        }),
        Effect::Moan => play(1.2, &mut |t, part, turn| {
            // High and sad, like a cat far away.
            let swell = (part * std::f32::consts::PI).sin();
            let voice = tone(
                turn,
                420.0 + 90.0 * swell - 120.0 * part + 9.0 * (t * 34.0).sin(),
            );
            (voice * 0.8 + voice.powi(3) * 0.2) * swell
        }),
        Effect::Chime => play(0.5, &mut |t, _, turn| {
            let bell = tone(turn, 1046.0) * 0.7 + (t * 2093.0 * std::f32::consts::TAU).sin() * 0.2;
            bell * (-t * 9.0).exp() * (t * 200.0).min(1.0)
        }),
        // Four short laughs, lower and lower.
        Effect::Cackle => play(0.72, &mut |t, _, turn| {
            let laugh = (t / 0.18).floor();
            let part = t / 0.18 - laugh;
            let pitch = 330.0 - laugh * 28.0 - part * 60.0;
            let voice = tone(turn, pitch);
            (voice + voice.powi(3) * 0.4) * (part * std::f32::consts::PI).sin().powi(2)
        }),
        Effect::Thunder => play(3.6, &mut |t, part, _| {
            // Far away, rolling in waves.
            let rumble = muffle.pass(random.noise(), 0.025);
            let waves = 0.6 + 0.4 * (t * 5.0 + 2.0 * (t * 2.3).sin()).sin();
            rumble * waves * (part * 14.0).min(1.0) * (1.0 - part).powf(1.5)
        }),
        Effect::Meow => play(0.55, &mut |_, part, turn| {
            // The voice rises, then the mouth closes.
            let rise = (part * 2.2).min(1.0) - (part - 0.45).max(0.0) * 1.3;
            let voice = tone(turn, 390.0 + 190.0 * rise);
            let open = (part * std::f32::consts::PI).sin();
            (voice + (voice * 2.5).sin() * 0.5 * open) * open
        }),
        Effect::Hum => play(0.45, &mut |t, part, turn| {
            // "Hrmm", through the nose.
            let voice = tone(turn, 152.0 + 34.0 * (part * std::f32::consts::PI).sin());
            let nose = voice * 0.7 + (voice * 3.0).sin() * 0.25;
            nose * (0.85 + 0.15 * (t * 70.0).sin()) * (part * std::f32::consts::PI).sin()
        }),
        Effect::Roar => play(2.4, &mut |t, part, turn| {
            // From deep in the throat: a low voice that crackles.
            let voice = tone(turn, 74.0 + 34.0 * (part * 3.0).min(1.0) - 58.0 * part);
            let crackle = 0.55 + 0.45 * (t * 118.0 + 3.0 * (t * 9.0).sin()).sin();
            let air = muffle.pass(random.noise(), 0.22);
            let swell = (part * 9.0).min(1.0) * (1.0 - part).powf(0.8);
            (voice.powi(3) * 0.9 + voice * 0.3 + air * 0.9) * crackle * swell
        }),
        Effect::Snort => play(0.5, &mut |t, part, turn| {
            let grunt = (part * std::f32::consts::TAU).sin().abs();
            let voice = tone(turn, 92.0 - 22.0 * (part * 2.0).fract());
            let snore = 0.6 + 0.4 * (t * 150.0).sin();
            muffle.pass(voice.powi(3) + random.noise() * 0.35, 0.35) * snore * grunt
        }),
        Effect::Squish => play(0.28, &mut |t, part, turn| {
            let drop = tone(turn, 150.0 - 80.0 * part);
            let wet = muffle.pass(random.noise(), 0.12 + 0.1 * (t * 60.0).sin().abs());
            (drop * 0.6 + wet * 0.9) * (part * std::f32::consts::PI).sin()
        }),
        Effect::Warp => play(0.7, &mut |t, part, turn| {
            let voice = tone(turn, 180.0 + 260.0 * part + 30.0 * (t * 42.0).sin());
            voice * (part * std::f32::consts::PI).sin() * (1.0 - part * 0.6)
        }),
        Effect::Step => play(0.09, &mut |t, _, _| {
            muffle.pass(random.noise(), 0.16) * (-t * 38.0).exp() * 1.3
        }),
        Effect::Swim => play(0.5, &mut |t, part, _| {
            let gurgle = 0.05 + 0.05 * (t * 40.0).sin().abs();
            muffle.pass(random.noise(), gurgle) * (part * std::f32::consts::PI).sin() * 1.6
        }),
    }
}

/// What makes the music of a biome its own.
struct Style {
    /// Lowest note, in Hz.
    root: f32,
    /// Notes that sound well together, in semitones above the root.
    scale: &'static [i32],
    /// One chord per bar, as places in the scale.
    chords: [usize; 4],
    seconds_per_beat: f32,
    /// Share of beats with a note of the melody.
    density: f32,
    /// How long notes ring, in seconds.
    ring: f32,
    /// 0 is a pure sound like a flute, 1 a rich one like strings.
    richness: f32,
    nature: Nature,
}

/// The sound of the place, behind the notes.
enum Nature {
    Waves,
    Wind,
    Insects,
    Birds,
}

const MAJOR: &[i32] = &[0, 2, 4, 7, 9];
const MINOR: &[i32] = &[0, 3, 5, 7, 10];
const DESERT: &[i32] = &[0, 1, 4, 5, 7, 8, 11];
const DREAMY: &[i32] = &[0, 2, 4, 6, 7, 9, 11];
const STRANGE: &[i32] = &[0, 2, 3, 6, 7, 8];

/// In the same order as the biomes of the generator.
const STYLES: [Style; 12] = [
    // Islands
    Style {
        root: 196.0,
        scale: MAJOR,
        chords: [0, 3, 4, 2],
        seconds_per_beat: 0.62,
        density: 0.45,
        ring: 1.4,
        richness: 0.2,
        nature: Nature::Waves,
    },
    // Plains
    Style {
        root: 174.6,
        scale: MAJOR,
        chords: [0, 2, 3, 1],
        seconds_per_beat: 0.75,
        density: 0.4,
        ring: 2.2,
        richness: 0.3,
        nature: Nature::Birds,
    },
    // Desert
    Style {
        root: 146.8,
        scale: DESERT,
        chords: [0, 1, 0, 4],
        seconds_per_beat: 0.55,
        density: 0.5,
        ring: 0.9,
        richness: 0.8,
        nature: Nature::Wind,
    },
    // Canyon
    Style {
        root: 110.0,
        scale: MINOR,
        chords: [0, 0, 3, 2],
        seconds_per_beat: 0.95,
        density: 0.3,
        ring: 3.0,
        richness: 0.6,
        nature: Nature::Wind,
    },
    // Savanna
    Style {
        root: 164.8,
        scale: MAJOR,
        chords: [0, 4, 0, 3],
        seconds_per_beat: 0.4,
        density: 0.6,
        ring: 0.6,
        richness: 0.5,
        nature: Nature::Insects,
    },
    // Jungle
    Style {
        root: 138.6,
        scale: MINOR,
        chords: [0, 2, 4, 1],
        seconds_per_beat: 0.45,
        density: 0.55,
        ring: 0.7,
        richness: 0.4,
        nature: Nature::Birds,
    },
    // Swamp
    Style {
        root: 98.0,
        scale: STRANGE,
        chords: [0, 3, 1, 4],
        seconds_per_beat: 1.1,
        density: 0.3,
        ring: 2.6,
        richness: 0.7,
        nature: Nature::Insects,
    },
    // Sequoia forest
    Style {
        root: 130.8,
        scale: DREAMY,
        chords: [0, 4, 1, 5],
        seconds_per_beat: 0.9,
        density: 0.4,
        ring: 2.8,
        richness: 0.25,
        nature: Nature::Birds,
    },
    // Mountains
    Style {
        root: 116.5,
        scale: DREAMY,
        chords: [0, 3, 4, 0],
        seconds_per_beat: 1.0,
        density: 0.25,
        ring: 3.6,
        richness: 0.5,
        nature: Nature::Wind,
    },
    // Nether
    Style {
        root: 87.3,
        scale: STRANGE,
        chords: [0, 1, 0, 3],
        seconds_per_beat: 1.3,
        density: 0.22,
        ring: 3.8,
        richness: 0.6,
        nature: Nature::Wind,
    },
    // End
    Style {
        root: 98.0,
        scale: STRANGE,
        chords: [0, 4, 1, 5],
        seconds_per_beat: 1.7,
        density: 0.16,
        ring: 5.0,
        richness: 0.6,
        nature: Nature::Wind,
    },
    // Snowy forest
    Style {
        root: 146.8,
        scale: DREAMY,
        chords: [0, 2, 4, 1],
        seconds_per_beat: 1.2,
        density: 0.26,
        ring: 3.8,
        richness: 0.15,
        nature: Nature::Wind,
    },
];

const BEATS_PER_BAR: usize = 4;
const BARS: usize = 12;

/// A piece of music made to be repeated: its end leads to its beginning.
pub fn music(biome: u8) -> Vec<f32> {
    let index = biome as usize % STYLES.len();
    let style = &STYLES[index];
    let mut random = Random(index as u32 * 77 + 5);
    let beat = (style.seconds_per_beat * RATE) as usize;
    let mut song = vec![0.0; beat * BEATS_PER_BAR * BARS];
    let pitch = |step: usize| {
        let octave = (step / style.scale.len()) as i32;
        let semitones = style.scale[step % style.scale.len()] + 12 * octave;
        style.root * (semitones as f32 / 12.0).exp2()
    };
    let mut step = style.scale.len();
    for bar in 0..BARS {
        let start = bar * BEATS_PER_BAR * beat;
        let chord = style.chords[bar % style.chords.len()];
        let bar_seconds = BEATS_PER_BAR as f32 * style.seconds_per_beat;
        // A slow chord underneath, and its bass.
        for (note, volume) in [(chord, 0.07), (chord + 2, 0.055), (chord + 4, 0.045)] {
            add_note(&mut song, start, bar_seconds * 1.4, |t, part| {
                let swell = (part * std::f32::consts::PI).sin();
                timbre(pitch(note) * t, style.richness * 0.5) * swell * volume
            });
        }
        add_note(&mut song, start, bar_seconds, |t, part| {
            (pitch(chord) * 0.5 * t * TAU).sin() * (1.0 - part) * (t * 20.0).min(1.0) * 0.11
        });
        // The melody wanders up and down the scale, half a beat at a time.
        for half_beat in 0..BEATS_PER_BAR * 2 {
            let chance = if half_beat % 2 == 0 {
                style.density
            } else {
                style.density * 0.4
            };
            if random.next() as f32 / u32::MAX as f32 > chance {
                continue;
            }
            step = (step + random.below(5)).saturating_sub(2);
            step = step.clamp(style.scale.len() / 2, style.scale.len() * 5 / 2);
            // Rest on a note of the chord at the start of a bar.
            let note = if half_beat == 0 {
                chord + style.scale.len()
            } else {
                step
            };
            let volume = 0.13 + 0.04 * random.noise();
            add_note(
                &mut song,
                start + half_beat * beat / 2,
                style.ring,
                |t, part| {
                    let decay = (-t * 3.5 / style.ring).exp() * (1.0 - part);
                    timbre(pitch(note) * t, style.richness * 0.4)
                        * decay
                        * (t * 25.0).min(1.0)
                        * volume
                },
            );
        }
    }
    add_nature(&mut song, &style.nature, &mut random);
    song
}

/// What makes a disc its own.
struct Tune {
    root: f32,
    scale: &'static [i32],
    chords: [usize; 4],
    beats_per_bar: usize,
    seconds_per_beat: f32,
    ring: f32,
    richness: f32,
    has_drums: bool,
}

/// In the same order as `world::DISCS`.
const TUNES: [Tune; world::DISCS.len()] = [
    // Meadow
    Tune {
        root: 196.0,
        scale: MAJOR,
        chords: [0, 3, 1, 2],
        beats_per_bar: 4,
        seconds_per_beat: 0.5,
        ring: 1.1,
        richness: 0.2,
        has_drums: false,
    },
    // Waltz
    Tune {
        root: 174.6,
        scale: MAJOR,
        chords: [0, 2, 3, 1],
        beats_per_bar: 3,
        seconds_per_beat: 0.44,
        ring: 0.9,
        richness: 0.35,
        has_drums: false,
    },
    // Fair
    Tune {
        root: 146.8,
        scale: MINOR,
        chords: [0, 3, 4, 2],
        beats_per_bar: 4,
        seconds_per_beat: 0.36,
        ring: 0.6,
        richness: 0.4,
        has_drums: true,
    },
    // Night
    Tune {
        root: 130.8,
        scale: DREAMY,
        chords: [0, 4, 2, 5],
        beats_per_bar: 4,
        seconds_per_beat: 0.72,
        ring: 2.2,
        richness: 0.15,
        has_drums: false,
    },
];

/// Unlike the music of biomes, it has a melody that comes back, and an end.
pub fn disc(number: usize) -> Vec<f32> {
    const LOUDEST: f32 = 0.22;
    const BARS: usize = 4;
    /// Which of the two melodies each part of the song has.
    const PARTS: [usize; 8] = [0, 0, 1, 0, 1, 1, 0, 0];
    const SECONDS_OF_END: f32 = 3.0;
    let index = number % TUNES.len();
    let tune = &TUNES[index];
    let mut random = Random(index as u32 * 91 + 17);
    let beat = (tune.seconds_per_beat * RATE) as usize;
    let bar_length = beat * tune.beats_per_bar;
    let length = bar_length * BARS * PARTS.len() + (SECONDS_OF_END * RATE) as usize;
    let mut song = vec![0.0; length];
    let steps = tune.scale.len();
    let pitch = |step: usize| {
        let semitones = tune.scale[step % steps] + 12 * (step / steps) as i32;
        tune.root * (semitones as f32 / 12.0).exp2()
    };
    // When, in half beats, and how high. The second melody is higher.
    let melodies: [Vec<(usize, usize)>; 2] = std::array::from_fn(|melody| {
        let mut step = steps + melody * 2;
        let mut notes = Vec::new();
        for half in 0..BARS * tune.beats_per_bar * 2 {
            let (bar, inside) = (
                half / (tune.beats_per_bar * 2),
                half % (tune.beats_per_bar * 2),
            );
            // It rests at the end of the last bar.
            let is_rest = bar == BARS - 1 && inside > tune.beats_per_bar;
            let chance = if half % 2 == 0 { 78 } else { 34 };
            if inside == 0 {
                step = tune.chords[bar] + steps;
            } else if is_rest || random.below(100) >= chance {
                continue;
            } else {
                step = (step + random.below(5)).saturating_sub(2);
                step = step.clamp(steps / 2 + melody * 2, steps * 2 + melody * 2);
            }
            notes.push((half, step));
        }
        notes
    });
    for (part, melody) in PARTS.into_iter().enumerate() {
        let start = part * BARS * bar_length;
        for (half, step) in &melodies[melody] {
            add_note(&mut song, start + half * beat / 2, tune.ring, |t, part| {
                let fade = (-t * 3.0 / tune.ring).exp() * (1.0 - part) * (t * 60.0).min(1.0);
                timbre(pitch(*step) * t, tune.richness) * fade * 0.5
            });
        }
        for bar in 0..BARS {
            let chord = tune.chords[bar];
            for beat_number in 0..tune.beats_per_bar {
                let at = start + bar * bar_length + beat_number * beat;
                // The bass, then the chord: one, two, three.
                let is_bass = beat_number == 0 || beat_number == 2 && tune.beats_per_bar == 4;
                let notes: &[usize] = if is_bass { &[0] } else { &[2, 4] };
                for note in notes {
                    let lower = if is_bass { 0.5 } else { 1.0 };
                    let volume = if is_bass { 0.36 } else { 0.13 };
                    add_note(&mut song, at, tune.seconds_per_beat * 1.6, |t, part| {
                        let fade = (1.0 - part).powi(2) * (t * 50.0).min(1.0);
                        timbre(pitch(chord + note) * lower * t, tune.richness * 0.5) * fade * volume
                    });
                }
                if tune.has_drums {
                    let mut muffle = Muffle(0.0);
                    let hits: Vec<f32> = (0..beat / 2)
                        .map(|_| muffle.pass(random.noise(), 0.25))
                        .collect();
                    add_note(&mut song, at, tune.seconds_per_beat * 0.4, |t, part| {
                        let hit = hits[((t * RATE) as usize).min(hits.len() - 1)];
                        let skin = (TAU * 90.0 * t).sin() * if is_bass { 0.3 } else { 0.0 };
                        (hit * 0.35 + skin) * (-t * 22.0).exp() * (1.0 - part)
                    });
                }
            }
        }
    }
    let peak = song.iter().fold(0.0f32, |a, b| a.max(b.abs()));
    song.iter_mut()
        .for_each(|sample| *sample *= LOUDEST / peak.max(1e-6));
    song
}

/// `turns` is how many periods of the note have passed.
fn timbre(turns: f32, richness: f32) -> f32 {
    let angle = turns.fract() * TAU;
    angle.sin()
        + richness * (0.5 * (angle * 2.0).sin() + 0.33 * (angle * 3.0).sin())
        + richness * richness * 0.25 * (angle * 5.0).sin()
}

/// Notes that go past the end continue at the beginning.
fn add_note(song: &mut [f32], start: usize, seconds: f32, sample: impl Fn(f32, f32) -> f32) {
    let count = (seconds * RATE) as usize;
    let length = song.len();
    for i in 0..count {
        song[(start + i) % length] += sample(i as f32 / RATE, i as f32 / count as f32);
    }
}

fn add_nature(song: &mut [f32], nature: &Nature, random: &mut Random) {
    let length = song.len();
    let mut muffle = Muffle(0.0);
    match nature {
        Nature::Waves | Nature::Wind => {
            let (cycles, strength, volume) = match nature {
                Nature::Waves => (5.0, 0.12, 0.16),
                _ => (3.0, 0.025, 0.2),
            };
            for (i, sample) in song.iter_mut().enumerate() {
                // A whole number of cycles, for the loop.
                let part = i as f32 / length as f32;
                let gust = 0.5 - 0.5 * (part * cycles * TAU).cos();
                let second = 0.5 - 0.5 * (part * (cycles * 2.0 + 1.0) * TAU).cos();
                let level = 0.2 + 0.6 * gust + 0.2 * second;
                *sample += muffle.pass(random.noise(), strength * level) * level * volume;
            }
        }
        Nature::Insects => {
            for (i, sample) in song.iter_mut().enumerate() {
                let t = i as f32 / RATE;
                let pulse = ((t * 16.0).fract() < 0.4) as u8 as f32;
                let rest = ((t * 0.7).fract() < 0.55) as u8 as f32;
                *sample += (t.fract() * 2600.0 * TAU).sin() * pulse * rest * 0.004;
            }
        }
        Nature::Birds => {
            for _ in 0..length / (RATE as usize * 3) {
                let (start, base) = (random.below(length), 1900.0 + random.below(1300) as f32);
                for chirp in 0..2 + random.below(4) {
                    let at = start + chirp * RATE as usize / 7;
                    add_note(song, at, 0.09, |t, part| {
                        let sweep = base * t + 2600.0 * t * t;
                        (sweep.fract() * TAU).sin() * (part * std::f32::consts::PI).sin() * 0.012
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(samples: &[f32]) -> f32 {
        (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn effects_are_heard_and_never_too_loud() {
        use Effect::*;
        for (i, kind) in [
            Break, Place, Pickup, Attack, Hurt, Groan, Hiss, Explosion, Step, Swim, Bleat, Moo,
            Oink, Cluck, Eat, Shoot, Thud, Rattle, Chirp, Warp, Moan, Snort, Squish, Roar, Hum,
            Chime, Bark, Cackle, Meow, Thunder,
        ]
        .into_iter()
        .enumerate()
        {
            let samples = effect(kind);
            let loudest = samples.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!((0.07..0.41).contains(&loudest), "{i}: {loudest}");
            assert!(volume(&samples) > 0.005, "{i}");
        }
    }

    #[test]
    fn notes_are_heard_and_go_up() {
        let crossings = |samples: &[f32]| {
            samples
                .windows(2)
                .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
                .count()
        };
        for instrument in Instrument::ALL {
            for pitch in [0, 24] {
                let samples = note(instrument, pitch);
                assert!(volume(&samples) > 0.005, "{instrument:?}");
                assert!(samples.iter().all(|s| s.abs() <= 0.17));
            }
        }
        let [low, high] = [0, 12].map(|pitch| crossings(&note(Instrument::Harp, pitch)));
        assert!(high.abs_diff(low * 2) < 4, "{low} {high}");
    }

    #[test]
    fn discs_are_soft_songs_with_an_end() {
        let songs: Vec<Vec<f32>> = (0..TUNES.len()).map(disc).collect();
        for (i, song) in songs.iter().enumerate() {
            let loudest = song.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!((0.1..0.25).contains(&loudest), "{i}: {loudest}");
            assert!(song.len() as f32 / RATE > 40.0);
            let end = &song[song.len() - 500..];
            assert!(volume(song) > 0.02 && volume(end) < 0.001, "{i}");
            // No click: one sample is close to the next.
            let jump = song.windows(2).map(|two| (two[1] - two[0]).abs());
            assert!(jump.fold(0.0, f32::max) < 0.1, "{i}");
            assert!(songs[..i].iter().all(|other| other[..5000] != song[..5000]));
        }
    }

    #[test]
    fn every_biome_has_its_own_music_that_loops() {
        let songs: Vec<Vec<f32>> = (0..11).map(music).collect();
        for (i, song) in songs.iter().enumerate() {
            let loudest = song.iter().fold(0.0f32, |a, b| a.max(b.abs()));
            assert!((0.1..1.2).contains(&loudest), "{i}: {loudest}");
            // No click when it starts again.
            let jump = (song[0] - song[song.len() - 1]).abs();
            assert!(jump < 0.12, "{i}: {jump}");
            assert!(song.len() as f32 / RATE > 15.0);
            assert!(songs[..i].iter().all(|other| other[..5000] != song[..5000]));
        }
    }
}
