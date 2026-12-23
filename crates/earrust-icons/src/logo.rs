//! Chooses among the files a package ships for one logo.
//!
//! The manifest names `Square44x44Logo.png`, but on disk there are variants
//! whose names carry qualifiers, such as
//! `Square44x44Logo.targetsize-32_altform-unplated.png`, sometimes in folders
//! like `contrast-black`.

use crate::frames::size_cost;

/// What kind of surface a logo variant was drawn for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogoForm {
    /// `altform-unplated`: stands alone, on dark surfaces.
    Unplated,
    /// `altform-lightunplated`: stands alone, on light surfaces.
    LightUnplated,
    /// No `altform`: may rely on a plate in the package's background color.
    Plain,
}

/// One usable file, as ranked by [`rank_logo_variants`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogoVariant {
    /// Position in the candidate list.
    pub index: usize,
    /// The surface it was drawn for.
    pub form: LogoForm,
    /// Whether it is a tile image, which has a transparent margin around the
    /// art, rather than a `targetsize` icon that fills its canvas.
    pub is_tile: bool,
}

/// Qualifiers parsed from a file name and the folders above it.
#[derive(Default)]
struct Qualifiers {
    scale: Option<u32>,
    target_size: Option<u32>,
    form: Option<LogoForm>,
    light_theme: Option<bool>,
    high_contrast: bool,
    /// Tied to a language, region or other condition that is not evaluated.
    conditional: bool,
}

impl Qualifiers {
    /// Adds every qualifier of a segment like `targetsize-32_altform-unplated`.
    /// `None` when it contains anything else.
    fn add(&mut self, segment: &str) -> Option<()> {
        for qualifier in segment.split('_') {
            let (name, value) = qualifier.split_once('-')?;
            let value = value.to_ascii_lowercase();
            match name.to_ascii_lowercase().as_str() {
                "scale" => self.scale = Some(value.parse().ok()?),
                "targetsize" => self.target_size = Some(value.parse().ok()?),
                "altform" | "alternateform" => match value.as_str() {
                    "unplated" => self.form = Some(LogoForm::Unplated),
                    "lightunplated" => self.form = Some(LogoForm::LightUnplated),
                    _ => self.conditional = true,
                },
                "theme" => self.light_theme = Some(value == "light"),
                "contrast" => self.high_contrast = value != "standard",
                "lang" | "language" | "homeregion" | "config" | "configuration" | "layoutdir" | "layoutdirection"
                | "dxfl" | "dxfeaturelevel" | "devicefamily" => self.conditional = true,
                _ => return None,
            }
        }
        Some(())
    }
}

/// Whether a folder name consists of qualifiers, so it may hold variants.
pub(crate) fn is_qualifier_folder(name: &str) -> bool {
    Qualifiers::default().add(name).is_some()
}

