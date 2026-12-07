use std::collections::BTreeMap;
use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

const SMALL_TEXT_SIZE: f32 = 12.0;
const BODY_TEXT_SIZE: f32 = 14.0;
const HEADING_TEXT_SIZE: f32 = 16.0;

pub const EDITOR_SIZE_DEFAULT: f32 = 14.0;
pub const EDITOR_SIZE_MIN: f32 = 8.0;
pub const EDITOR_SIZE_MAX: f32 = 32.0;
pub const EDITOR_SIZE_STEP: f32 = 1.0;

struct FontFace {
    name: &'static str,
    bytes: &'static [u8],
}

struct Typeface {
    regular: FontFace,
    variants: &'static [FontFace],
}

impl Typeface {
    fn faces(&self) -> impl Iterator<Item = &FontFace> {
        std::iter::once(&self.regular).chain(self.variants)
    }
}

macro_rules! font_face {
    ($name:literal, $file:literal) => {
        FontFace {
            name: $name,
            bytes: include_bytes!(concat!("../../../assets/fonts/", $file)),
        }
    };
}

static OUTFIT: Typeface = Typeface {
    regular: font_face!("Outfit Regular", "outfit/Outfit-Regular.otf"),
    variants: &[
        font_face!("Outfit Medium", "outfit/Outfit-Medium.otf"),
        font_face!("Outfit Bold", "outfit/Outfit-Bold.otf"),
        font_face!("Outfit Black", "outfit/Outfit-Black.otf"),
    ],
};

static JETBRAINS_MONO: Typeface = Typeface {
    regular: font_face!(
        "JetBrains Mono Regular",
        "jetbrains-mono/JetBrainsMonoNLNerdFont-Regular.ttf"
    ),
    variants: &[
        font_face!(
            "JetBrains Mono Medium",
            "jetbrains-mono/JetBrainsMonoNerdFont-Medium.ttf"
        ),
        font_face!(
            "JetBrains Mono Bold",
            "jetbrains-mono/JetBrainsMonoNLNerdFont-Bold.ttf"
        ),
        font_face!(
            "JetBrains Mono Italic",
            "jetbrains-mono/JetBrainsMonoNLNerdFont-Italic.ttf"
        ),
    ],
};

pub fn install(ctx: &Context) {
    ctx.set_fonts(definitions());
    ctx.all_styles_mut(|style| style.text_styles = text_styles());
}

pub fn editor_font(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Keeps a size inside the supported range; anything not a number is the default.
pub fn clamp_editor_size(size: f32) -> f32 {
    if size.is_finite() {
        size.clamp(EDITOR_SIZE_MIN, EDITOR_SIZE_MAX)
    } else {
        EDITOR_SIZE_DEFAULT
    }
}

fn text_styles() -> BTreeMap<TextStyle, FontId> {
    BTreeMap::from([
        (TextStyle::Small, FontId::proportional(SMALL_TEXT_SIZE)),
        (TextStyle::Body, FontId::proportional(BODY_TEXT_SIZE)),
        (TextStyle::Button, FontId::proportional(BODY_TEXT_SIZE)),
        (TextStyle::Heading, FontId::proportional(HEADING_TEXT_SIZE)),
        (TextStyle::Monospace, editor_font(EDITOR_SIZE_DEFAULT)),
    ])
}

fn definitions() -> FontDefinitions {
    let mut definitions = FontDefinitions::default();
    install_typeface(&mut definitions, &OUTFIT, FontFamily::Proportional);
    install_typeface(&mut definitions, &JETBRAINS_MONO, FontFamily::Monospace);
    definitions
}

fn install_typeface(
    definitions: &mut FontDefinitions,
    typeface: &Typeface,
    default_family: FontFamily,
) {
    let fallbacks = definitions
        .families
        .remove(&default_family)
        .unwrap_or_default();
    for face in typeface.faces() {
        add_face(definitions, face, &fallbacks);
    }
    let chain = with_primary(typeface.regular.name, &fallbacks);
    definitions.families.insert(default_family, chain);
}

fn add_face(definitions: &mut FontDefinitions, face: &FontFace, fallbacks: &[String]) {
    let data = FontData::from_static(face.bytes);
    definitions
        .font_data
        .insert(face.name.to_owned(), Arc::new(data));
    let family = FontFamily::Name(face.name.into());
    definitions
        .families
        .insert(family, with_primary(face.name, fallbacks));
}

fn with_primary(primary: &str, fallbacks: &[String]) -> Vec<String> {
    std::iter::once(primary.to_owned())
        .chain(fallbacks.iter().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_font_has_data() {
        let definitions = definitions();
        for (family, names) in &definitions.families {
            for name in names {
                assert!(
                    definitions.font_data.contains_key(name),
                    "{family:?} lists missing font {name}"
                );
            }
        }
    }

    #[test]
    fn default_families_lead_with_the_brand_fonts() {
        let definitions = definitions();
        let first = |family: FontFamily| definitions.families[&family][0].as_str();
        assert_eq!(first(FontFamily::Proportional), OUTFIT.regular.name);
        assert_eq!(first(FontFamily::Monospace), JETBRAINS_MONO.regular.name);
    }

    #[test]
    fn every_family_lays_out_glyphs() {
        let ctx = Context::default();
        install(&ctx);
        let output = ctx.run_ui(Default::default(), |_| {
            ctx.fonts_mut(|fonts| {
                for family in fonts.families() {
                    let font = FontId::new(BODY_TEXT_SIZE, family.clone());
                    assert!(fonts.glyph_width(&font, 'M') > 0.0, "{family:?}");
                }
            });
        });
        output.drop_without_applying_deltas();
    }
}
