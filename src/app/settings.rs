//! Game Settings: LARP's video controls, grouped by how they affect the picture.

use super::{Action, App, MenuRow, PickFor, short};
use crate::style::{Control, Event, shown, title_case};
use launcher::runtime::larp::{
    env,
    ini::{self, Doc, Item, Kind},
};
use launcher::runtime::Runtime;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

#[derive(Default)]
pub(super) struct Settings {
    path: Option<PathBuf>,
    modified: Option<SystemTime>,
    doc: Doc,
    game_values: HashMap<String, String>,
    game_values_modified: Option<SystemTime>,
    problem: Option<String>,
    looked: Option<Instant>,
}
impl Settings {
    /// Reads the file again when it changed, looking once a second.
    pub(super) fn refresh(&mut self, data_home: &Path) {
        if self
            .looked
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.looked = Some(Instant::now());
        let path = env::find_settings(data_home);
        let modified = path
            .as_ref()
            .and_then(|p| p.metadata().ok()?.modified().ok());
        let game_xml = path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.join("storage/settings/settings.xml"));
        let game_values_modified = game_xml
            .as_ref()
            .and_then(|p| p.metadata().ok()?.modified().ok());
        if path == self.path
            && modified == self.modified
            && game_values_modified == self.game_values_modified
            && (path.is_some() || self.problem.is_some())
        {
            return;
        }
        (self.path, self.modified) = (path, modified);
        self.game_values_modified = game_values_modified;
        self.game_values = game_xml
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map(|xml| parse_game_values(&xml))
            .unwrap_or_default();
        let read = match &self.path {
            None => Err(format!(
                "No game settings under {} yet. Start the game once to create them.",
                short(data_home)
            )),
            Some(path) => std::fs::read(path)
                .map_err(anyhow_text)
                .and_then(|bytes| ini::parse(&bytes).map_err(anyhow_text))
                .map_err(|error| format!("{}: {error}", short(path))),
        };
        (self.doc, self.problem) = match read {
            Ok(doc) => (doc, None),
            Err(problem) => (Doc::default(), Some(problem)),
        };
    }

    pub(super) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The sections that have keys.
    pub(super) fn tabs(&self) -> Vec<String> {
        vec!["General".to_owned(), "Video".to_owned()]
    }

    pub(super) fn has_env(&self, var: &str) -> bool {
        self.doc
            .items
            .iter()
            .any(|item| item.env.as_deref() == Some(var))
    }
}

fn parse_game_values(xml: &str) -> HashMap<String, String> {
    let mut values = HashMap::new();
    for line in xml.lines() {
        let Some(start) = line.find('<') else {
            continue;
        };
        let Some(end) = line[start..].find('>') else {
            continue;
        };
        let tag = &line[start + 1..start + end];
        let Some((name, attrs)) = tag.split_once(' ') else {
            continue;
        };
        let Some(value_start) = attrs.find("value=\"") else {
            continue;
        };
        let value_start = value_start + "value=\"".len();
        let Some(value_end) = attrs[value_start..].find('"') else {
            continue;
        };
        values.insert(
            name.to_owned(),
            attrs[value_start..value_start + value_end].to_owned(),
        );
    }
    values
}

fn game_xml_element(key: &str) -> Option<&'static str> {
    match key {
        "gamma" => Some("gamma"),
        "frame_rate" => Some("frameRateLimit"),
        "motion_blur" => Some("motionBlur"),
        "motion_blur_limit" => Some("motionBlurLimit"),
        "motion_blur_scale" => Some("motionBlurScale"),
        "grass_lod" => Some("grassLod"),
        "object_detail_distance" => Some("lodScale"),
        "texture_distance_all" => Some("texLodScale_Global"),
        "texture_distance_high_mat" => Some("texLodScale_Mat_High"),
        "texture_distance_medium_mat" => Some("texLodScale_Mat_Med"),
        "texture_distance_low_mat" => Some("texLodScale_Mat_Low"),
        "texture_distance_buildings" => Some("texLodScale_Buildings"),
        "texture_distance_objects" => Some("texLodScale_Objects"),
        "texture_distance_hd_models" => Some("texLodScale_HD"),
        "texture_distance_lone_hd" => Some("texLodScale_OrphanHD"),
        "texture_distance_distant" => Some("texLodScale_LOD"),
        "texture_distance_far_1" => Some("texLodScale_SLOD1"),
        "texture_distance_far_2" => Some("texLodScale_SLOD2"),
        "texture_distance_far_3" => Some("texLodScale_SLOD3"),
        "texture_distance_far_4" => Some("texLodScale_SLOD4"),
        "vehicle_lod_bias" => Some("vehicleLodBias"),
        "vehicle_hd_count" => Some("vehicleHDCount"),
        "small_cull_threshold" => Some("smallCullThreshold"),
        "decoration_texture_shift" => Some("decorationResolutionShift"),
        "async_compute_enabled" => Some("asyncComputeEnabled"),
        "damage_models_enabled" => Some("damageModelsEnabled"),
        "directional_screen_space_shadow_quality" => Some("directionalScreenSpaceShadowQuality"),
        "water_reflection_res_x" => Some("waterReflectionResX"),
        "water_reflection_res_y" => Some("waterReflectionResY"),
        "water_reflection_ssr" => Some("waterReflectionSSR"),
        "world_height_shadow_quality" => Some("worldHeightShadowQuality"),
        "map_msaa" => Some("mapMSAA"),
        "vrs_enabled" => Some("vrsEnabled"),
        "texture_level_bias" => Some("manualMipBias"),
        _ => None,
    }
}

