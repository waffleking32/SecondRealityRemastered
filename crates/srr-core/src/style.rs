//! Rendering style selection.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    #[default]
    Smooth,
    Classic,
}

impl Style {
    pub const NAMES: [&'static str; 2] = ["smooth", "classic"];
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseStyleError(String);

impl fmt::Display for ParseStyleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown style `{}` (valid: {})",
            self.0,
            Style::NAMES.join(", ")
        )
    }
}

impl std::error::Error for ParseStyleError {}

impl FromStr for Style {
    type Err = ParseStyleError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "smooth" => Ok(Style::Smooth),
            "classic" => Ok(Style::Classic),
            other => Err(ParseStyleError(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_names_parse_and_unknown_ones_list_the_choices() {
        assert_eq!("classic".parse::<Style>().unwrap(), Style::Classic);
        let e = "neon".parse::<Style>().unwrap_err().to_string();
        assert!(e.contains("smooth") && e.contains("classic"));
    }
}
