//! Overworld daylight from 1.21.11's gameplay/sky_light_level timeline track.
use std::path::Path;

pub struct Daylight {
    period: i64,
    keyframes: Vec<(i64, f32)>,
}

impl Daylight {
    pub fn load(data_dir: &Path) -> Result<Self, String> {
        let path = mc_data::reference_dir(data_dir).join("data/minecraft/timeline/day.json");
        let data: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?,
        )
        .map_err(|error| error.to_string())?;
        let period = data["period_ticks"]
            .as_i64()
            .filter(|&ticks| ticks > 0)
            .ok_or("day timeline has no positive period")?;
        let track = &data["tracks"]["minecraft:gameplay/sky_light_level"];
        if track["modifier"].as_str() != Some("multiply")
            || track["ease"].as_str().is_some_and(|ease| ease != "linear")
        {
            return Err("daylight track requires the vanilla linear multiply track".into());
        }
        let mut keyframes = Vec::new();
        for keyframe in track["keyframes"].as_array().ok_or("daylight has no keyframes")? {
            let ticks = keyframe["ticks"]
                .as_i64()
                .ok_or("invalid daylight keyframe tick")?;
            let value = keyframe["value"]
                .as_f64()
                .ok_or("invalid daylight keyframe value")? as f32;
            if !(0..period).contains(&ticks)
                || !(0.0..=1.0).contains(&value)
                || keyframes.last().is_some_and(|&(last, _)| last >= ticks)
            {
                return Err("invalid daylight keyframe order or range".into());
            }
            keyframes.push((ticks, value));
        }
        if keyframes.is_empty() {
            return Err("daylight has no keyframes".into());
        }
        Ok(Self { period, keyframes })
    }

    /// `Level.updateSkyBrightness`, dry overworld; uses f32 interpolation like vanilla.
    pub fn sky_darkness(&self, day_time: i64) -> u8 {
        let tick = day_time.rem_euclid(self.period);
        let next = self.keyframes.partition_point(|&(time, _)| time <= tick);
        let (from, to) = if next == 0 {
            let &(time, value) = self.keyframes.last().unwrap();
            ((time - self.period, value), self.keyframes[0])
        } else if next == self.keyframes.len() {
            let (time, value) = self.keyframes[0];
            (self.keyframes[next - 1], (time + self.period, value))
        } else {
            (self.keyframes[next - 1], self.keyframes[next])
        };
        let fraction = (tick - from.0) as f32 / (to.0 - from.0) as f32;
        let level = 15.0 * (from.1 + fraction * (to.1 - from.1));
        (15.0 - level) as u8
    }

    pub fn brightness(&self, day_time: i64, sky: u8, block: u8) -> u8 {
        sky.saturating_sub(self.sky_darkness(day_time)).max(block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entire_day_matches_vanilla_timeline_sampler() {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
        let daylight = Daylight::load(&data).unwrap();
        let oracle: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(mc_data::reference_dir(&data).join("extracted/daylight_vectors.json"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(daylight.period, oracle["period_ticks"].as_i64().unwrap());
        let darkness: Vec<_> = (0..daylight.period)
            .map(|tick| daylight.sky_darkness(tick))
            .collect();
        assert_eq!(
            crc32c::crc32c(&darkness) as u64,
            oracle["sky_darkness_crc32c"].as_u64().unwrap()
        );
        for (tick, value) in oracle["samples"].as_object().unwrap() {
            let tick: i64 = tick.parse().unwrap();
            assert_eq!(daylight.sky_darkness(tick) as u64, value.as_u64().unwrap());
            assert_eq!(
                daylight.sky_darkness(tick + daylight.period),
                daylight.sky_darkness(tick)
            );
            assert_eq!(
                daylight.sky_darkness(tick - daylight.period),
                daylight.sky_darkness(tick)
            );
        }
        assert_eq!(daylight.brightness(6000, 15, 0), 15);
        assert_eq!(daylight.brightness(18000, 15, 0), 4);
        assert_eq!(daylight.brightness(18000, 15, 12), 12);
        assert_eq!(daylight.brightness(18000, 3, 0), 0);
    }
}