fn saved_game_value(item: &Item, values: &HashMap<String, String>) -> Option<String> {
    let raw = values.get(game_xml_element(&item.key)?)?;
    let raw_lower = raw.to_ascii_lowercase();
    if matches!(item.kind, Kind::Pick(_) | Kind::Slider(_))
        && (raw_lower == "true" || raw_lower == "false")
    {
        return Some(if raw_lower == "true" { "on" } else { "off" }.to_owned());
    }
    let number = raw.parse::<f64>().ok()?;
    let values = match &item.kind {
        Kind::Slider(choices) | Kind::Pick(choices) => choices,
        _ => return Some(raw.clone()),
    };
    if values
        .iter()
        .any(|choice| matches!(choice.as_str(), "low" | "medium" | "high" | "ultra"))
    {
        return match number as i32 {
            0 => Some("low".to_owned()),
            1 => Some("medium".to_owned()),
            2 => Some("high".to_owned()),
            3 => Some("ultra".to_owned()),
            _ => Some(raw.clone()),
        };
    }
    values
        .iter()
        .filter_map(|choice| choice.parse::<f64>().ok().map(|value| (choice, value)))
        .find(|(_, value)| (*value - number).abs() < 0.00001)
        .map(|(choice, _)| choice.clone())
        .or_else(|| Some(raw.trim_end_matches('0').trim_end_matches('.').to_owned()))
}

fn anyhow_text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn choices(item: &Item) -> Vec<String> {
    match &item.kind {
        Kind::Slider(c) => c.clone(),
        Kind::Pick(c) => c
            .iter()
            .filter(|value| !value.eq_ignore_ascii_case("default"))
            .cloned()
            .collect(),
        Kind::Folder => vec!["default".to_owned()],
        Kind::Unknown => Vec::new(),
    }
}

fn position(choices: &[String], value: &str) -> Option<usize> {
    choices.iter().position(|c| c.eq_ignore_ascii_case(value))
}

fn slider_axis(choices: &[String]) -> Vec<String> {
    let mut axis: Vec<_> = choices
        .iter()
        .filter(|value| !value.eq_ignore_ascii_case("default"))
        .cloned()
        .collect();
    axis.sort_by(|a, b| slider_number(a).total_cmp(&slider_number(b)));
    axis
}

fn slider_number(value: &str) -> f64 {
    match value.to_ascii_lowercase().as_str() {
        "off" | "none" => 0.0,
        _ => value
            .trim_end_matches(['x', '%'])
            .parse()
            .unwrap_or(f64::INFINITY),
    }
}

fn unknown_default_step(axis: &[String]) -> usize {
    axis.iter()
        .position(|value| value == "1")
        .unwrap_or(axis.len() / 2)
}

fn step_slider(axis: &[String], now: Option<usize>, by: i32) -> usize {
    now.map_or_else(
        || unknown_default_step(axis),
        |index| (index as i32 + by).clamp(0, axis.len() as i32 - 1) as usize,
    )
}

/// Explicit defaults documented in GPT-Next's settings definitions.
fn documented_default(key: &str) -> Option<&'static str> {
    match key {
        "upscaler_mode" => Some("performance"),
        "upscaler_sharpening" => Some("off"),
        "hud_placement" => Some("centered"),
        "hud_scale" => Some("100%"),
        "exposure" => Some("0.0"),
        "frame_generation" => Some("off"),
        "reflex" => Some("on"),
        "antilag2" => Some("off"),
        "texture_detail" => Some("full"),
        "nvapi_cvv" | "first_person" => Some("off"),
        "language" => Some("auto"),
        "vignette" => Some("on"),
        "motion_blur_limit" => Some("16"),
        "motion_blur_scale" => Some("1"),
        "gamma" => Some("15"),
        _ => None,
    }
}

