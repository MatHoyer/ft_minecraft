use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, mpsc},
    thread,
};

use cpal::{
    FromSample, SampleFormat, SizedSample, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use glam::{DVec3, IVec3, Vec3};

use world::Instrument;

use crate::synth::{self, Effect, RATE};

/// Sounds can't be heard further than this, in blocks.
const HEARING: f64 = 40.0;
const MUSIC_VOLUME: f32 = 0.2;
/// Under everything else.
const RAIN_VOLUME: f32 = 0.055;
const SECONDS_OF_FADE: f32 = 4.0;
const MAX_VOICES: usize = 48;

type Samples = Arc<Vec<f32>>;

/// Plays sounds and music. Silent if there is no sound card.
pub struct Audio {
    mixer: Arc<Mutex<Mixer>>,
    effects: HashMap<Effect, Samples>,
    /// Music takes a moment to make: it is done in the background.
    composer: mpsc::Sender<Order>,
    /// Stops playing when dropped.
    _stream: Option<cpal::Stream>,
}

/// Music to make.
enum Order {
    Biome(u8),
    /// For the jukebox there.
    Disc(usize, IVec3),
}

/// Shared with the thread of the sound card.
struct Mixer {
    ears: DVec3,
    right: DVec3,
    voices: Vec<Voice>,
    /// What each jukebox should play.
    discs: HashMap<IVec3, usize>,
    /// The music of the biome leaves room for that of a jukebox.
    is_disc_near: bool,
    songs: Vec<Song>,
    biome: Option<u8>,
    rain: Song,
    /// How loud it should be, up to 1.
    wanted_rain: f32,
}

struct Voice {
    samples: Samples,
    /// Where we are in the samples.
    progress: f32,
    /// None for our own sounds.
    position: Option<DVec3>,
    volume: f32,
    /// The jukebox it comes from.
    jukebox: Option<IVec3>,
}

struct Song {
    biome: u8,
    samples: Samples,
    progress: f32,
    /// Goes up while its biome is the current one, down otherwise.
    volume: f32,
}

impl Audio {
    pub fn new() -> Self {
        let mixer = Arc::new(Mutex::new(Mixer {
            ears: DVec3::ZERO,
            right: DVec3::X,
            voices: Vec::new(),
            discs: HashMap::new(),
            is_disc_near: false,
            songs: Vec::new(),
            biome: None,
            rain: no_rain(),
            wanted_rain: 0.0,
        }));
        // Tests are silent.
        let stream = (!cfg!(test))
            .then(|| open_stream(mixer.clone()))
            .and_then(|stream| {
                stream
                    .inspect_err(|error| log::warn!("no sound: {error}"))
                    .ok()
            });
        let (composer, orders) = mpsc::channel::<Order>();
        let output = mixer.clone();
        let is_silent = stream.is_none();
        thread::spawn(move || {
            while let Ok(order) = orders.recv() {
                if is_silent {
                    continue;
                }
                let biome = match order {
                    Order::Biome(biome) => biome,
                    Order::Disc(disc, place) => {
                        let samples = Arc::new(synth::disc(disc));
                        lock(&output).start_disc(disc, place, samples);
                        continue;
                    }
                };
                let samples = Arc::new(synth::music(biome));
                lock(&output).songs.push(Song {
                    biome,
                    samples,
                    progress: 0.0,
                    volume: 0.0,
                });
            }
        });
        Self {
            mixer,
            effects: HashMap::new(),
            composer,
            _stream: stream,
        }
    }

    /// Slowly changes the music.
    pub fn enter_biome(&mut self, biome: u8) {
        let mut mixer = lock(&self.mixer);
        mixer.biome = Some(biome);
        // Otherwise it is still fading out: it will come back.
        if !mixer.songs.iter().any(|song| song.biome == biome) {
            let _ = self.composer.send(Order::Biome(biome));
        }
    }

    /// How loud it is now, up to 1.
    pub fn rain(&self, volume: f32) {
        if self._stream.is_none() {
            return;
        }
        let mut mixer = lock(&self.mixer);
        mixer.wanted_rain = volume;
        if volume > 0.0 && mixer.rain.samples.is_empty() {
            // It takes a moment, and the sound card waits for the mixer.
            drop(mixer);
            let samples = Arc::new(synth::rain());
            lock(&self.mixer).rain.samples = samples;
        }
    }

    pub fn listen_from(&self, ears: DVec3, look: Vec3) {
        let mut mixer = lock(&self.mixer);
        mixer.ears = ears;
        mixer.right = look.as_dvec3().cross(DVec3::Y).normalize_or_zero();
    }

    /// `position` is None for sounds we make ourselves.
    pub fn play(&mut self, effect: Effect, position: Option<DVec3>, volume: f32) {
        if self._stream.is_none() {
            return;
        }
        let samples = self
            .effects
            .entry(effect)
            .or_insert_with(|| Arc::new(synth::effect(effect)))
            .clone();
        self.add_voice(samples, position, volume);
    }

    /// Of a note block.
    pub fn play_note(&mut self, note: u8, instrument: u8, position: DVec3) {
        let instrument = Instrument::ALL.get(instrument as usize);
        if let Some(instrument) = instrument.filter(|_| self._stream.is_some()) {
            let samples = Arc::new(synth::note(*instrument, note));
            self.add_voice(samples, Some(position), 0.9);
        }
    }

    /// What the jukebox there plays from now on.
    pub fn play_disc(&mut self, place: IVec3, disc: Option<usize>) {
        let mut mixer = lock(&self.mixer);
        mixer.stop_disc(place);
        if let Some(disc) = disc {
            mixer.discs.insert(place, disc);
            let _ = self.composer.send(Order::Disc(disc, place));
        }
    }

    fn add_voice(&mut self, samples: Samples, position: Option<DVec3>, volume: f32) {
        let mut mixer = lock(&self.mixer);
        if mixer.voices.len() < MAX_VOICES {
            mixer.voices.push(Voice {
                samples,
                progress: 0.0,
                position,
                volume,
                jukebox: None,
            });
        }
    }
}

fn no_rain() -> Song {
    Song {
        biome: 0,
        samples: Samples::default(),
        progress: 0.0,
        volume: 0.0,
    }
}

/// If a thread crashed while holding it, the sounds are still fine to use.
fn lock(mixer: &Mutex<Mixer>) -> MutexGuard<'_, Mixer> {
    mixer.lock().unwrap_or_else(|error| error.into_inner())
}

