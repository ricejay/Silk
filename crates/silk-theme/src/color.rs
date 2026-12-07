#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Builds a color from a `0xRRGGBB` literal.
    pub const fn hex(value: u32) -> Self {
        Self::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
    }

    /// Parses `#rrggbb`, case-insensitive.
    pub fn parse_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let channel = |start: usize| u8::from_str_radix(&digits[start..start + 2], 16).ok();
        Some(Self::rgb(channel(0)?, channel(2)?, channel(4)?))
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// WCAG contrast ratio, from 1.0 (identical) to 21.0 (black on white).
    pub fn contrast_ratio(self, other: Color) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    fn luminance(self) -> f64 {
        let linear = |channel: u8| {
            let c = f64::from(channel) / 255.0;
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_hex_in_any_case() {
        assert_eq!(Color::parse_hex("#0F172A"), Some(Color::rgb(15, 23, 42)));
        assert_eq!(Color::parse_hex("#ff00aa"), Some(Color::rgb(255, 0, 170)));
    }

    #[test]
    fn rejects_malformed_hex() {
        for bad in [
            "0F172A", "#12345", "#1234567", "#12345G", "#+1+1+1", "#ééé", "",
        ] {
            assert_eq!(Color::parse_hex(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hex_round_trips() {
        let color = Color::hex(0x3B82F6);
        assert_eq!(color.to_hex(), "#3B82F6");
        assert_eq!(Color::parse_hex(&color.to_hex()), Some(color));
    }

    #[test]
    fn contrast_ratio_matches_wcag_extremes() {
        let (black, white) = (Color::hex(0x000000), Color::hex(0xFFFFFF));
        assert!((black.contrast_ratio(white) - 21.0).abs() < 1e-9);
        assert!((white.contrast_ratio(black) - 21.0).abs() < 1e-9);
        assert!((white.contrast_ratio(white) - 1.0).abs() < 1e-9);
    }
}