fn group(section: &str) -> Option<&'static str> {
    match section {
        "untested" => Some("Untested"),
        "layer" => Some("Graphics Cache"),
        "general" => Some("Language"),
        _ => None,
    }
}

fn dead_game_setting(key: &str) -> bool {
    matches!(
        key,
        "desired_fps" | "graphics_quality_preset" | "texture_quality" | "sharpen_intensity"
    )
}

/// What is about playing rather than about the picture.
fn general_setting(key: &str) -> bool {
    matches!(
        key,
        "language" | "hud_placement" | "hud_scale" | "first_person"
    )
}

fn video_group(item: &Item) -> Option<&'static str> {
    if item.section == "untested" {
        return Some("Untested");
    }
    if item.section == "layer" {
        return Some("Graphics Cache");
    }
    match item.key.as_str() {
        "resolution" | "sync_interval" | "frame_rate" | "display_mode" => Some("Display"),
        "upscaler"
        | "upscaler_mode"
        | "upscaler_sharpening"
        | "upscaler_sharpener"
        | "ray_reconstruction"
        | "neural_rendering"
        | "neural_rendering_scale"
        | "dlss_preset"
        | "scaling_mode"
        | "taa" => Some("Upscaling"),
        "frame_generation" | "frame_generator" => Some("Frame Generation"),
        "reflex" | "antilag2" => Some("Latency"),
        "exposure" | "gamma" | "vignette" | "motion_blur" | "motion_blur_limit"
        | "motion_blur_scale" => Some("Picture"),
        "hud_placement" | "hud_scale" => Some("HUD"),
        "language" => Some("Language"),
        "first_person" => Some("Camera"),
        key if key.starts_with("texture_")
            || matches!(
                key,
                "people_texture_limit"
                    | "people_props_texture_limit"
                    | "vehicle_texture_limit"
                    | "weapon_texture_limit"
                    | "decoration_texture_shift"
            ) =>
        {
            Some("Textures / Memory")
        }
        _ => Some("Picture"),
    }
}

fn video_group_order(group: Option<&str>) -> usize {
    match group {
        Some("Language") => 0,
        Some("Display") => 0,
        Some("Upscaling") => 1,
        Some("Frame Generation") => 2,
        Some("Latency") => 3,
        Some("Picture") => 4,
        Some("HUD") => 5,
        Some("Camera") => 6,
        Some("Textures / Memory") => 7,
        Some("Graphics Cache") => 8,
        Some("Untested") => 9,
        _ => 0,
    }
}

fn video_row_order(action: &Action) -> usize {
    if matches!(action, Action::VodkaResolution) {
        return 0;
    }
    let key = match action {
        Action::Setting(key) => key.as_str(),
        Action::Launch(index) => env::LAUNCH_OPTIONS.get(*index).map_or("", |o| o.env),
        _ => "",
    };
    match key {
        "resolution" | "LARP_DISPLAY_MODE" => 0,
        "LARP_FRAME_RATE" | "frame_rate" => 1,
        "sync_interval" => 2,
        "upscaler" | "LARP_UPSCALER" => 0,
        "upscaler_mode" | "LARP_UPSCALER_SCALE" => 1,
        "upscaler_sharpening" => 2,
        "upscaler_sharpener" => 3,
        "dlss_preset" | "LARP_DLSS_PRESET" => 4,
        "ray_reconstruction" => 5,
        "neural_rendering" => 6,
        "neural_rendering_scale" => 7,
        "scaling_mode" => 8,
        "taa" => 9,
        "frame_generation" | "LARP_FRAME_GENERATION" => 0,
        "frame_generator" | "LARP_FRAME_GENERATOR" => 1,
        "reflex" | "LARP_REFLEX" => 0,
        "antilag2" | "LARP_ANTILAG2" => 1,
        "exposure" => 0,
        "gamma" => 1,
        "vignette" => 2,
        "motion_blur" => 3,
        "motion_blur_limit" => 4,
        "motion_blur_scale" => 5,
        "hud_placement" => 0,
        "hud_scale" => 1,
        "LARP_TEXTURE_DETAIL" | "texture_detail" => 0,
        _ => 100,
    }
}

fn hidden_setting(
    key: &str,
    generation: Option<&str>,
    upscaler: Option<&str>,
    motion_blur: Option<&str>,
) -> bool {
    (key == "frame_generator" && generation.is_some_and(|value| value.eq_ignore_ascii_case("off")))
        || (matches!(key, "upscaler_mode" | "upscaler_sharpening")
            && upscaler.is_some_and(|value| value.eq_ignore_ascii_case("off")))
        || (key == "dlss_preset"
            && !upscaler.is_some_and(|value| value.eq_ignore_ascii_case("dlss")))
        || (matches!(key, "motion_blur_limit" | "motion_blur_scale")
            && motion_blur.is_some_and(|value| {
                matches!(value.to_ascii_lowercase().as_str(), "off" | "false" | "0")
            }))
        || matches!(
            key,
            "desired_fps" | "graphics_quality_preset" | "texture_quality" | "sharpen_intensity"
        )
}