/// Splits `Logo.scale-200.png` into `Logo` and `png`.
fn split_logo_name(name: &str) -> (&str, &str) {
    let (mut base, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    while let Some((shorter, segment)) = base.rsplit_once('.') {
        if !is_qualifier_folder(segment) {
            break;
        }
        base = shorter;
    }
    (base, extension)
}

/// Qualifiers of `candidate` if it is a variant of the logo `base.extension`.
fn parse_candidate(candidate: &str, base: &str, extension: &str) -> Option<Qualifiers> {
    let mut qualifiers = Qualifiers::default();
    let mut parts = candidate.split(['\\', '/']);
    let file = parts.next_back()?;
    parts.try_for_each(|folder| qualifiers.add(folder))?;

    let (stem, file_extension) = file.rsplit_once('.').unwrap_or((file, ""));
    let (prefix, rest) = stem.split_at_checked(base.len())?;
    if !prefix.eq_ignore_ascii_case(base) || !file_extension.eq_ignore_ascii_case(extension) {
        return None;
    }
    if !rest.is_empty() {
        rest.strip_prefix('.')?.split('.').try_for_each(|segment| qualifiers.add(segment))?;
    }
    Some(qualifiers)
}

/// Orders the variants of a logo from best to worst.
///
/// `candidates` are paths relative to the logo's folder, `logo_name` is the
/// file name from the manifest and `base_size` that logo's size at 100% scale
/// (44 for `Square44x44Logo`). Unrelated files are left out. Variants for the
/// right background come first unless they are much too small; high-contrast
/// and language-specific files come last.
pub fn rank_logo_variants(
    candidates: &[String],
    logo_name: &str,
    base_size: u32,
    size_px: u32,
    prefer_light: bool,
) -> Vec<LogoVariant> {
    let (base, extension) = split_logo_name(logo_name);
    let mut ranked: Vec<(u32, LogoVariant)> = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, candidate)| {
            let qualifiers = parse_candidate(candidate, base, extension)?;
            let form = qualifiers.form.unwrap_or(LogoForm::Plain);
            let form_rank = match (form, prefer_light) {
                (LogoForm::Unplated, false) | (LogoForm::LightUnplated, true) => 0,
                (LogoForm::Unplated, true) | (LogoForm::Plain, false) => 1,
                (LogoForm::Plain, true) | (LogoForm::LightUnplated, false) => 2,
            };
            // The art of a tile covers roughly two thirds of its side.
            let native = qualifiers
                .target_size
                .unwrap_or_else(|| base_size.saturating_mul(qualifiers.scale.unwrap_or(100)) / 150);
            let is_tile = qualifiers.target_size.is_none();

            let mut cost = form_rank * 1500 + size_cost(native, size_px).min(10_000);
            cost += if is_tile { 300 } else { 0 };
            cost += if qualifiers.light_theme.is_some_and(|light| light != prefer_light) { 400 } else { 0 };
            cost += if qualifiers.conditional { 20_000 } else { 0 };
            cost += if qualifiers.high_contrast { 40_000 } else { 0 };
            Some((cost, LogoVariant { index, form, is_tile }))
        })
        .collect();
    ranked.sort_by_key(|(cost, _)| *cost);
    ranked.into_iter().map(|(_, variant)| variant).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best<'a>(candidates: &[&'a str], size: u32, light: bool) -> &'a str {
        ranked(candidates, size, light)[0]
    }

    fn ranked<'a>(candidates: &[&'a str], size: u32, light: bool) -> Vec<&'a str> {
        let owned: Vec<String> = candidates.iter().map(|c| (*c).to_owned()).collect();
        rank_logo_variants(&owned, "Logo.png", 44, size, light).iter().map(|v| candidates[v.index]).collect()
    }

    const FULL: [&str; 12] = [
        "Logo.png",
        "Logo.scale-200.png",
        "Logo.targetsize-16.png",
        "Logo.targetsize-16_altform-unplated.png",
        "Logo.targetsize-32.png",
        "Logo.targetsize-32_altform-unplated.png",
        "Logo.targetsize-32_altform-lightunplated.png",
        "Logo.targetsize-256_altform-unplated.png",
        "Logo.targetsize-256_altform-lightunplated.png",
        "Logo.targetsize-32_altform-unplated_contrast-black.png",
        r"contrast-white\Logo.targetsize-32_altform-lightunplated.png",
        "LogoWide.targetsize-32_altform-unplated.png",
    ];

    #[test]
    fn picks_by_size_and_background() {
        assert_eq!(best(&FULL, 16, false), "Logo.targetsize-16_altform-unplated.png");
        assert_eq!(best(&FULL, 20, false), "Logo.targetsize-32_altform-unplated.png");
        assert_eq!(best(&FULL, 32, false), "Logo.targetsize-32_altform-unplated.png");
        assert_eq!(best(&FULL, 48, false), "Logo.targetsize-256_altform-unplated.png");
        assert_eq!(best(&FULL, 20, true), "Logo.targetsize-32_altform-lightunplated.png");
        assert_eq!(best(&FULL, 48, true), "Logo.targetsize-256_altform-lightunplated.png");
    }

    #[test]
    fn missing_forms_fall_back() {
        // Without a light variant the other stand-alone one is next.
        let files = ["Logo.targetsize-32.png", "Logo.targetsize-32_altform-unplated.png"];
        assert_eq!(best(&files, 32, true), files[1]);
        assert_eq!(best(&["Logo.scale-100.png", "Logo.scale-400.png"], 48, false), "Logo.scale-400.png");
        assert_eq!(best(&["Logo.png"], 48, false), "Logo.png");
    }

    #[test]
    fn a_far_too_small_variant_loses_to_another_form() {
        let files = ["Logo.targetsize-16_altform-unplated.png", "Logo.targetsize-256.png"];
        assert_eq!(best(&files, 48, false), files[1]);
        assert_eq!(best(&files, 16, false), files[0]);
    }

    #[test]
    fn unusual_spellings() {
        // Qualifiers may come in any order, any case and as folders.
        assert_eq!(best(&["logo.altform-unplated_targetsize-32.PNG"], 32, false), "logo.altform-unplated_targetsize-32.PNG");
        assert_eq!(best(&[r"scale-100\Logo.png", r"scale-400\Logo.png"], 48, false), r"scale-400\Logo.png");
        let owned = ["Logo.scale-100.png".to_owned(), "Logo.scale-200.png".to_owned()];
        let ranked = rank_logo_variants(&owned, "Logo.scale-200.png", 44, 40, false);
        assert_eq!(ranked[0].index, 1);
        assert!(ranked[0].is_tile);
    }

    #[test]
    fn special_purpose_files_come_last() {
        let files =
            ["Logo.contrast-black_targetsize-32.png", "Logo.lang-tr_targetsize-32.png", "Logo.targetsize-16.png"];
        assert_eq!(ranked(&files, 32, false), [files[2], files[1], files[0]]);
    }

    #[test]
    fn unrelated_files_are_left_out() {
        let files = ["LogoWide.png", "Logo-old.png", "Logo.backup.png", "Logo.scale-200.jpg", "x\\Logo.png", "", "Lo"];
        assert!(ranked(&files, 32, false).is_empty());
        assert!(!is_qualifier_folder("en-us"));
        assert!(is_qualifier_folder("contrast-black"));
    }
}
