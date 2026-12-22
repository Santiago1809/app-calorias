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

/// Measurement unit of a food portion: grams for solids, millilitres for liquids.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PortionUnit {
    #[default]
    G,
    Ml,
}

impl PortionUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::G => "g",
            Self::Ml => "ml",
        }
    }

    /// Lenient parser: anything other than "g" or "ml" (trimmed, case-insensitive) is grams.
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "ml" => Self::Ml,
            _ => Self::G,
        }
    }

    pub fn label(self) -> &'static str {
        self.as_str()
    }
}

/// Where an item's nutrition numbers came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum FoodSource {
    /// Backed by a web search result with its title and http(s) URL.
    Researched { title: String, url: String },
    /// Estimated by the model (or legacy data without provenance).
    Estimated,
}

/// One food on the plate with its estimated portion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoodItem {
    pub name: String,
    /// Amount in the item's `unit` (grams or millilitres).
    pub grams: f64,
    pub nutrients: Nutrients,
    #[serde(default)]
    pub unit: PortionUnit,
    #[serde(default)]
    pub source: Option<FoodSource>,
}

impl FoodItem {
    /// Returns the item with a corrected amount (in its unit); nutrients rescale proportionally.
    /// A zero-amount item keeps its nutrients, since there is no density to scale by.
    pub fn with_grams(&self, grams: f64) -> Self {
        let grams = grams.max(0.0);
        let nutrients = if self.grams > 0.0 {
            self.nutrients.scaled(grams / self.grams)
        } else {
            self.nutrients
        };
        Self { name: self.name.clone(), grams, nutrients, unit: self.unit, source: self.source.clone() }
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
            unit: PortionUnit::G,
            source: None,
        }
    }

    #[test]
    fn unit_parsing_is_lenient_and_defaults_to_grams() {
        assert_eq!(PortionUnit::default(), PortionUnit::G);
        assert_eq!(PortionUnit::from_str_lossy("g"), PortionUnit::G);
        assert_eq!(PortionUnit::from_str_lossy(" ml "), PortionUnit::Ml);
        assert_eq!(PortionUnit::from_str_lossy("ML"), PortionUnit::Ml);
        for bad in ["", "L", "grams", "oz", "0"] {
            assert_eq!(PortionUnit::from_str_lossy(bad), PortionUnit::G, "{bad:?}");
        }
        assert_eq!(PortionUnit::Ml.as_str(), "ml");
        assert_eq!(PortionUnit::Ml.label(), "ml");
        assert_eq!(PortionUnit::G.as_str(), "g");
    }

    #[test]
    fn food_item_serde_defaults_missing_unit_to_grams_and_keeps_ml() {
        let item: FoodItem = serde_json::from_str(
            r#"{"name":"Agua","grams":250,"nutrients":{"kcal":0,"protein_g":0,"carbs_g":0,"fat_g":0}}"#,
        )
        .unwrap();
        assert_eq!(item.unit, PortionUnit::G);
        let water = FoodItem { name: "Agua".into(), grams: 250.0, unit: PortionUnit::Ml, ..item.clone() };
        let json = serde_json::to_string(&water).unwrap();
        assert!(json.contains(r#""unit":"ml""#), "{json}");
        let back: FoodItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back.unit, PortionUnit::Ml);
    }

    #[test]
    fn legacy_json_without_source_still_deserializes_and_source_roundtrips() {
        let legacy: FoodItem = serde_json::from_str(
            r#"{"name":"Arroz","grams":150,"nutrients":{"kcal":195,"protein_g":4,"carbs_g":42,"fat_g":0.5},"unit":"g"}"#,
        )
        .unwrap();
        assert_eq!(legacy.source, None);
        let researched = FoodItem {
            source: Some(FoodSource::Researched {
                title: "Tabla".into(),
                url: "https://example.org/arroz".into(),
            }),
            ..legacy.clone()
        };
        let json = serde_json::to_string(&researched).unwrap();
        assert!(json.contains(r#""kind":"researched""#), "{json}");
        let back: FoodItem = serde_json::from_str(&json).unwrap();
        assert_eq!(back.source, researched.source);
        let estimated: FoodItem = serde_json::from_str(
            r#"{"name":"Pan","grams":50,"nutrients":{"kcal":130,"protein_g":4,"carbs_g":25,"fat_g":1},"source":{"kind":"estimated"}}"#,
        )
        .unwrap();
        assert_eq!(estimated.source, Some(FoodSource::Estimated));
    }

    #[test]
    fn correcting_amount_preserves_unit() {
        let water = FoodItem {
            name: "Agua".into(),
            grams: 100.0,
            nutrients: Nutrients { kcal: 10.0, ..Default::default() },
            unit: PortionUnit::Ml,
            source: None,
        };
        let more = water.with_grams(250.0);
        assert_eq!(more.unit, PortionUnit::Ml);
        assert_eq!(more.grams, 250.0);
        assert!((more.nutrients.kcal - 25.0).abs() < 1e-9);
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