fn setting_value_from_env(key: &str, value: &str) -> Option<&'static str> {
    match (key, value) {
        ("texture_detail", "0") => Some("full"),
        ("texture_detail", "1") => Some("1 level down"),
        ("texture_detail", "2") => Some("2 levels down"),
        _ => None,
    }
}

fn setting_value_label(key: &str, value: &str) -> String {
    if key == "language" {
        return match value.to_ascii_lowercase().as_str() {
            "en" => "English".to_owned(),
            "de" => "German".to_owned(),
            "fr" => "French".to_owned(),
            "pl" => "Polish".to_owned(),
            "tr" => "Turkish".to_owned(),
            "zh-cn" => "Chinese (Simplified)".to_owned(),
            "zh-tw" => "Chinese (Traditional)".to_owned(),
            "es" => "Spanish".to_owned(),
            "pt-br" => "Portuguese (Brazil)".to_owned(),
            "ru" => "Russian".to_owned(),
            "it" => "Italian".to_owned(),
            "auto" => "System Language".to_owned(),
            _ => shown(value),
        };
    }
    if key == "resolution"
        && let Some((width, height)) = value.split_once('x')
    {
        return format!("{width} × {height}");
    }
    if key == "dlss_preset" {
        return match value.to_ascii_uppercase().as_str() {
            "A" | "B" | "C" | "D" | "E" | "F" => {
                format!("{} — CNN Model", value.to_ascii_uppercase())
            }
            "J" | "K" => format!("{} — Transformer Model", value.to_ascii_uppercase()),
            "L" | "M" => format!(
                "{} — 2nd-Generation Transformer",
                value.to_ascii_uppercase()
            ),
            "G" => "G — Unused Preset".to_owned(),
            "H" | "I" | "N" | "O" => format!("{} — Unspecified Preset", value.to_ascii_uppercase()),
            _ => shown(value),
        };
    }
    shown(value)
}

