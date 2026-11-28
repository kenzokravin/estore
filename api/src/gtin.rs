//! GTIN-8/12/13/14 validation (PLAN 39). GS1 mod-10 check digit: from the right, excluding the check
//! digit, weights alternate 3,1,3,…; check = (10 − Σ mod 10) mod 10.

/// Strip spaces/dashes, then validate. `Ok(None)` for empty input (GTIN is optional).
pub fn normalize(raw: &str) -> Result<Option<String>, &'static str> {
    let s: String = raw.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    if s.is_empty() {
        return Ok(None);
    }
    validate(&s).map(|_| Some(s))
}

pub fn validate(s: &str) -> Result<(), &'static str> {
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err("GTIN must contain digits only");
    }
    if !matches!(s.len(), 8 | 12 | 13 | 14) {
        return Err("GTIN must be 8, 12, 13 or 14 digits");
    }
    if s.bytes().all(|b| b == b'0') {
        return Err("GTIN can't be all zeros");
    }
    let digits: Vec<u32> = s.bytes().map(|b| (b - b'0') as u32).collect();
    let (body, check) = digits.split_at(digits.len() - 1);
    if check_digit(body) != check[0] {
        return Err("GTIN check digit is wrong — check for a typo");
    }
    Ok(())
}

pub fn check_digit(body: &[u32]) -> u32 {
    let sum: u32 = body.iter().rev().enumerate().map(|(i, d)| if i % 2 == 0 { d * 3 } else { *d }).sum();
    (10 - sum % 10) % 10
}

/// Human label for the length (`GTIN-13 (EAN)` etc.).
pub fn kind(s: &str) -> &'static str {
    match s.len() {
        8 => "GTIN-8 (EAN-8)",
        12 => "GTIN-12 (UPC-A)",
        13 => "GTIN-13 (EAN-13)",
        14 => "GTIN-14",
        _ => "GTIN",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_codes() {
        for ok in ["96385074", "036000291452", "4006381333931", "9300633603076", "10614141000415", "00012345600012"] {
            assert_eq!(validate(ok), Ok(()), "{ok}");
        }
        assert_eq!(normalize(" 400-638 1333931 "), Ok(Some("4006381333931".into())));
        assert_eq!(normalize("   "), Ok(None));
        assert_eq!(kind("4006381333931"), "GTIN-13 (EAN-13)");
    }

    #[test]
    fn invalid_codes() {
        assert!(validate("4006381333932").is_err()); // wrong check digit
        assert!(validate("036000291453").is_err());
        assert!(validate("96385075").is_err());
        assert!(validate("123456789").is_err()); // 9 digits
        assert!(validate("40063813339A1").is_err());
        assert!(validate("00000000").is_err());
        assert!(validate("").is_err());
        assert!(normalize("1234").is_err());
    }
}
