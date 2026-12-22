//! [r37-app] (audit 96) Money and big numbers in words, the one copy the
//! sim's texts and the app's panels share (the app re-exports it as
//! `ui::fmt`): the plan's rows printed $2B as "$2000.0M" and small sums as
//! "$0k".

/// Money with a unit: "$950", "$12k", "$3.4M", "$1.2B"; a negative sum
/// "-$2.5M".
pub fn money(v: f64) -> String {
    if v < 0.0 {
        return format!("-{}", money(-v));
    }
    if v >= 1e9 {
        format!("${:.1}B", v / 1e9)
    } else if v >= 1e6 {
        format!("${:.1}M", v / 1e6)
    } else if v >= 1e3 {
        format!("${:.0}k", v / 1e3)
    } else {
        format!("${v:.0}")
    }
}

/// A whole number with thousands separators: 5373744 -> "5,373,744".
pub fn thousands(x: f64) -> String {
    let n = x.round() as i64;
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// [r42-bridges] A price to the dollar: 12345.6 -> "$12,346".
pub fn dollars(v: f64) -> String {
    if v < 0.0 { format!("-${}", thousands(-v)) } else { format!("${}", thousands(v)) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn money_and_thousands() {
        assert_eq!(super::money(2e9), "$2.0B");
        assert_eq!(super::money(340.0), "$340");
        assert_eq!(super::money(12_400.0), "$12k");
        assert_eq!(super::money(-2.5e6), "-$2.5M");
        assert_eq!(super::thousands(5_373_744.0), "5,373,744");
        assert_eq!(super::thousands(-1200.0), "-1,200");
    }
}