fn env_value_from_setting(key: &str, value: &str) -> String {
    match (key, value) {
        ("texture_detail", "full") => "0".to_owned(),
        ("texture_detail", "1 level down") => "1".to_owned(),
        ("texture_detail", "2 levels down") => "2".to_owned(),
        _ => value.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Settings, dead_game_setting, documented_default, env_value_from_setting, group,
        hidden_setting, parse_game_values, setting_value_from_env, setting_value_label,
        slider_axis, step_slider, unknown_default_step, video_group, video_row_order,
    };

    const FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/settings.ini");

    #[test]
    fn dlss_options_are_grouped_and_neural_resolution_follows_its_parent() {
        let doc = launcher::runtime::larp::ini::parse(b"[picture]\nupscaler_sharpener = default\nray_reconstruction = default\nneural_rendering = default\nneural_rendering_scale = default\ngamma = default\n").unwrap();
        for item in &doc.items[..4] {
            assert_eq!(video_group(item), Some("Upscaling"), "{}", item.key);
        }
        assert_eq!(video_group(&doc.items[4]), Some("Picture"));
        assert!(video_row_order(&super::Action::Setting("neural_rendering".into())) < video_row_order(&super::Action::Setting("neural_rendering_scale".into())));
    }

    #[test]
    fn video_contains_the_advanced_and_graphics_cache_sections() {
        let mut settings = Settings::default();
        assert_eq!(settings.tabs(), ["General", "Video"]);
        settings.doc = launcher::runtime::larp::ini::parse(FIXTURE).unwrap();
        assert_eq!(settings.tabs(), ["General", "Video"]);
        assert_eq!(group("picture"), None);
        assert_eq!(group("untested"), Some("Untested"));
        assert_eq!(group("layer"), Some("Graphics Cache"));
        for var in [
            "LARP_FRAME_RATE",
            "LARP_UPSCALER",
            "LARP_UPSCALER_SCALE",
            "LARP_FRAME_GENERATION",
            "LARP_FRAME_GENERATOR",
            "LARP_REFLEX",
            "LARP_TEXTURE_DETAIL",
        ] {
            assert!(settings.has_env(var), "{var}");
        }
    }

    #[test]
    fn settings_with_no_reader_are_not_shown() {
        for key in [
            "desired_fps",
            "graphics_quality_preset",
            "texture_quality",
            "sharpen_intensity",
        ] {
            assert!(dead_game_setting(key), "{key}");
        }
        assert!(!dead_game_setting("motion_blur"));
    }

    #[test]
    fn texture_detail_maps_between_the_setting_and_launch_values() {
        for (env, setting) in [("0", "full"), ("1", "1 level down"), ("2", "2 levels down")] {
            assert_eq!(setting_value_from_env("texture_detail", env), Some(setting));
            assert_eq!(env_value_from_setting("texture_detail", setting), env);
        }
    }

    #[test]
    fn language_codes_are_full_names_and_resolutions_are_readable() {
        assert_eq!(setting_value_label("language", "en"), "English");
        assert_eq!(
            setting_value_label("language", "pt-BR"),
            "Portuguese (Brazil)"
        );
        assert_eq!(
            setting_value_label("resolution", "2560x1440"),
            "2560 × 1440"
        );
        assert_eq!(setting_value_label("dlss_preset", "E"), "E — CNN Model");
    }

    #[test]
    fn saved_game_xml_values_are_available_for_default_rows() {
        let values =
            parse_game_values("<motionBlur value=\"false\" />\n<grassLod value=\"0.250000\" />");
        assert_eq!(values.get("motionBlur").map(String::as_str), Some("false"));
        assert_eq!(values.get("grassLod").map(String::as_str), Some("0.250000"));
    }

    #[test]
    fn the_generator_is_hidden_when_generation_is_off() {
        assert!(hidden_setting("frame_generator", Some("off"), None, None));
        assert!(!hidden_setting("frame_generator", Some("2x"), None, None));
        assert!(!hidden_setting("upscaler", Some("off"), None, None));
        assert!(hidden_setting("upscaler_mode", None, Some("off"), None));
        assert!(hidden_setting("dlss_preset", None, Some("fsr"), None));
        assert!(hidden_setting("motion_blur_scale", None, None, Some("off")));
        assert!(hidden_setting("desired_fps", None, None, None));
    }

    #[test]
    fn documented_slider_defaults_are_real_values_on_the_axis() {
        assert_eq!(documented_default("motion_blur_limit"), Some("16"));
        assert_eq!(documented_default("motion_blur_scale"), Some("1"));
        assert_eq!(documented_default("gamma"), Some("15"));
        let axis = slider_axis(
            &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"].map(str::to_owned),
        );
        assert_eq!(axis, ["0.25", "0.5", "0.75", "1", "1.5", "2", "4"]);
        assert_eq!(axis.iter().position(|step| step == "1"), Some(3));
    }

    #[test]
    fn an_unknown_default_starts_at_one_or_the_middle() {
        let with_one = ["0.25", "1", "1.5", "2"].map(str::to_owned);
        let without_one = ["2", "4", "6", "8"].map(str::to_owned);
        assert_eq!(unknown_default_step(&with_one), 1);
        assert_eq!(unknown_default_step(&without_one), 2);
        assert_eq!(step_slider(&with_one, None, -1), 1);
        assert_eq!(step_slider(&with_one, None, 1), 1);
        assert_eq!(step_slider(&without_one, None, -1), 2);
        assert_eq!(step_slider(&without_one, None, 1), 2);
    }
}

impl App {
    pub(super) fn setting_rows(&self) -> Vec<MenuRow> {
        self.all_setting_rows()
            .into_iter()
            .filter(|row| {
                let key = match &row.action {
                    Action::Setting(key) => key.as_str(),
                    _ => "",
                };
                match self.tab == 0 {
                    true => general_setting(key),
                    false => {
                        !general_setting(key)
                            && !matches!(key, "keep_graphics_pipelines" | "preload_threads")
                    }
                }
            })
            .collect()
    }

