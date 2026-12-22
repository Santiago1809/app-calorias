//! Barcode validation and product lookup port.

use serde::{Deserialize, Serialize};

use crate::domain::{FoodItem, Nutrients, PortionUnit};

pub const PRODUCT_NAME_MAX_CHARS: usize = 200;
pub const KCAL_MAX_PER_100G: f64 = 950.0;
pub const MACRO_MAX_G: f64 = 100.0;
pub const SERVING_MAX_G: f64 = 2000.0;
pub const PACKAGE_MAX_G: f64 = 100_000.0;
/// A cached product is fresh for 30 days.
pub const CACHE_MAX_AGE_SECS: i64 = 30 * 24 * 60 * 60;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BarcodeError {
    #[error("El código de barras solo puede contener dígitos, espacios o guiones.")]
    InvalidCharacters,
    #[error("El código de barras debe tener 8, 12, 13 o 14 dígitos.")]
    InvalidLength(usize),
    #[error("El dígito verificador del código de barras no es válido.")]
    InvalidCheckDigit,
}

/// Yet another name for the port error: typed lookup failures surfaced to callers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LookupError {
    #[error("No pude conectar con el servicio de productos: {0}")]
    Network(String),
    #[error("La consulta del producto tardó demasiado. Inténtalo de nuevo.")]
    Timeout,
    #[error("El servicio de productos recibió demasiadas consultas. Espera un momento y vuelve a intentar.")]
    RateLimited,
    #[error("El servicio de productos respondió algo que no pude entender: {0}")]
    BadResponse(String),
    #[error("El servicio de productos respondió con error HTTP {0}.")]
    Api(u16),
}

/// Validated GS1 barcode. UPC-A is normalized to EAN-13 by prepending `0`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Barcode(String);

