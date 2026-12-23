use world::SEA_LEVEL;

use crate::noise::{fractal2, hash, smoothstep};

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Biome {
    Islands,
    Plains,
    Desert,
    Canyon,
    Savanna,
    Jungle,
    Swamp,
    SequoiaForest,
    Mountains,
    /// Not on the surface: see `Realm`.
    Nether,
    End,
    /// Where the sequoias are the coldest.
    SnowyForest,
}

/// What comes from the clouds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fall {
    Nothing,
    Rain,
    Snow,
}

impl Biome {
    pub const ALL: [Self; 12] = [
        Self::Islands,
        Self::Plains,
        Self::Desert,
        Self::Canyon,
        Self::Savanna,
        Self::Jungle,
        Self::Swamp,
        Self::SequoiaForest,
        Self::Mountains,
        Self::Nether,
        Self::End,
        Self::SnowyForest,
    ];

    /// When it rains somewhere.
    pub fn fall(self, y: i32) -> Fall {
        /// A bit under the snow on the ground.
        const COLD: i32 = 125;
        match self {
            Self::Desert | Self::Canyon | Self::Savanna | Self::Nether | Self::End => Fall::Nothing,
            Self::SnowyForest => Fall::Snow,
            Self::Mountains if y > COLD => Fall::Snow,
            _ => Fall::Rain,
        }
    }
}

/// The climate each land biome likes: (biome, temperature, humidity).
const CLIMATES: [(Biome, f32, f32); 8] = [
    (Biome::Plains, 0.0, 0.0),
    (Biome::Desert, 0.45, -0.4),
    (Biome::Canyon, 0.0, -0.5),
    (Biome::Savanna, 0.5, 0.1),
    (Biome::Jungle, 0.4, 0.5),
    (Biome::Swamp, -0.05, 0.45),
    (Biome::SequoiaForest, -0.45, 0.3),
    (Biome::Mountains, -0.45, -0.25),
];
/// Under this temperature, sequoias are in the snow.
const COLDEST: f32 = -0.5;
/// Higher makes the border between two biomes thinner.
const SHARPNESS: f32 = 25.0;

#[derive(Clone, Copy)]
pub struct Surface {
    /// Height of the highest ground block.
    pub ground: i32,
    pub biome: Biome,
}

pub fn surface(seed: u32, x: i32, z: i32) -> Surface {
    let noise = |salt: u32, size: f64, octaves| {
        // The shift avoids the center of the world, where all noises are 0.
        let shift = salt as f64 * 17.31 + 0.5;
        let (x, z) = (x as f64 / size + shift, z as f64 / size - shift);
        fractal2(seed.wrapping_add(salt * 1013), x, z, octaves)
    };
    let temperature = noise(10, 620.0, 3) * 1.5;
    let humidity = noise(11, 620.0, 3) * 1.5;
    let sea = smoothstep(-0.12, -0.3, noise(12, 1100.0, 3));

    // Every biome takes part in the height, more or less depending on how much
    // it likes the climate. This is what makes borders smooth.
    let mut total = 0.0;
    let mut sum = 0.0;
    let mut best = (0.0, Biome::Plains);
    for (biome, likes_temperature, likes_humidity) in CLIMATES {
        let distance =
            (temperature - likes_temperature).powi(2) + (humidity - likes_humidity).powi(2);
        let weight = (-distance * SHARPNESS).exp() + 1e-9;
        total += weight;
        // Close to a border, a bit of luck decides: the two grounds mix.
        let luck = hash(seed ^ 14, x, biome as i32, z) as f32 / u32::MAX as f32;
        let weight = weight * (0.75 + 0.5 * luck);
        if weight > best.0 {
            best = (weight, biome);
        }
    }
    for (biome, likes_temperature, likes_humidity) in CLIMATES {
        let distance =
            (temperature - likes_temperature).powi(2) + (humidity - likes_humidity).powi(2);
        let weight = ((-distance * SHARPNESS).exp() + 1e-9) / total;
        // Too little to be seen: not worth the time.
        if weight > 0.002 {
            sum += weight * height(biome, &noise);
        }
    }
    let mut height = sum;
    if sea > 0.0 {
        height += (self::height(Biome::Islands, &noise) - height) * sea;
    }

    // Rivers follow the line where a noise is zero. It never ends, and winds.
    let river = noise(13, 560.0, 3).abs();
    let bed = SEA_LEVEL as f32 - 5.0;
    if height > bed {
        // High ground needs a wider valley, or it would be a wall.
        let valley = 0.09 + (height - bed) * 0.0035;
        height += (bed - height) * smoothstep(valley, 0.022, river);
    }
    // The same ground, only colder.
    let luck = hash(seed ^ 15, x, 0, z) as f32 / u32::MAX as f32;
    let biome = match best.1 {
        Biome::SequoiaForest if temperature + 0.03 * luck < COLDEST => Biome::SnowyForest,
        biome => biome,
    };
    Surface {
        ground: (height as i32).clamp(4, 220),
        biome: if sea > 0.5 { Biome::Islands } else { biome },
    }
}

fn height(biome: Biome, noise: &impl Fn(u32, f64, u32) -> f32) -> f32 {
    match biome {
        Biome::Islands => 46.0 + (noise(20, 130.0, 4) + 0.18).max(0.0) * 80.0,
        Biome::Plains => 71.0 + noise(21, 170.0, 4) * 11.0,
        // Long rounded dunes.
        Biome::Desert => 70.0 + (1.0 - noise(22, 70.0, 2).abs() * 2.0) * 7.0,
        Biome::Canyon => {
            // Flat floors with cliffs in between.
            let level = noise(23, 210.0, 4) * 1.4;
            let cliff = |at: f32| smoothstep(at - 0.035, at + 0.035, level);
            67.0 + cliff(-0.2) * 14.0 + cliff(-0.02) * 22.0 + cliff(0.2) * 20.0 + level * 4.0
        }
        Biome::Savanna => {
            let plateau = smoothstep(0.12, 0.2, noise(24, 260.0, 3));
            74.0 + noise(25, 150.0, 3) * 7.0 + plateau * 13.0
        }
        Biome::Jungle => 76.0 + noise(26, 90.0, 4) * 24.0,
        Biome::Nether | Biome::End => 0.0,
        Biome::Swamp => 64.6 + noise(27, 45.0, 3) * 4.0,
        Biome::SequoiaForest | Biome::SnowyForest => 84.0 + noise(28, 190.0, 4) * 28.0,
        Biome::Mountains => {
            // Folding the noise around zero turns smooth bumps into sharp ridges.
            let ridges = 1.0 - noise(29, 240.0, 5).abs() * 2.4;
            90.0 + ridges.max(0.0).powi(2) * 95.0 + noise(30, 60.0, 3) * 14.0
        }
    }
}
