//! Experimental looks (`--experiment NAME`): prototypes the owner switches on to judge in
//! motion. None is on by default, and an effect with none of its experiments on draws exactly
//! what it draws without this switch.

use std::fmt;
use std::str::FromStr;

/// One experimental look, by its `--experiment` name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Experiment {
    /// ENDLOGO, smooth: the two nuts as ray-marched 3D geometry at the painting's pose, with a
    /// threaded bore and engraved letters (review round 4, first milestone); since review round 6
    /// seen by a slowly orbiting camera, rendered every frame.
    Endlogo3d,
}

impl Experiment {
    /// Every experiment, in the order `--help` lists them. (`lnszoom-tilt`, review round 4,
    /// became smooth LNS&ZOOM's default look in review round 5 and is no longer a name.)
    pub const ALL: [Experiment; 1] = [Experiment::Endlogo3d];

    /// The `--experiment` name.
    pub fn name(self) -> &'static str {
        match self {
            Experiment::Endlogo3d => "endlogo-3d",
        }
    }

    /// Every name, comma-separated, for messages.
    pub fn names() -> String {
        Experiment::ALL.map(Experiment::name).join(", ")
    }

    fn bit(self) -> u32 {
        1 << self as u32
    }
}

impl fmt::Display for Experiment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// An `--experiment` name that is not one of [`Experiment::ALL`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseExperimentError(String);

impl fmt::Display for ParseExperimentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "unknown experiment `{}` (known: {})",
            self.0,
            Experiment::names()
        )
    }
}

impl std::error::Error for ParseExperimentError {}

impl FromStr for Experiment {
    type Err = ParseExperimentError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Experiment::ALL
            .into_iter()
            .find(|e| e.name() == s)
            .ok_or_else(|| ParseExperimentError(s.to_string()))
    }
}

/// The set of experiments switched on, handed to each effect when it is made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Experiments(u32);

impl Experiments {
    /// None on: every effect's default look.
    pub const NONE: Experiments = Experiments(0);

    /// This set with `e` on.
    pub fn with(self, e: Experiment) -> Experiments {
        Experiments(self.0 | e.bit())
    }

    /// Whether `e` is on.
    pub fn has(self, e: Experiment) -> bool {
        self.0 & e.bit() != 0
    }

    /// Whether none is on.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The experiments on, in [`Experiment::ALL`]'s order.
    pub fn iter(self) -> impl Iterator<Item = Experiment> {
        Experiment::ALL.into_iter().filter(move |&e| self.has(e))
    }
}

impl FromIterator<Experiment> for Experiments {
    fn from_iter<I: IntoIterator<Item = Experiment>>(iter: I) -> Self {
        iter.into_iter().fold(Experiments::NONE, Experiments::with)
    }
}

impl<'a> FromIterator<&'a Experiment> for Experiments {
    fn from_iter<I: IntoIterator<Item = &'a Experiment>>(iter: I) -> Self {
        iter.into_iter().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_unknown_ones_list_the_known() {
        for e in Experiment::ALL {
            assert_eq!(e.name().parse::<Experiment>().unwrap(), e);
            assert_eq!(e.to_string(), e.name());
        }
        assert_eq!(
            "endlogo-3d".parse::<Experiment>().unwrap(),
            Experiment::Endlogo3d
        );
        // Review round 5: the tilted floor is LNS&ZOOM's default; its old name is unknown.
        let retired = "lnszoom-tilt"
            .parse::<Experiment>()
            .unwrap_err()
            .to_string();
        assert!(retired.contains("lnszoom-tilt"), "{retired}");
        let e = "lnszoom-wobble"
            .parse::<Experiment>()
            .unwrap_err()
            .to_string();
        assert!(e.contains("lnszoom-wobble"), "{e}");
        for known in Experiment::ALL {
            assert!(e.contains(known.name()), "{e}");
        }
    }

    #[test]
    fn a_set_holds_what_was_switched_on() {
        let none = Experiments::NONE;
        assert!(none.is_empty() && Experiments::default() == none);
        for e in Experiment::ALL {
            assert!(!none.has(e));
            let one = none.with(e);
            assert!(one.has(e) && !one.is_empty());
            assert_eq!(one.iter().collect::<Vec<_>>(), [e]);
            for other in Experiment::ALL.into_iter().filter(|&o| o != e) {
                assert!(!one.has(other));
            }
        }
        let all: Experiments = [Experiment::Endlogo3d, Experiment::Endlogo3d]
            .iter()
            .collect();
        assert_eq!(all.iter().collect::<Vec<_>>(), Experiment::ALL);
    }
}