impl Mixer {
    fn stop_disc(&mut self, place: IVec3) {
        self.discs.remove(&place);
        self.voices.retain(|voice| voice.jukebox != Some(place));
    }

    /// Unless it was taken out while we made its music.
    fn start_disc(&mut self, disc: usize, place: IVec3, samples: Samples) {
        if self.discs.get(&place) != Some(&disc) {
            return;
        }
        // Taken out and put back quickly: only once.
        self.voices.retain(|voice| voice.jukebox != Some(place));
        self.voices.push(Voice {
            samples,
            progress: 0.0,
            position: Some(place.as_dvec3() + 0.5),
            volume: 1.0,
            jukebox: Some(place),
        });
    }

    /// The next sample for the left and right ears.
    fn next(&mut self, rate: f32) -> [f32; 2] {
        let speed = RATE / rate;
        let mut ears = [0.0; 2];
        for song in &mut self.songs {
            let wanted = if Some(song.biome) == self.biome && !self.is_disc_near {
                1.0
            } else {
                0.0
            };
            let step = 1.0 / (SECONDS_OF_FADE * rate);
            song.volume += (wanted - song.volume).clamp(-step, step);
            let sample = read(&song.samples, song.progress) * song.volume * MUSIC_VOLUME;
            song.progress = (song.progress + speed) % song.samples.len() as f32;
            ears = ears.map(|ear| ear + sample);
        }
        let rain = &mut self.rain;
        if !rain.samples.is_empty() {
            let step = 1.0 / rate;
            rain.volume += (self.wanted_rain - rain.volume).clamp(-step, step);
            let sample = read(&rain.samples, rain.progress) * rain.volume * RAIN_VOLUME;
            rain.progress = (rain.progress + speed) % rain.samples.len() as f32;
            ears = ears.map(|ear| ear + sample);
        }
        for voice in &mut self.voices {
            let sample = read(&voice.samples, voice.progress) * voice.volume;
            voice.progress += speed;
            let [left, right] = voice
                .position
                .map_or([1.0; 2], |position| gains(position - self.ears, self.right));
            ears = [ears[0] + sample * left, ears[1] + sample * right];
        }
        // Never above 1, without cutting loud moments sharply.
        ears.map(f32::tanh)
    }

    fn forget_finished(&mut self) {
        self.voices
            .retain(|voice| voice.progress < voice.samples.len() as f32);
        let ears = self.ears;
        self.is_disc_near = self.voices.iter().any(|voice| {
            let place = voice.position.filter(|_| voice.jukebox.is_some());
            place.is_some_and(|place| place.distance(ears) < HEARING)
        });
        let biome = self.biome;
        self.songs
            .retain(|song| song.volume > 0.0 || Some(song.biome) == biome);
    }
}

/// Reads between two samples.
fn read(samples: &[f32], progress: f32) -> f32 {
    let index = progress as usize;
    let at = |index: usize| samples.get(index).copied().unwrap_or(0.0);
    at(index) + (at(index + 1) - at(index)) * progress.fract()
}