    pub(super) fn all_setting_rows(&self) -> Vec<MenuRow> {
        if self.settings.tabs().get(self.tab).is_none() {
            return Vec::new();
        }
        let running = self.game_running();
        let mut overrides = self.config.entry().launch.clone();
        overrides.extend(self.config.entry().custom.clone());
        let setting_value = |key: &str| {
            self.settings
                .doc
                .items
                .iter()
                .find(|item| item.key == key)
                .and_then(|item| {
                    item.env
                        .as_deref()
                        .and_then(|var| {
                            env::effective(var, &overrides, &self.linux_env, &self.data_home, self.config.runtime)
                                .map(|(value, _)| value)
                        })
                        .or_else(|| {
                            (!item.value.eq_ignore_ascii_case("default"))
                                .then(|| item.value.clone())
                        })
                        .or_else(|| saved_game_value(item, &self.settings.game_values))
                        .or_else(|| documented_default(key).map(str::to_owned))
                })
        };
        let generation = setting_value("frame_generation");
        let upscaler = setting_value("upscaler");
        let motion_blur = setting_value("motion_blur");
        let mut rows: Vec<MenuRow> = self.settings
            .doc
            .items
            .iter()
            .filter(|i| {
                (group(&i.section).is_some() || i.section == "picture")
                    && !dead_game_setting(&i.key)
                    && !(i.env.as_deref() == Some("LARP_ANTILAG2") && !self.amd_selected())
                    && !(i.env.as_deref() == Some("LARP_REFLEX") && self.amd_selected())
                    && !hidden_setting(
                        &i.key,
                        generation.as_deref(),
                        upscaler.as_deref(),
                        motion_blur.as_deref(),
                    )
            })
            .map(|item| {
                let effective = item.env.as_ref().and_then(|var| {
                    Some((var, env::effective(var, &overrides, &self.linux_env, &self.data_home, self.config.runtime)?))
                });
                let env_value = effective.as_ref().map(|(_, (value, _))| {
                    setting_value_from_env(&item.key, value).map_or(value.as_str(), |mapped| mapped)
                });
                let is_default = item.value.eq_ignore_ascii_case("default");
                let default_value = is_default.then(|| documented_default(&item.key)).flatten();
                let actual_value = env_value.map(str::to_owned).or_else(|| {
                    if is_default {
                        if item.key == "pipeline_cache_dir" {
                            Some("LARP's Cache Folder".to_owned())
                        } else {
                            saved_game_value(item, &self.settings.game_values)
                                .or_else(|| default_value.map(str::to_owned))
                        }
                    } else {
                        Some(item.value.clone())
                    }
                });
                let actual = actual_value.as_deref();
                let value = actual.map_or_else(|| "Runtime".to_owned(), |v| setting_value_label(&item.key, v));
                let zero = match &item.kind {
                    Kind::Slider(axis) => slider_axis(axis).iter().position(|step| {
                        step.parse::<f64>().is_ok_and(|n| n == 0.0)
                    }),
                    _ => None,
                };
                let control = match (&item.kind, &effective) {
                    (Kind::Slider(c), _) => {
                        let axis = slider_axis(c);
                        let index = actual.and_then(|actual| {
                            axis.iter().position(|step| step.eq_ignore_ascii_case(actual))
                        });
                        Control::Slider { index, len: axis.len(), zero, text: value }
                    }
                    (Kind::Pick(_) | Kind::Folder, _) => Control::Pick(value),
                    (Kind::Unknown, _) => Control::Info(value),
                };
                let mut warnings = Vec::new();
                let flag = !warnings.is_empty();
                if running {
                    warnings.push(
                        "The game is running. Changing anything in its F10 menu now writes the whole file back and undoes changes made here."
                            .to_owned(),
                    );
                }
                let mut about = shown(&item.about);
                if item.section == "untested" {
                    about = format!(
                        "Not verified on this game build; these controls may not work.\n\n{about}"
                    );
                }
                if item.key == "keep_graphics_pipelines" {
                    about = format!(
                        "Settings for tracking down problems. Leave these alone unless a fix or a bug report asks you to change them.\n\n{about}"
                    );
                }
                if item.kind == Kind::Folder {
                    about.push_str("\n\nPress Enter to choose a folder, or use left and right to choose the default.");
                }
                let mut footnote = String::from("Applies on next launch.");
                if item.effect.contains("next start") || item.effect.is_empty() {
                    footnote = "Applies on next launch.".to_owned();
                }
                if let Some(default) = documented_default(&item.key) {
                    footnote.push_str(&format!("\nDefault: {}.", setting_value_label(&item.key, default)));
                }
                if item.value.eq_ignore_ascii_case("default")
                    && documented_default(&item.key).is_none()
                {
                    footnote.push_str(match item.key.as_str() {
                        "pipeline_cache_dir" => "\nLARP uses its normal cache folder for this build.",
                        "sync_interval" => "\nThe display refresh mode and video output determine this at run time.",
                        _ => "\nThe game chooses this value at run time.",
                    });
                }
                if let Kind::Slider(c) | Kind::Pick(c) = &item.kind {
                    let values: Vec<_> = c
                        .iter()
                        .filter(|value| !value.eq_ignore_ascii_case("default"))
                        .collect();
                    let display_values: Vec<String> = values
                        .iter()
                        .map(|value| setting_value_label(&item.key, value))
                        .collect();
                    let list = if display_values.len() > 12 {
                        format!(
                            "{}, {} … {}",
                            display_values[0],
                            display_values[1],
                            display_values[display_values.len() - 1]
                        )
                    } else {
                        display_values.join(", ")
                    };
                    footnote.push_str(&format!("\nValues: {list}"));
                }
                if let Some(var) = &item.env {
                    footnote.push_str(&format!("\nVariable: {var}"));
                }
                let mut label = match item.key.as_str() {
                    "texture_distance_all" => "All Textures".to_owned(),
                    "texture_distance_high_mat" => "High Detail Materials".to_owned(),
                    "texture_distance_medium_mat" => "Medium Detail Materials".to_owned(),
                    "texture_distance_low_mat" => "Low Detail Materials".to_owned(),
                    "texture_distance_buildings" => "Buildings".to_owned(),
                    "texture_distance_objects" => "Objects".to_owned(),
                    "texture_distance_hd_models" => "HD Models".to_owned(),
                    "texture_distance_lone_hd" => "Lone HD Models".to_owned(),
                    "texture_distance_distant" => "Distant Models".to_owned(),
                    "texture_distance_far_1" => "Far Models 1".to_owned(),
                    "texture_distance_far_2" => "Far Models 2".to_owned(),
                    "texture_distance_far_3" => "Far Models 3".to_owned(),
                    "texture_distance_far_4" => "Far Models 4".to_owned(),
                    "nvapi_cvv" => "CPU-Visible VRAM".to_owned(),
                    _ => title_case(&item.label),
                };
                if item.key == "keep_graphics_pipelines" {
                    label = "Keep pipelines warm".to_owned();
                }
                MenuRow {
                    action: Action::Setting(item.key.clone()),
                    label,
                    control,
                    about,
                    warning: (!warnings.is_empty()).then(|| warnings.join("\n\n")),
                    flag,
                    footnote,
                    can_reset: true,
                    lock: None,
                    group: video_group(item).map(str::to_owned),
                }
            })
            .collect();
        rows.extend(self.video_option_rows());
        if self.tab != 0 && self.config.runtime == Runtime::Vodka && !self.settings.doc.items.iter().any(|item| item.key == "resolution") {
            rows.push(self.vodka_resolution_row());
        }
        rows.sort_by_key(|row| {
            (
                video_group_order(row.group.as_deref()),
                video_row_order(&row.action),
            )
        });
        rows
    }

