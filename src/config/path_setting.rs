//! A path tracer's settings, one by one: a 3D flame's, and what every
//! view's have in common (`PathTraceConfig`), with the one setter of each.

use super::delta::{ConfigPath, ConfigValue};
use super::escape::PathTraceConfig;
use super::manager::ConfigError;

/// One setting of a [`PathTraceConfig`], but for the lens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathSetting {
    Samples,
    NoiseThreshold,
    Bounces,
    Environment,
    Denoise,
    Sky,
    Zenith,
    Studio,
    EnvironmentMap,
    EnvironmentRotation,
    EnvironmentHorizon,
    EnvironmentStars,
    EnvironmentBackdrop,
}

impl PathSetting {
    pub const ALL: [PathSetting; 13] = [
        PathSetting::Samples,
        PathSetting::NoiseThreshold,
        PathSetting::Bounces,
        PathSetting::Environment,
        PathSetting::Denoise,
        PathSetting::Sky,
        PathSetting::Zenith,
        PathSetting::Studio,
        PathSetting::EnvironmentMap,
        PathSetting::EnvironmentRotation,
        PathSetting::EnvironmentHorizon,
        PathSetting::EnvironmentStars,
        PathSetting::EnvironmentBackdrop,
    ];

    /// The same setting of an escape view's: its names are this one's too.
    pub(super) fn escape(self) -> ConfigPath {
        match self {
            PathSetting::Samples => ConfigPath::EscapePathSamples,
            PathSetting::NoiseThreshold => ConfigPath::EscapePathNoiseThreshold,
            PathSetting::Bounces => ConfigPath::EscapePathBounces,
            PathSetting::Environment => ConfigPath::EscapePathEnvironment,
            PathSetting::Denoise => ConfigPath::EscapePathDenoise,
            PathSetting::Sky => ConfigPath::EscapePathSky,
            PathSetting::Zenith => ConfigPath::EscapePathZenith,
            PathSetting::Studio => ConfigPath::EscapePathStudio,
            PathSetting::EnvironmentMap => ConfigPath::EscapePathEnvironmentMap,
            PathSetting::EnvironmentRotation => ConfigPath::EscapePathEnvironmentRotation,
            PathSetting::EnvironmentHorizon => ConfigPath::EscapePathEnvironmentHorizon,
            PathSetting::EnvironmentStars => ConfigPath::EscapePathEnvironmentStars,
            PathSetting::EnvironmentBackdrop => ConfigPath::EscapePathEnvironmentBackdrop,
        }
    }

    /// Its name in a track's or a script's key: `FlamePath.Samples`, as an
    /// escape view's is `Escape.Path.Samples`.
    pub(super) fn key(self) -> String {
        self.escape().to_string_key().replace("Escape.Path.", "")
    }

    /// Set it, within what it may be.
    pub(super) fn set(self, path: &mut PathTraceConfig, value: ConfigValue) -> Result<(), ConfigError> {
        let number = |value: ConfigValue, lo: f32, hi: f32| -> Result<f32, ConfigError> {
            let v: f32 = value.try_into()?;
            Ok(if v.is_finite() { v.clamp(lo, hi) } else { 0.0 })
        };
        match self {
            PathSetting::Samples => path.samples = u32::try_from(value)?.clamp(1, 65_536),
            PathSetting::NoiseThreshold => path.noise_threshold = number(value, 0.0, 64.0)?,
            PathSetting::Bounces => path.bounces = u32::try_from(value)?.min(16),
            PathSetting::Environment => path.environment = number(value, 0.0, 16.0)?,
            PathSetting::Denoise => path.denoise = value.try_into()?,
            PathSetting::Sky => path.sky_gradient = value.try_into()?,
            PathSetting::Zenith => path.zenith = <[f32; 3]>::try_from(value)?.map(|c| c.clamp(0.0, 1.0)),
            PathSetting::Studio => path.studio = value.try_into()?,
            PathSetting::EnvironmentMap => path.environment_map = value.try_into()?,
            PathSetting::EnvironmentRotation => path.environment_rotation = number(value, f32::MIN, f32::MAX)?.rem_euclid(360.0),
            PathSetting::EnvironmentHorizon => path.environment_horizon = number(value, -80.0, 80.0)?,
            PathSetting::EnvironmentStars => path.environment_stars = number(value, 0.0, 16.0)?,
            PathSetting::EnvironmentBackdrop => path.environment_backdrop = value.try_into()?,
        }
        Ok(())
    }

    pub(super) fn get(self, path: &PathTraceConfig) -> ConfigValue {
        match self {
            PathSetting::Samples => path.samples.into(),
            PathSetting::NoiseThreshold => path.noise_threshold.into(),
            PathSetting::Bounces => path.bounces.into(),
            PathSetting::Environment => path.environment.into(),
            PathSetting::Denoise => path.denoise.into(),
            PathSetting::Sky => path.sky_gradient.into(),
            PathSetting::Zenith => ConfigValue::ColorRgb(path.zenith),
            PathSetting::Studio => path.studio.into(),
            PathSetting::EnvironmentMap => ConfigValue::String(path.environment_map.clone()),
            PathSetting::EnvironmentRotation => path.environment_rotation.into(),
            PathSetting::EnvironmentHorizon => path.environment_horizon.into(),
            PathSetting::EnvironmentStars => path.environment_stars.into(),
            PathSetting::EnvironmentBackdrop => path.environment_backdrop.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{json_to_config_value, ConfigManager, FractalConfig};

    /// A flame's settings keep their keys, are set and read, animate as an
    /// escape view's do, and are saved in the flame's own block.
    #[test]
    fn a_flames_path_settings_round_trip() {
        let mut m = ConfigManager::new(FractalConfig::default());
        for s in PathSetting::ALL {
            let path = ConfigPath::FlamePath(s);
            let key = path.to_string_key();
            assert_eq!(ConfigPath::from_string_key(&key), Some(path.clone()), "{key}");
            let value = match m.get_value(&path).expect("get") {
                ConfigValue::UInt(_) => ConfigValue::UInt(3),
                ConfigValue::Float(_) => ConfigValue::Float(0.75),
                ConfigValue::Bool(b) => ConfigValue::Bool(!b),
                ConfigValue::String(_) => ConfigValue::String("sunflowers".into()),
                ConfigValue::ColorRgb(_) => ConfigValue::ColorRgb([0.1, 0.2, 0.3]),
                other => panic!("{key}: {other:?}"),
            };
            m.update_param(path.clone(), value.clone()).expect("set");
            assert_eq!(m.get_value(&path).expect("get"), value, "{key}");
            let tweens = |p| json_to_config_value(&serde_json::json!(0.5), p).is_some();
            assert_eq!(tweens(&path), tweens(&s.escape()), "{key}");
        }
        let c = m.config();
        assert_eq!((c.flame_path.samples, c.escape.path.samples), (3, PathTraceConfig::default().samples));
        assert_eq!(crate::config::by_name::path_named("flame_path.environment_map"), Some(ConfigPath::FlamePath(PathSetting::EnvironmentMap)));
        m.update_param(ConfigPath::FlameTier, ConfigValue::String("path_traced".into())).expect("set");
        assert_eq!(m.config().flame_tier, crate::config::escape::RenderTier::PathTraced);
    }
}
