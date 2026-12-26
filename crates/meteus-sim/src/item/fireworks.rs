//! Firework item components, their network streams, legacy NBT and persistent HashOps.
use super::hash;
use mc_nbt::{Compound, Tag};
use mc_proto::buf::Writer;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum FireworkShape {
    #[default]
    SmallBall,
    LargeBall,
    Star,
    Creeper,
    Burst,
}

impl FireworkShape {
    pub fn name(self) -> &'static str {
        match self {
            Self::SmallBall => "small_ball",
            Self::LargeBall => "large_ball",
            Self::Star => "star",
            Self::Creeper => "creeper",
            Self::Burst => "burst",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FireworkExplosion {
    pub shape: FireworkShape,
    pub colors: Vec<i32>,
    pub fade_colors: Vec<i32>,
    pub trail: bool,
    pub twinkle: bool,
}

impl FireworkExplosion {
    pub(super) fn encode(&self, out: &mut Vec<u8>) {
        out.put_varint(self.shape as i32);
        out.put_varint(self.colors.len() as i32);
        for color in &self.colors {
            out.put_i32(*color);
        }
        out.put_varint(self.fade_colors.len() as i32);
        for color in &self.fade_colors {
            out.put_i32(*color);
        }
        out.put_bool(self.trail);
        out.put_bool(self.twinkle);
    }

    pub(super) fn legacy(&self) -> Compound {
        let mut tag = Compound::new();
        tag.insert("Type", self.shape as i8);
        tag.insert("Colors", Tag::IntArray(self.colors.clone()));
        tag.insert("FadeColors", Tag::IntArray(self.fade_colors.clone()));
        tag.insert("Trail", self.trail as i8);
        tag.insert("Flicker", self.twinkle as i8);
        tag
    }

    pub(super) fn hash(&self) -> u32 {
        let mut fields = vec![(hash::string("shape"), hash::string(self.shape.name()))];
        for (key, colors) in [("colors", &self.colors), ("fade_colors", &self.fade_colors)] {
            if !colors.is_empty() {
                fields.push((
                    hash::string(key),
                    hash::list(&colors.iter().map(|&color| hash::int(color)).collect::<Vec<_>>()),
                ));
            }
        }
        if self.trail {
            fields.push((hash::string("has_trail"), hash::boolean(true)));
        }
        if self.twinkle {
            fields.push((hash::string("has_twinkle"), hash::boolean(true)));
        }
        hash::map(fields)
    }
}

/// Vanilla permits at most 256 explosions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fireworks {
    pub flight_duration: u8,
    pub(super) explosions: Vec<FireworkExplosion>,
}

impl Fireworks {
    pub fn new(flight_duration: u8, explosions: Vec<FireworkExplosion>) -> Result<Self, &'static str> {
        if explosions.len() > 256 {
            return Err("a firework supports at most 256 explosions");
        }
        Ok(Self {
            flight_duration,
            explosions,
        })
    }

    pub fn explosions(&self) -> &[FireworkExplosion] {
        &self.explosions
    }

    pub(super) fn encode(&self, out: &mut Vec<u8>) {
        out.put_varint(self.flight_duration as i32);
        out.put_varint(self.explosions.len() as i32);
        for explosion in &self.explosions {
            explosion.encode(out);
        }
    }

    pub(super) fn legacy(&self) -> Compound {
        let mut tag = Compound::new();
        tag.insert("Flight", self.flight_duration as i8);
        if !self.explosions.is_empty() {
            let explosions: mc_nbt::List = self
                .explosions
                .iter()
                .map(|explosion| Tag::Compound(explosion.legacy()))
                .collect();
            tag.insert("Explosions", explosions);
        }
        tag
    }

    pub(super) fn hash(&self) -> u32 {
        let mut fields = Vec::new();
        if self.flight_duration != 0 {
            fields.push((
                hash::string("flight_duration"),
                hash::byte(self.flight_duration as i8),
            ));
        }
        if !self.explosions.is_empty() {
            fields.push((
                hash::string("explosions"),
                hash::list(
                    &self
                        .explosions
                        .iter()
                        .map(FireworkExplosion::hash)
                        .collect::<Vec<_>>(),
                ),
            ));
        }
        hash::map(fields)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn firework_constructor_preserves_vanillas_explosion_limit() {
        assert_eq!(
            Fireworks::new(255, vec![FireworkExplosion::default(); 256])
                .unwrap()
                .explosions()
                .len(),
            256
        );
        assert!(Fireworks::new(1, vec![FireworkExplosion::default(); 257]).is_err());
    }
}