    fn vodka_resolution_row(&self) -> MenuRow {
        let mut overrides = self.config.entry().launch.clone();
        overrides.extend(self.config.entry().custom.clone());
        let value = env::effective("LARP_RESOLUTION", &overrides, &self.linux_env, &self.data_home, Runtime::Vodka)
            .map(|(value, _)| setting_value_label("resolution", &value))
            .unwrap_or_else(|| "Runtime".to_owned());
        MenuRow {
            action: Action::VodkaResolution,
            label: "Resolution".to_owned(),
            control: Control::Pick(value),
            about: "Output resolution for the game. The upscaler mode controls the smaller internal render size separately.".to_owned(),
            warning: None,
            flag: false,
            footnote: "Applies on next launch. Reset removes the launcher's choice so Vodka can choose.".to_owned(),
            can_reset: true,
            lock: None,
            group: Some("Display".to_owned()),
        }
    }

    pub(super) fn change_vodka_resolution(&mut self, event: Event) {
        const VALUES: &[&str] = &["3840x2160", "3440x1440", "2560x1440", "1920x1080", "1280x720"];
        if matches!(event, Event::Reset) {
            let entry = self.config.entry_mut();
            entry.launch.remove("LARP_RESOLUTION");
            entry.custom.remove("LARP_RESOLUTION");
            self.save_config();
            self.message = "Resolution choice removed.".to_owned();
            return;
        }
        let mut overrides = self.config.entry().launch.clone();
        overrides.extend(self.config.entry().custom.clone());
        let current = env::effective("LARP_RESOLUTION", &overrides, &self.linux_env, &self.data_home, Runtime::Vodka)
            .and_then(|(value, _)| VALUES.iter().position(|item| item.eq_ignore_ascii_case(&value)));
        let next = match event {
            Event::Step(by) => current.map_or(0, |index| (index as i32 + by).rem_euclid(VALUES.len() as i32) as usize),
            Event::Set(index) => index.min(VALUES.len() - 1),
            Event::Activate => current.map_or(0, |index| (index + 1) % VALUES.len()),
            Event::Reset => unreachable!(),
        };
        let entry = self.config.entry_mut();
        entry.launch.remove("LARP_RESOLUTION");
        entry.custom.insert("LARP_RESOLUTION".to_owned(), VALUES[next].to_owned());
        self.save_config();
        self.message = format!("Set Resolution to {}.", setting_value_label("resolution", VALUES[next]));
    }