impl Barcode {
    pub fn parse(input: &str) -> Result<Self, BarcodeError> {
        let cleaned: String = input
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .collect();
        if cleaned.is_empty() || !cleaned.bytes().all(|b| b.is_ascii_digit()) {
            return Err(BarcodeError::InvalidCharacters);
        }
        let digits = cleaned.as_bytes();
        let length = digits.len();
        if !matches!(length, 8 | 12 | 13 | 14) {
            return Err(BarcodeError::InvalidLength(length));
        }
        if !valid_check_digit(digits) {
            return Err(BarcodeError::InvalidCheckDigit);
        }
        let normalized = if length == 12 {
            format!("0{cleaned}")
        } else {
            cleaned
        };
        Ok(Self(normalized))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Barcode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Barcode {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Barcode {
    type Error = BarcodeError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Barcode> for String {
    fn from(value: Barcode) -> Self {
        value.0
    }
}

fn valid_check_digit(digits: &[u8]) -> bool {
    let (data, check) = digits.split_at(digits.len() - 1);
    let sum: u32 = data
        .iter()
        .rev()
        .enumerate()
        .map(|(index, byte)| {
            let digit = u32::from(byte - b'0');
            let weight = if index % 2 == 0 { 3 } else { 1 };
            digit * weight
        })
        .sum();
    let expected = (10 - (sum % 10)) % 10;
    u32::from(check[0] - b'0') == expected
}

/// Product nutrition data as published by the lookup service (per 100 g).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Product {
    pub barcode: String,
    pub name: String,
    pub brand: Option<String>,
    pub per_100g: Option<Nutrients>,
    /// Default serving amount; in `unit` (millilitres when the product is liquid).
    pub serving_g: Option<f64>,
    /// Package amount in grams (or millilitres when the product is liquid).
    pub package_g: Option<f64>,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub unit: PortionUnit,
}

impl Product {
    pub fn has_nutrition(&self) -> bool {
        self.per_100g.is_some_and(valid_nutrition)
    }

    /// Rejects malformed products, e.g. corrupted cache rows.
    pub fn is_valid(&self) -> bool {
        let Ok(barcode) = Barcode::parse(&self.barcode) else {
            return false;
        };
        if barcode.as_str() != self.barcode {
            return false;
        }
        if self.name.trim().is_empty() || self.name.chars().count() > PRODUCT_NAME_MAX_CHARS {
            return false;
        }
        if self.name.chars().any(char::is_control) {
            return false;
        }
        if self.per_100g.is_some_and(|n| !valid_nutrition(n)) {
            return false;
        }
        if self
            .serving_g
            .is_some_and(|v| !(v.is_finite() && v > 0.0 && v <= SERVING_MAX_G))
        {
            return false;
        }
        if self
            .package_g
            .is_some_and(|v| !(v.is_finite() && v > 0.0 && v <= PACKAGE_MAX_G))
        {
            return false;
        }
        if self
            .image_url
            .as_deref()
            .is_some_and(|url| !crate::product_image::is_valid_product_image_url(url))
        {
            return false;
        }
        true
    }
}

pub fn valid_kcal(kcal: f64) -> bool {
    kcal.is_finite() && (0.0..=KCAL_MAX_PER_100G).contains(&kcal)
}

pub fn valid_macro(grams: f64) -> bool {
    grams.is_finite() && (0.0..=MACRO_MAX_G).contains(&grams)
}

pub fn valid_nutrition(nutrients: Nutrients) -> bool {
    valid_kcal(nutrients.kcal)
        && valid_macro(nutrients.protein_g)
        && valid_macro(nutrients.carbs_g)
        && valid_macro(nutrients.fat_g)
}

#[derive(Debug, Clone, PartialEq)]
pub enum LookupOutcome {
    Found(Product),
    FoundWithoutNutrition(Product),
    NotFound,
}

impl LookupOutcome {
    pub fn from_product(product: Product) -> Self {
        if product.has_nutrition() {
            Self::Found(product)
        } else {
            Self::FoundWithoutNutrition(product)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CachedProduct {
    pub product: Product,
    pub fetched_at_unix: i64,
}

impl CachedProduct {
    pub fn is_fresh(&self, now_unix: i64) -> bool {
        now_unix.saturating_sub(self.fetched_at_unix) < CACHE_MAX_AGE_SECS
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CachedProductImage {
    pub mime: String,
    pub bytes: Vec<u8>,
    pub fetched_at_unix: i64,
}

impl CachedProductImage {
    pub fn is_fresh(&self, now_unix: i64) -> bool {
        now_unix.saturating_sub(self.fetched_at_unix) < CACHE_MAX_AGE_SECS
    }
}

/// Port: looks up a product by its validated barcode.
pub trait ProductLookup {
    fn lookup(
        &self,
        barcode: &Barcode,
    ) -> impl Future<Output = Result<LookupOutcome, LookupError>>;
}

/// Builds a `FoodItem` for `grams` from a product with valid per-100 g nutrition.
/// Scaling is delegated to [`FoodItem::with_grams`].
pub fn product_to_food_item(product: &Product, grams: f64) -> Option<FoodItem> {
    if !grams.is_finite() {
        return None;
    }
    let nutrients = product.per_100g?;
    if !valid_nutrition(nutrients) {
        return None;
    }
    let base = FoodItem {
        name: product.name.clone(),
        grams: 100.0,
        nutrients,
        unit: product.unit,
        source: None,
    };
    Some(base.with_grams(grams))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_gs1_lengths_and_normalizes_upc_a() {
        for code in ["96385074", "3017620422003", "1061414112344", "0000123400008"] {
            assert!(Barcode::parse(code).is_ok(), "{code} should be valid");
        }
        let upc = Barcode::parse("0 36000 29145 2").unwrap();
        assert_eq!(upc.as_str(), "0036000291452");
        assert_eq!(upc.as_str().len(), 13);

        let with_hyphens = Barcode::parse("301-7620-422003").unwrap();
        assert_eq!(with_hyphens.as_str(), "3017620422003");
    }

    #[test]
    fn rejects_letters_bad_lengths_and_bad_check_digit() {
        for bad in ["", "30176204ab003", "0000000a", "301762042200X"] {
            assert!(
                matches!(Barcode::parse(bad), Err(BarcodeError::InvalidCharacters)),
                "{bad:?} should be invalid characters"
            );
        }
        for bad in ["1234567", "123456789", "12345678901", "123456789012345"] {
            assert!(
                matches!(Barcode::parse(bad), Err(BarcodeError::InvalidLength(_))),
                "{bad:?} should be invalid length"
            );
        }
        // Valid length, wrong check digit.
        for bad in ["96385075", "3017620422004", "036000291453"] {
            assert!(
                matches!(Barcode::parse(bad), Err(BarcodeError::InvalidCheckDigit)),
                "{bad:?} should fail check digit"
            );
        }
    }

    #[test]
    fn leading_zeros_are_preserved_and_upc_a_gets_one_more() {
        assert_eq!(Barcode::parse("00012348").unwrap().as_str(), "00012348");
        let upc = Barcode::parse("012345678905").unwrap();
        assert_eq!(upc.as_str(), "0012345678905");
        assert!(Barcode::parse(upc.as_str()).is_ok());
    }

    #[test]
    fn barcode_serde_round_trip_validates() {
        let barcode = Barcode::parse("3017620422003").unwrap();
        let json = serde_json::to_string(&barcode).unwrap();
        let back: Barcode = serde_json::from_str(&json).unwrap();
        assert_eq!(back, barcode);
        assert!(serde_json::from_str::<Barcode>(r#""not-a-code""#).is_err());
    }

    #[test]
    fn product_with_kcal_converts_and_rescales_with_grams() {
        let product = Product {
            barcode: "3017620422003".into(),
            name: "Crema de avellanas".into(),
            brand: Some("Marca".into()),
            per_100g: Some(Nutrients {
                kcal: 539.0,
                protein_g: 6.3,
                carbs_g: 57.5,
                fat_g: 30.9,
            }),
            serving_g: Some(15.0),
            package_g: Some(400.0),
            image_url: None,
            unit: PortionUnit::G,
        };
        assert!(product.is_valid());
        let item = product_to_food_item(&product, 30.0).unwrap();
        assert_eq!(item.name, "Crema de avellanas");
        assert_eq!(item.grams, 30.0);
        assert!((item.nutrients.kcal - 161.7).abs() < 1e-9);
        assert!((item.nutrients.fat_g - 9.27).abs() < 1e-9);

        let clamped = product_to_food_item(&product, -5.0).unwrap();
        assert_eq!(clamped.grams, 0.0);
        assert_eq!(clamped.nutrients.kcal, 0.0);
        assert!(product_to_food_item(&product, f64::NAN).is_none());
    }

    #[test]
    fn liquid_product_keeps_ml_unit_when_converted_and_rescaled() {
        let product = Product {
            barcode: "3017620422003".into(),
            name: "Agua".into(),
            brand: None,
            per_100g: Some(Nutrients { kcal: 0.0, protein_g: 0.0, carbs_g: 0.0, fat_g: 0.0 }),
            serving_g: Some(500.0),
            package_g: Some(1500.0),
            image_url: None,
            unit: PortionUnit::Ml,
        };
        let item = product_to_food_item(&product, 250.0).unwrap();
        assert_eq!(item.unit, PortionUnit::Ml);
        assert_eq!(item.grams, 250.0);
        assert_eq!(item.with_grams(500.0).unit, PortionUnit::Ml);
    }

    #[test]
    fn product_without_kcal_cannot_convert() {
        let product = Product {
            barcode: "3017620422003".into(),
            name: "Cerveza".into(),
            brand: None,
            per_100g: None,
            serving_g: None,
            package_g: None,
            image_url: None,
            unit: PortionUnit::G,
        };
        assert!(!product.has_nutrition());
        assert!(product_to_food_item(&product, 100.0).is_none());
    }

    #[test]
    fn cache_freshness_expires_after_thirty_days() {
        let cached = CachedProduct {
            product: Product {
                barcode: "3017620422003".into(),
                name: "Producto".into(),
                brand: None,
                per_100g: None,
                serving_g: None,
                package_g: None,
                image_url: None,
                unit: PortionUnit::G,
            },
            fetched_at_unix: 1_000_000,
        };
        assert!(cached.is_fresh(1_000_000));
        assert!(cached.is_fresh(1_000_000 + CACHE_MAX_AGE_SECS - 1));
        assert!(!cached.is_fresh(1_000_000 + CACHE_MAX_AGE_SECS));
        assert!(!cached.is_fresh(1_000_000 + CACHE_MAX_AGE_SECS + 1));
    }

    #[test]
    fn invalid_products_are_rejected() {
        let base = Product {
            barcode: "3017620422003".into(),
            name: "Producto".into(),
            brand: None,
            per_100g: Some(Nutrients {
                kcal: 100.0,
                protein_g: 1.0,
                carbs_g: 1.0,
                fat_g: 1.0,
            }),
            serving_g: Some(30.0),
            package_g: Some(500.0),
            image_url: None,
            unit: PortionUnit::G,
        };
        assert!(base.is_valid());

        let mut bad = base.clone();
        bad.barcode = "3017620422004".into();
        assert!(!bad.is_valid());

        let mut bad = base.clone();
        bad.name = "   ".into();
        assert!(!bad.is_valid());

        let mut bad = base.clone();
        bad.name = "x".repeat(201);
        assert!(!bad.is_valid());

        let mut bad = base.clone();
        bad.name = "x".repeat(200);
        assert!(bad.is_valid());

        let mut bad = base.clone();
        bad.image_url = Some("https://evil.com/a.jpg".into());
        assert!(!bad.is_valid());

        let mut bad = base.clone();
        bad.per_100g = Some(Nutrients {
            kcal: 951.0,
            protein_g: 1.0,
            carbs_g: 1.0,
            fat_g: 1.0,
        });
        assert!(!bad.is_valid());

        let mut bad = base.clone();
        bad.serving_g = Some(5000.0);
        assert!(!bad.is_valid());

        let mut bad = base;
        bad.package_g = Some(0.0);
        assert!(!bad.is_valid());
    }
}
