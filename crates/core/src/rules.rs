//! Game rules (our own): twists picked when a new game begins, kept with
//! the game. The harder ones give more experience. See
//! `docs/mechanics/rules.md`.

/// The twists of one game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rules {
    /// Monsters drop twice as much gold.
    #[serde(default)]
    pub more_gold: bool,
    /// Monsters have half again as much life.
    #[serde(default)]
    pub tough_monsters: bool,
    /// Pepin and Adria sell no potions of healing, mana or rejuvenation.
    #[serde(default)]
    pub no_potions: bool,
}

impl Rules {
    /// Extra experience for every kill, in percent.
    pub fn exp_bonus(self) -> u32 {
        let tough = if self.tough_monsters { 20 } else { 0 };
        let dry = if self.no_potions { 15 } else { 0 };
        tough + dry
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_hard_rules_give_experience() {
        assert_eq!(Rules::default().exp_bonus(), 0);
        let gold = Rules {
            more_gold: true,
            ..Rules::default()
        };
        assert_eq!(gold.exp_bonus(), 0);
        let all = Rules {
            more_gold: true,
            tough_monsters: true,
            no_potions: true,
        };
        assert_eq!(all.exp_bonus(), 35);
    }
}