/// How loud a sound is in each ear: less when far, more on its side.
fn gains(from_ears: DVec3, right: DVec3) -> [f32; 2] {
    let distance = from_ears.length();
    let closeness = (1.0 - distance / HEARING).max(0.0).powi(2);
    // Up close, both ears hear the same.
    let side = from_ears.dot(right) / (distance + 1.0);
    [1.0 - side.max(0.0) * 0.7, 1.0 + side.min(0.0) * 0.7].map(|gain| (gain * closeness) as f32)
}

fn open_stream(mixer: Arc<Mutex<Mixer>>) -> Result<cpal::Stream, Box<dyn std::error::Error>> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no sound card")?;
    let config = device.default_output_config()?;
    let format = config.sample_format();
    let config = config.into();
    let stream = match format {
        SampleFormat::F32 => run::<f32>(&device, config, mixer),
        SampleFormat::I16 => run::<i16>(&device, config, mixer),
        SampleFormat::I32 => run::<i32>(&device, config, mixer),
        SampleFormat::U8 => run::<u8>(&device, config, mixer),
        SampleFormat::U16 => run::<u16>(&device, config, mixer),
        _ => return Err(format!("unknown sound format {format}").into()),
    }?;
    stream.play()?;
    Ok(stream)
}

fn run<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    mixer: Arc<Mutex<Mixer>>,
) -> Result<cpal::Stream, cpal::Error> {
    let rate = config.sample_rate as f32;
    let channels = config.channels as usize;
    device.build_output_stream(
        config,
        move |output: &mut [T], _: &cpal::OutputCallbackInfo| {
            let mut mixer = lock(&mixer);
            for frame in output.chunks_mut(channels) {
                let [left, right] = mixer.next(rate);
                match frame {
                    [only] => *only = T::from_sample((left + right) / 2.0),
                    [a, b, others @ ..] => {
                        *a = T::from_sample(left);
                        *b = T::from_sample(right);
                        others.fill(T::from_sample(0.0));
                    }
                    [] => {}
                }
            }
            mixer.forget_finished();
        },
        |error| log::warn!("sound: {error}"),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_sounds_are_quiet_and_come_from_their_side() {
        let at = |x: f64| gains(DVec3::X * x, DVec3::X);
        let [left, right] = at(5.0);
        assert!(right > left && left > 0.0);
        assert!(at(-5.0)[0] > at(-5.0)[1]);
        assert!(at(20.0)[1] < right);
        assert_eq!(at(HEARING + 1.0), [0.0; 2]);
        assert_eq!(at(0.0), [1.0; 2]);
    }

    #[test]
    fn a_disc_stops_when_it_is_taken_out() {
        let mut mixer = Mixer {
            ears: DVec3::ZERO,
            right: DVec3::X,
            voices: Vec::new(),
            discs: HashMap::new(),
            is_disc_near: false,
            songs: Vec::new(),
            biome: None,
            rain: no_rain(),
            wanted_rain: 0.0,
        };
        let samples = Arc::new(vec![0.5; 5000]);
        let (near, far) = (IVec3::X * 4, IVec3::X * 400);
        mixer.start_disc(1, near, samples.clone());
        assert!(mixer.voices.is_empty(), "taken out before it was ready");
        for (place, is_heard) in [(far, false), (near, true)] {
            mixer.discs.insert(place, 1);
            mixer.start_disc(1, place, samples.clone());
            mixer.start_disc(1, place, samples.clone());
            mixer.forget_finished();
            assert_eq!(mixer.is_disc_near, is_heard);
        }
        assert_eq!(mixer.voices.len(), 2);
        mixer.stop_disc(near);
        mixer.forget_finished();
        assert!(mixer.voices.len() == 1 && !mixer.is_disc_near);
    }

    #[test]
    fn music_fades_from_one_biome_to_the_next() {
        let song = |biome, volume| Song {
            biome,
            samples: Arc::new(vec![0.5; 100]),
            progress: 0.0,
            volume,
        };
        let mut mixer = Mixer {
            ears: DVec3::ZERO,
            right: DVec3::X,
            voices: Vec::new(),
            discs: HashMap::new(),
            is_disc_near: false,
            songs: vec![song(1, 1.0), song(2, 0.0)],
            biome: Some(2),
            rain: no_rain(),
            wanted_rain: 0.0,
        };
        let half = (SECONDS_OF_FADE * 0.5 * 1000.0) as u32;
        for _ in 0..half {
            mixer.next(1000.0);
        }
        mixer.forget_finished();
        assert!((mixer.songs[0].volume - 0.5).abs() < 0.01);
        assert!((mixer.songs[1].volume - 0.5).abs() < 0.01);
        for _ in 0..half + 10 {
            mixer.next(1000.0);
        }
        mixer.forget_finished();
        assert_eq!(mixer.songs.len(), 1);
        assert_eq!(mixer.songs[0].biome, 2);
    }
}
