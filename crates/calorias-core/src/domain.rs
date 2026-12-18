use serde::{Deserialize, Serialize};
use std::ops::Add;

/// Energy and macronutrients of a portion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Nutrients {
    pub kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
}

impl Nutrients {
    pub fn scaled(self, factor: f64) -> Self {
        Self {
            kcal: self.kcal * factor,
            protein_g: self.protein_g * factor,
            carbs_g: self.carbs_g * factor,
            fat_g: self.fat_g * factor,
        }
    }
}

impl Add for Nutrients {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self {
            kcal: self.kcal + o.kcal,
            protein_g: self.protein_g + o.protein_g,
            carbs_g: self.carbs_g + o.carbs_g,
            fat_g: self.fat_g + o.fat_g,
        }
    }
}

impl std::iter::Sum for Nutrients {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), Add::add)
    }
}

/// One food on the plate with its estimated portion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoodItem {
    pub name: String,
    pub grams: f64,
    pub nutrients: Nutrients,
}

impl FoodItem {
    /// Returns the item with a corrected portion; nutrients rescale proportionally.
    /// A zero-gram item keeps its nutrients, since there is no density to scale by.
    pub fn with_grams(&self, grams: f64) -> Self {
        let grams = grams.max(0.0);
        let nutrients = if self.grams > 0.0 {
            self.nutrients.scaled(grams / self.grams)
        } else {
            self.nutrients
        };
        Self { name: self.name.clone(), grams, nutrients }
    }
}

/// A logged meal. `date` is the user's local day as `YYYY-MM-DD`.
#[derive(Debug, Clone, PartialEq)]
pub struct Meal {
    pub id: Option<i64>,
    pub date: String,
    pub eaten_at_unix: i64,
    pub items: Vec<FoodItem>,
}

impl Meal {
    pub fn totals(&self) -> Nutrients {
        self.items.iter().map(|i| i.nutrients).sum()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DailySummary {
    pub date: String,
    pub consumed: Nutrients,
    pub goal_kcal: f64,
}

impl DailySummary {
    pub fn from_meals(date: &str, meals: &[Meal], goal_kcal: f64) -> Self {
        Self {
            date: date.to_owned(),
            consumed: meals.iter().map(Meal::totals).sum(),
            goal_kcal,
        }
    }

    /// Negative when the goal was exceeded.
    pub fn remaining_kcal(&self) -> f64 {
        self.goal_kcal - self.consumed.kcal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rice() -> FoodItem {
        FoodItem {
            name: "rice".into(),
            grams: 100.0,
            nutrients: Nutrients { kcal: 130.0, protein_g: 2.7, carbs_g: 28.0, fat_g: 0.3 },
        }
    }

    #[test]
    fn correcting_grams_rescales_nutrients() {
        let item = rice().with_grams(150.0);
        assert_eq!(item.grams, 150.0);
        assert!((item.nutrients.kcal - 195.0).abs() < 1e-9);
        assert!((item.nutrients.carbs_g - 42.0).abs() < 1e-9);
    }

    #[test]
    fn negative_grams_clamp_to_zero() {
        let item = rice().with_grams(-10.0);
        assert_eq!(item.grams, 0.0);
        assert_eq!(item.nutrients.kcal, 0.0);
    }

    #[test]
    fn daily_summary_sums_all_meals_and_reports_remaining() {
        let meal = |kcal| Meal {
            id: None,
            date: "2026-12-18".into(),
            eaten_at_unix: 0,
            items: vec![FoodItem { nutrients: Nutrients { kcal, ..Default::default() }, ..rice() }],
        };
        let s = DailySummary::from_meals("2026-12-18", &[meal(500.0), meal(700.0)], 2000.0);
        assert_eq!(s.consumed.kcal, 1200.0);
        assert_eq!(s.remaining_kcal(), 800.0);
    }
}
