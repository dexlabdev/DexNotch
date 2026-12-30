use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use crate::config::{data_dir, safe_write};
use crate::json;
use crate::system::http_get;

#[derive(Debug, Clone, Default)]
pub struct FxRates {
    pub rates_usd: BTreeMap<String, f64>, // 1 USD = X currency
    pub source: String,
    pub updated_unix: u64,
    pub updating: bool,
}

impl FxRates {
    pub fn load() -> Self {
        let mut fx = Self::default();
        let path = data_dir().join("rates.txt");
        if let Ok(txt) = std::fs::read_to_string(&path) {
            for line in txt.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    match k.trim() {
                        "source" => fx.source = v.trim().to_string(),
                        "updated" => fx.updated_unix = v.trim().parse().unwrap_or(0),
                        code if code.len() == 3 => {
                            if let Ok(r) = v.trim().parse::<f64>() {
                                fx.rates_usd.insert(code.to_ascii_uppercase(), r);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        fx.rates_usd.insert("USD".into(), 1.0);
        fx
    }

    pub fn save(&self) {
        let mut out = format!("source={}\nupdated={}\n", self.source, self.updated_unix);
        for (k, v) in &self.rates_usd {
            out.push_str(&format!("{}={}\n", k, v));
        }
        let _ = safe_write(&data_dir().join("rates.txt"), out.as_bytes());
    }

    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        let f = normalize_currency(from)?;
        let t = normalize_currency(to)?;
        let r_from = *self.rates_usd.get(f)?;
        let r_to = *self.rates_usd.get(t)?;
        if r_from <= 0.0 {
            return None;
        }
        Some(amount / r_from * r_to)
    }

    pub fn age_label(&self) -> String {
        if self.updated_unix == 0 {
            return "not fetched".into();
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let diff = now.saturating_sub(self.updated_unix);
        if diff < 120 {
            "just now".into()
        } else if diff < 3600 {
            "less than an hour ago".into()
        } else {
            format!("about {} hours ago", diff / 3600)
        }
    }
}

pub fn refresh_rates_async(state: Arc<Mutex<FxRates>>) {
    {
        let Ok(mut st) = state.lock() else { return };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if st.updating || (st.updated_unix > 0 && now.saturating_sub(st.updated_unix) < 12 * 3600) {
            return;
        }
        st.updating = true;
    }
    std::thread::spawn(move || {
        let mut new_rates = BTreeMap::new();
        let mut src = String::new();
        if let Ok((200, body)) = http_get("https://api.frankfurter.app/latest?from=USD", &[]) {
            if let Ok(val) = json::parse(&body) {
                if let Some(obj) = val.get("rates").and_then(|r| r.as_object()) {
                    for (k, v) in obj {
                        if let Some(n) = v.as_f64() {
                            new_rates.insert(k.to_ascii_uppercase(), n);
                        }
                    }
                    src = "Frankfurter (ECB)".into();
                }
            }
        }
        if new_rates.is_empty() {
            if let Ok((200, body)) = http_get("https://open.er-api.com/v6/latest/USD", &[]) {
                if let Ok(val) = json::parse(&body) {
                    if let Some(obj) = val.get("rates").and_then(|r| r.as_object()) {
                        for (k, v) in obj {
                            if let Some(n) = v.as_f64() {
                                new_rates.insert(k.to_ascii_uppercase(), n);
                            }
                        }
                        src = "ExchangeRate-API".into();
                    }
                }
            }
        }
        if let Ok(mut st) = state.lock() {
            st.updating = false;
            if !new_rates.is_empty() {
                new_rates.insert("USD".into(), 1.0);
                st.rates_usd = new_rates;
                st.source = src;
                st.updated_unix = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                st.save();
            }
        }
    });
}

pub fn normalize_currency(tok: &str) -> Option<&'static str> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "usd" | "us$" | "$" => Some("USD"),
        "idr" | "rp" => Some("IDR"),
        "eur" | "€" => Some("EUR"),
        "gbp" | "£" => Some("GBP"),
        "jpy" | "¥" => Some("JPY"),
        "sgd" | "s$" => Some("SGD"),
        "myr" | "rm" => Some("MYR"),
        "aud" | "a$" => Some("AUD"),
        "cad" | "c$" => Some("CAD"),
        "cny" | "rmb" => Some("CNY"),
        "krw" => Some("KRW"),
        "inr" | "₹" => Some("INR"),
        "thb" => Some("THB"),
        "vnd" => Some("VND"),
        "php" => Some("PHP"),
        "sar" => Some("SAR"),
        "aed" => Some("AED"),
        "chf" => Some("CHF"),
        "hkd" => Some("HKD"),
        "nzd" => Some("NZD"),
        "try" => Some("TRY"),
        _ => None,
    }
}

/// Evaluates math expressions ending with `=` (or any pure math expression) and currency expressions like `100 usd to idr =`.
pub fn try_eval_quick(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let stripped = trimmed.strip_suffix('=').unwrap_or(trimmed).trim();
    if stripped.is_empty() {
        return None;
    }
    if let Some(val) = eval_math(stripped) {
        if (val - val.round()).abs() < 1e-9 && val.abs() < 1e14 {
            return Some(format!("{}", val.round() as i64));
        }
        return Some(format!("{:.4}", val).trim_end_matches('0').trim_end_matches('.').to_string());
    }
    None
}

pub fn try_eval_currency(input: &str, fx: &FxRates) -> Option<String> {
    let trimmed = input.trim();
    let stripped = trimmed.strip_suffix('=').unwrap_or(trimmed).trim();
    let tokens: Vec<&str> = stripped.split_whitespace().collect();
    if tokens.len() >= 3 {
        // e.g. "100 usd to idr" or "100 usd in idr" or "100 usd idr"
        let amount: f64 = tokens[0].replace(',', "").parse().ok()?;
        let from = tokens[1];
        let to = if tokens.len() >= 4 && matches!(tokens[2].to_ascii_lowercase().as_str(), "to" | "in" | "ke" | "into" | "jadi") {
            tokens[3]
        } else {
            tokens[2]
        };
        let res = fx.convert(amount, from, to)?;
        let to_code = normalize_currency(to)?;
        if res >= 100.0 {
            return Some(format!("{:.0} {}", res, to_code));
        }
        return Some(format!("{:.2} {}", res, to_code));
    }
    None
}

fn eval_math(expr: &str) -> Option<f64> {
    let clean: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = clean.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let mut pos = 0;
    let val = parse_expr(bytes, &mut pos)?;
    if pos == bytes.len() && val.is_finite() {
        Some(val)
    } else {
        None
    }
}

fn parse_expr(b: &[u8], pos: &mut usize) -> Option<f64> {
    let mut lhs = parse_term(b, pos)?;
    while *pos < b.len() {
        match b[*pos] {
            b'+' => {
                *pos += 1;
                lhs += parse_term(b, pos)?;
            }
            b'-' => {
                *pos += 1;
                lhs -= parse_term(b, pos)?;
            }
            _ => break,
        }
    }
    Some(lhs)
}

fn parse_term(b: &[u8], pos: &mut usize) -> Option<f64> {
    let mut lhs = parse_pow(b, pos)?;
    while *pos < b.len() {
        match b[*pos] {
            b'*' | b'x' | b'X' => {
                *pos += 1;
                lhs *= parse_pow(b, pos)?;
            }
            b'/' => {
                *pos += 1;
                let rhs = parse_pow(b, pos)?;
                if rhs == 0.0 {
                    return None;
                }
                lhs /= rhs;
            }
            b'%' => {
                *pos += 1;
                let rhs = parse_pow(b, pos)?;
                if rhs == 0.0 {
                    return None;
                }
                lhs %= rhs;
            }
            _ => break,
        }
    }
    Some(lhs)
}

fn parse_pow(b: &[u8], pos: &mut usize) -> Option<f64> {
    let base = parse_unary(b, pos)?;
    if *pos < b.len() && b[*pos] == b'^' {
        *pos += 1;
        let exp = parse_pow(b, pos)?;
        Some(base.powf(exp))
    } else {
        Some(base)
    }
}

fn parse_unary(b: &[u8], pos: &mut usize) -> Option<f64> {
    if *pos < b.len() && b[*pos] == b'-' {
        *pos += 1;
        return Some(-parse_unary(b, pos)?);
    }
    if *pos < b.len() && b[*pos] == b'+' {
        *pos += 1;
        return parse_unary(b, pos);
    }
    parse_primary(b, pos)
}

fn parse_primary(b: &[u8], pos: &mut usize) -> Option<f64> {
    if *pos < b.len() && b[*pos] == b'(' {
        *pos += 1;
        let v = parse_expr(b, pos)?;
        if *pos < b.len() && b[*pos] == b')' {
            *pos += 1;
            return Some(v);
        }
        return None;
    }
    let start = *pos;
    let mut dot = false;
    while *pos < b.len() {
        let c = b[*pos];
        if c.is_ascii_digit() {
            *pos += 1;
        } else if c == b'.' && !dot {
            dot = true;
            *pos += 1;
        } else {
            break;
        }
    }
    if *pos == start {
        return None;
    }
    let s = std::str::from_utf8(&b[start..*pos]).ok()?;
    s.parse::<f64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_math_works() {
        assert_eq!(try_eval_quick("12 * 8 ="), Some("96".into()));
        assert_eq!(try_eval_quick("2^10 ="), Some("1024".into()));
        assert_eq!(try_eval_quick("(3 + 5) * 2.5 ="), Some("20".into()));
        assert_eq!(try_eval_quick("10 / 0 ="), None);
    }

    #[test]
    fn currency_conversion_works() {
        let mut fx = FxRates::default();
        fx.rates_usd.insert("USD".into(), 1.0);
        fx.rates_usd.insert("IDR".into(), 16000.0);
        fx.rates_usd.insert("EUR".into(), 0.92);
        assert_eq!(try_eval_currency("100 usd to idr =", &fx), Some("1600000 IDR".into()));
        assert_eq!(try_eval_currency("50 eur in usd =", &fx), Some("54.35 USD".into()));
    }
}
