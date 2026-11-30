//! The two rendering styles.

use std::fmt;
use std::str::FromStr;

/// How a part is drawn: `Smooth`, the remaster's look at any resolution, or `Classic`, the
/// original's pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Smooth,
    Classic,
}

impl Style {
    pub const ALL: [Style; 2] = [Style::Smooth, Style::Classic];

    /// The name `--style` takes and golden files carry.
    pub const fn name(self) -> &'static str {
        match self {
            Style::Smooth => "smooth",
            Style::Classic => "classic",
        }
    }
}

impl fmt::Display for Style {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseStyleError(String);

impl fmt::Display for ParseStyleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown style `{}` (valid: {})",
            self.0,
            Style::ALL.map(Style::name).join(", ")
        )
    }
}

impl std::error::Error for ParseStyleError {}

impl FromStr for Style {
    type Err = ParseStyleError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Style::ALL
            .into_iter()
            .find(|style| style.name() == s)
            .ok_or_else(|| ParseStyleError(s.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_names_parse_and_unknown_ones_list_the_choices() {
        for style in Style::ALL {
            assert_eq!(style.to_string().parse::<Style>().unwrap(), style);
        }
        let e = "neon".parse::<Style>().unwrap_err().to_string();
        assert!(e.contains("smooth") && e.contains("classic"));
    }
}