    pub(super) fn change_setting(&mut self, key: &str, event: Event) {
        let Some(item) = self.settings.doc.items.iter().find(|i| i.key == key) else {
            return;
        };
        let (item_env, item_value, is_slider, is_folder, choices) = (
            item.env.clone(),
            item.value.clone(),
            matches!(item.kind, Kind::Slider(_)),
            item.kind == Kind::Folder,
            choices(item),
        );
        let setting_env = item_env.as_deref();
        if matches!(event, Event::Reset) {
            let mut launcher_override = false;
            if let Some(var) = setting_env {
                let entry = self.config.entry_mut();
                launcher_override =
                    entry.launch.remove(var).is_some() | entry.custom.remove(var).is_some();
                if launcher_override {
                    self.save_config();
                }
            }
            if !item_value.eq_ignore_ascii_case("default") {
                self.write_setting(key, "default");
            } else if launcher_override {
                self.message = "Reset to default.".to_owned();
            }
            return;
        }
        if choices.is_empty() {
            return;
        }
        let axis = is_slider.then(|| slider_axis(&choices));
        let len = choices.len() as i32;
        let effective_value = item_env.as_deref().and_then(|var| {
            let mut overrides = self.config.entry().launch.clone();
            overrides.extend(self.config.entry().custom.clone());
            env::effective(var, &overrides, &self.linux_env, &self.data_home, self.config.runtime)
                .map(|(value, _)| setting_value_from_env(key, &value).map_or(value, str::to_owned))
        });
        let current_value = effective_value.or_else(|| {
            if item_value.eq_ignore_ascii_case("default") {
                documented_default(key)
                    .map(str::to_owned)
                    .or_else(|| (!is_slider).then(|| "default".to_owned()))
            } else {
                Some(item_value.clone())
            }
        });
        let current = current_value.as_deref();
        let now = current.and_then(|value| position(&choices, value));
        let next = match event {
            Event::Set(i) => {
                if let Some(axis) = &axis {
                    i.min(axis.len() - 1)
                } else {
                    i.min(choices.len() - 1)
                }
            }
            Event::Activate if is_folder => {
                self.pick(PickFor::Setting(key.to_owned()));
                return;
            }
            Event::Activate if let Some(axis) = &axis => step_slider(
                axis,
                current.and_then(|value| {
                    axis.iter()
                        .position(|step| step.eq_ignore_ascii_case(value))
                }),
                1,
            ),
            Event::Activate => now.map_or(0, |i| (i + 1) % choices.len()),
            Event::Step(by) => match (now, is_slider) {
                (Some(_), true) => {
                    let axis = axis.as_ref().expect("slider axis");
                    let current = current.and_then(|value| {
                        axis.iter()
                            .position(|step| step.eq_ignore_ascii_case(value))
                    });
                    step_slider(axis, current, by)
                }
                (Some(i), false) => (i as i32 + by).rem_euclid(len) as usize,
                (None, true) => {
                    let axis = axis.as_ref().expect("slider axis");
                    unknown_default_step(axis)
                }
                (None, false) => 0,
            },
            Event::Reset => unreachable!(),
        };
        let value = axis
            .as_ref()
            .map_or_else(|| choices[next].clone(), |axis| axis[next].clone());
        if let Some(var) = setting_env.filter(|_| !value.eq_ignore_ascii_case("default")) {
            let launch_value = env_value_from_setting(key, &value);
            let entry = self.config.entry_mut();
            if env::LAUNCH_OPTIONS.iter().any(|option| option.env == var) {
                entry.custom.remove(var);
                entry.launch.insert(var.to_owned(), launch_value);
            } else {
                entry.launch.remove(var);
                entry.custom.insert(var.to_owned(), launch_value);
            }
            self.save_config();
            self.message = format!("Set {key} to {value}.");
        } else if value.eq_ignore_ascii_case("default")
            && let Some(var) = setting_env
        {
            let entry = self.config.entry_mut();
            entry.launch.remove(var);
            entry.custom.remove(var);
            self.save_config();
            if !item_value.eq_ignore_ascii_case("default") {
                self.write_setting(key, "default");
            } else {
                self.message = "Reset to default.".to_owned();
            }
        } else if value != item_value {
            self.write_setting(key, &value);
        }
    }

    #[track_caller]
    pub(super) fn write_setting(&mut self, key: &str, value: &str) {
        let site = std::panic::Location::caller();
        let Some(path) = self.settings.path.clone() else {
            return;
        };
        if self.game_running() {
            self.log_change(&format!("Blocked (game running) settings.ini {key}"), "-", value, site);
            self.message = super::GAME_RUNNING.to_owned();
            return;
        }
        let old = self
            .settings
            .doc
            .items
            .iter()
            .find(|item| item.key == key)
            .map_or_else(String::new, |item| item.value.clone());
        self.log_change(&format!("settings.ini {key}"), &old, value, site);
        match ini::write(&path, key, value) {
            Ok(()) => self.message = "Saved.".to_owned(),
            Err(error) => self.message = format!("Not saved: {error:#}"),
        }
        // show the file's new state at once
        self.settings.looked = None;
        self.settings.modified = None;
        self.settings.refresh(&self.data_home);
    }
}
