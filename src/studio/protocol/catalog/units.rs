use serde::{Deserialize, Serialize};
use std::ops::{Div, Mul};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct DimensionSet(pub [i8; 7]);

impl DimensionSet {
    pub const DIMENSIONLESS: Self = Self([0; 7]);

    pub fn siSymbol(&self) -> String {
        match self.0 {
            [0, 0, 0, 0, 0, 0, 0] => "[-]".to_string(),
            [1, -1, -2, 0, 0, 0, 0] => "Pa".to_string(),
            [1, -1, -1, 0, 0, 0, 0] => "Pa·s".to_string(),
            [1, 1, -2, 0, 0, 0, 0] => "N".to_string(),
            [1, 2, -3, 0, 0, 0, 0] => "W".to_string(),
            [1, 1, -3, -1, 0, 0, 0] => "W/(m·K)".to_string(),
            [0, 2, -2, -1, 0, 0, 0] => "J/(kg·K)".to_string(),
            [1, 0, -3, -1, 0, 0, 0] => "W/(m^2·K)".to_string(),
            [1, 0, -3, 0, 0, 0, 0] => "W/m^2".to_string(),
            _ => {
                const SYMBOLS: [&str; 7] = ["kg", "m", "s", "K", "mol", "A", "cd"];
                let mut num = Vec::new();
                let mut den = Vec::new();
                for (idx, &exp) in self.0.iter().enumerate() {
                    if exp > 0 {
                        if exp == 1 {
                            num.push(SYMBOLS[idx].to_string());
                        } else {
                            num.push(format!("{}^{}", SYMBOLS[idx], exp));
                        }
                    } else if exp < 0 {
                        let absExp = -(exp as i16);
                        if absExp == 1 {
                            den.push(SYMBOLS[idx].to_string());
                        } else {
                            den.push(format!("{}^{}", SYMBOLS[idx], absExp));
                        }
                    }
                }
                let numStr = if num.is_empty() {
                    "1".to_string()
                } else {
                    num.join("·")
                };
                if den.is_empty() {
                    numStr
                } else if den.len() == 1 {
                    format!("{}/{}", numStr, den[0])
                } else {
                    format!("{}/({})", numStr, den.join("·"))
                }
            }
        }
    }
}

impl Mul for DimensionSet {
    type Output = Self;

    fn mul(self, rhs: Self) -> Self::Output {
        let mut out = [0i8; 7];
        for (idx, slot) in out.iter_mut().enumerate() {
            *slot = self.0[idx].saturating_add(rhs.0[idx]);
        }
        Self(out)
    }
}

impl Div for DimensionSet {
    type Output = Self;

    fn div(self, rhs: Self) -> Self::Output {
        let mut out = [0i8; 7];
        for (idx, slot) in out.iter_mut().enumerate() {
            *slot = self.0[idx].saturating_sub(rhs.0[idx]);
        }
        Self(out)
    }
}

pub struct DisplayUnitConverter;

impl DisplayUnitConverter {
    pub fn kinematicPToPa(pK: f64, rho: f64) -> f64 {
        pK * rho
    }

    pub fn paToKinematicP(pa: f64, rho: f64) -> f64 {
        if rho != 0.0 {
            pa / rho
        } else {
            0.0
        }
    }

    pub fn kelvinToCelsius(k: f64) -> f64 {
        k - 273.15
    }

}
