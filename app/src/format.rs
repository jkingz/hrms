//! Dates, numbers and money in the Company's format (`company.date_format`, `number_format`,
//! `currency`). Every screen formats through these. Values arrive as Postgres gives them as
//! text (`day::text`, `amount::text`), so the same code runs in SSR and hydrate.

/// The `company.date_format` values S4 offers, and how 22 November 2025 shows in each.
pub const DATE_FORMATS: [(&str, &str); 4] = [
    ("D MMM YYYY", "22 Nov 2025"),
    ("MM/DD/YYYY", "11/22/2025"),
    ("DD/MM/YYYY", "22/11/2025"),
    ("YYYY-MM-DD", "2025-11-22"),
];

/// The `company.number_format` values S4 offers: (format, thousands separator, decimal mark).
pub const NUMBER_FORMATS: [(&str, &str, char); 3] = [
    ("1,234.56", ",", '.'),
    ("1.234,56", ".", ','),
    ("1 234,56", " ", ','),
];

/// The `company.currency` values S4 offers: (ISO 4217 code, name).
pub const CURRENCIES: [(&str, &str); 3] = [
    ("USD", "US dollar"),
    ("EUR", "euro"),
    ("GBP", "pound sterling"),
];

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// An ISO date (`2025-11-22`) in `date_format`. Anything else comes back unchanged.
pub fn date(iso: &str, date_format: &str) -> String {
    format_date(iso, date_format, true)
}

/// An ISO date without its year, for dates the reader places in the current year: `22 Nov`,
/// `11/22`, `22/11`, `11-22`.
pub fn day_month(iso: &str, date_format: &str) -> String {
    format_date(iso, date_format, false)
}

fn format_date(iso: &str, date_format: &str, with_year: bool) -> String {
    let parts: Vec<&str> = iso.split('-').collect();
    let [y, m, d] = parts[..] else {
        return iso.to_string();
    };
    let month = m.parse::<usize>().ok().filter(|m| (1..=12).contains(m));
    let (Some(month), true, true) = (month, y.len() == 4, d.len() == 2) else {
        return iso.to_string();
    };
    let (day_month, sep) = match date_format {
        "D MMM YYYY" => (
            format!("{} {}", d.trim_start_matches('0'), MONTHS[month - 1]),
            ' ',
        ),
        "MM/DD/YYYY" => (format!("{m}/{d}"), '/'),
        "DD/MM/YYYY" => (format!("{d}/{m}"), '/'),
        _ if with_year => return iso.to_string(),
        _ => return format!("{m}-{d}"),
    };
    if with_year {
        format!("{day_month}{sep}{y}")
    } else {
        day_month
    }
}

/// A date typed in `date_format` (`25 Dec 2025`, `12/25/2025`, ...) as ISO, or None when it
/// isn't a real date in that format. Leading zeros and the month name's case don't matter.
pub fn parse_date(typed: &str, date_format: &str) -> Option<String> {
    let num = |s: &str, max: usize| {
        (!s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<u32>().ok())
            .flatten()
    };
    let t = typed.trim();
    let parts: Vec<&str> = match date_format {
        "D MMM YYYY" => t.split_whitespace().collect(),
        "MM/DD/YYYY" | "DD/MM/YYYY" => t.split('/').collect(),
        _ => t.split('-').collect(),
    };
    let [a, b, c] = parts[..] else { return None };
    let (y, m, d) = match date_format {
        "D MMM YYYY" => {
            let m = MONTHS.iter().position(|n| n.eq_ignore_ascii_case(b))? + 1;
            (c, m as u32, num(a, 2)?)
        }
        "MM/DD/YYYY" => (c, num(a, 2)?, num(b, 2)?),
        "DD/MM/YYYY" => (c, num(b, 2)?, num(a, 2)?),
        _ => (a, num(b, 2)?, num(c, 2)?),
    };
    let y = num(y, 4).filter(|_| y.len() == 4)?;
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (1..=last)
        .contains(&d)
        .then(|| format!("{y}-{m:02}-{d:02}"))
}

/// A decimal (`4850.5`, `-12`) in `number_format`, keeping its decimals.
pub fn number(value: &str, number_format: &str) -> String {
    let decimals = value.split_once('.').map_or(0, |(_, f)| f.len() as u32);
    to_decimals(value, decimals, number_format).unwrap_or_else(|| value.to_string())
}

/// An amount in `currency` (ISO 4217): `USD 4,850.00`, rounded half away from zero to the
/// currency's minor unit.
pub fn money(amount: &str, currency: &str, number_format: &str) -> String {
    match to_decimals(amount, minor_digits(currency), number_format) {
        Some(n) => format!("{currency} {n}"),
        None => amount.to_string(),
    }
}

/// A typed amount in `number_format` (`3,900.00`, `3900`) as a plain decimal (`3900.00`), or None
/// when it isn't one: groups of three after the first, at most 12 whole digits (what
/// `numeric(14, 2)` holds) and at most the currency's decimals, capped at 2.
pub fn parse_amount(typed: &str, currency: &str, number_format: &str) -> Option<String> {
    let (_, thousands, mark) = NUMBER_FORMATS
        .iter()
        .find(|(f, ..)| *f == number_format)
        .unwrap_or(&NUMBER_FORMATS[0]);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let t = typed.trim();
    let (int, frac) = match t.split_once(*mark) {
        Some((i, f)) if digits(f) && f.len() <= minor_digits(currency).min(2) as usize => (i, f),
        Some(_) => return None,
        None => (t, ""),
    };
    let groups: Vec<&str> = int.split(thousands).collect();
    let grouped = digits(groups[0])
        && (groups.len() == 1 || groups[0].len() <= 3)
        && groups[1..].iter().all(|g| g.len() == 3 && digits(g));
    let whole = groups.concat();
    (grouped && whole.len() <= 12).then(|| match frac {
        "" => whole,
        f => format!("{whole}.{f}"),
    })
}

/// Digits after the decimal mark, from the ISO 4217 list (2 for every currency not named).
fn minor_digits(currency: &str) -> u32 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX"
        | "UYI" | "VND" | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        "CLF" | "UYW" => 4,
        _ => 2,
    }
}

fn to_decimals(value: &str, decimals: u32, number_format: &str) -> Option<String> {
    let (_, thousands, mark) = NUMBER_FORMATS
        .iter()
        .find(|(f, ..)| *f == number_format)
        .unwrap_or(&NUMBER_FORMATS[0]);
    let (negative, digits) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value),
    };
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    if int.is_empty() || !(int.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit())) {
        return None;
    }
    // Scale to `decimals` places as one integer, rounding half away from zero.
    let mut scaled: i128 = format!("{int}{frac}").parse().ok()?;
    let have = frac.len() as u32;
    if have > decimals {
        let div = 10i128.checked_pow(have - decimals)?;
        scaled = (scaled + div / 2) / div;
    } else {
        scaled = scaled.checked_mul(10i128.checked_pow(decimals - have)?)?;
    }
    let unit = 10i128.pow(decimals);
    let int = (scaled / unit).to_string();
    let mut out = String::new();
    if negative && scaled != 0 {
        out.push('-');
    }
    for (i, digit) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            out += thousands;
        }
        out.push(digit);
    }
    if decimals > 0 {
        out.push(*mark);
        out += &format!("{:0width$}", scaled % unit, width = decimals as usize);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_date_format_matches_its_s4_example() {
        for (f, shown) in DATE_FORMATS {
            assert_eq!(date("2025-11-22", f), shown, "{f}");
        }
        assert_eq!(date("2026-01-05", "D MMM YYYY"), "5 Jan 2026");
        assert_eq!(date("2026-01-05", "DD/MM/YYYY"), "05/01/2026");
    }

    #[test]
    fn day_month_drops_the_year_in_every_date_format() {
        let shown = ["22 Nov", "11/22", "22/11", "11-22"];
        for ((f, _), shown) in DATE_FORMATS.iter().zip(shown) {
            assert_eq!(day_month("2025-11-22", f), shown, "{f}");
        }
        assert_eq!(day_month("2025-12-05", "D MMM YYYY"), "5 Dec");
        assert_eq!(day_month("22 Nov", "D MMM YYYY"), "22 Nov");
    }

    #[test]
    fn a_date_typed_in_each_format_reads_back_as_iso() {
        for (f, shown) in DATE_FORMATS {
            assert_eq!(parse_date(shown, f).as_deref(), Some("2025-11-22"), "{f}");
        }
        assert_eq!(
            parse_date(" 5 dec 2025 ", "D MMM YYYY").as_deref(),
            Some("2025-12-05")
        );
        assert_eq!(
            parse_date("2/29/2028", "MM/DD/YYYY").as_deref(),
            Some("2028-02-29")
        );
        for (bad, f) in [
            ("", "D MMM YYYY"),
            ("29 Feb 2025", "D MMM YYYY"),
            ("31 Abc 2025", "D MMM YYYY"),
            ("11/22/2025", "DD/MM/YYYY"),
            ("2025-11-31", "YYYY-MM-DD"),
            ("25-11-22", "YYYY-MM-DD"),
            ("22 Nov 2025 x", "D MMM YYYY"),
            ("+1/02/2025", "MM/DD/YYYY"),
        ] {
            assert_eq!(parse_date(bad, f), None, "{bad} in {f}");
        }
    }

    #[test]
    fn a_date_that_isnt_iso_comes_back_unchanged() {
        for bad in ["", "2025-13-01", "22 Nov 2025", "2025-11"] {
            assert_eq!(date(bad, "D MMM YYYY"), bad);
        }
    }

    #[test]
    fn every_number_format_matches_its_s4_example() {
        let shown = ["4,850.00", "4.850,00", "4 850,00"];
        for ((f, ..), shown) in NUMBER_FORMATS.iter().zip(shown) {
            assert_eq!(number("4850.00", f), shown, "{f}");
        }
    }

    #[test]
    fn numbers_keep_their_decimals_and_group_by_thousands() {
        assert_eq!(number("12.5", "1.234,56"), "12,5");
        assert_eq!(number("0", "1,234.56"), "0");
        assert_eq!(number("999", "1,234.56"), "999");
        assert_eq!(number("1000", "1,234.56"), "1,000");
        assert_eq!(number("-1234567.891", "1 234,56"), "-1 234 567,891");
    }

    #[test]
    fn money_uses_the_currencys_minor_unit() {
        assert_eq!(money("4850", "USD", "1,234.56"), "USD 4,850.00");
        assert_eq!(money("4850.00", "EUR", "1.234,56"), "EUR 4.850,00");
        assert_eq!(money("4850.00", "JPY", "1,234.56"), "JPY 4,850");
        assert_eq!(money("1.5", "KWD", "1,234.56"), "KWD 1.500");
        assert_eq!(money("1.5", "CLF", "1,234.56"), "CLF 1.5000");
    }

    #[test]
    fn money_handles_zero_negatives_and_rounding() {
        assert_eq!(money("0", "USD", "1,234.56"), "USD 0.00");
        assert_eq!(money("-250.5", "GBP", "1,234.56"), "GBP -250.50");
        assert_eq!(money("2.005", "USD", "1,234.56"), "USD 2.01");
        assert_eq!(money("-2.005", "USD", "1,234.56"), "USD -2.01");
        assert_eq!(money("-0.001", "USD", "1,234.56"), "USD 0.00");
        assert_eq!(money("999.995", "USD", "1,234.56"), "USD 1,000.00");
    }

    #[test]
    fn a_value_that_isnt_a_decimal_comes_back_unchanged() {
        for bad in ["", "abc", "1e5", ".5", "1.2.3", "--1"] {
            assert_eq!(number(bad, "1,234.56"), bad);
            assert_eq!(money(bad, "USD", "1,234.56"), bad);
        }
    }

    #[test]
    fn two_companies_see_the_same_leave_and_pay_in_their_own_formats() {
        let show = |df, nf, currency| {
            [
                date("2026-01-19", df),
                crate::leave::range("2026-01-19", "2026-01-23", df),
                crate::decide_leave::working(1.5, nf),
                crate::leave::days(1234.5, nf),
                crate::leave::days(-2.0, nf),
                money("4850.5", currency, nf),
            ]
        };
        assert_eq!(
            show("D MMM YYYY", "1,234.56", "USD"),
            [
                "19 Jan 2026",
                "19 Jan – 23 Jan",
                "1.5 working days",
                "1,234.5",
                "-2",
                "USD 4,850.50"
            ]
        );
        assert_eq!(
            show("DD/MM/YYYY", "1.234,56", "EUR"),
            [
                "19/01/2026",
                "19/01 – 23/01",
                "1,5 working days",
                "1.234,5",
                "-2",
                "EUR 4.850,50"
            ]
        );
    }

    #[test]
    fn typed_amounts_read_in_the_company_format() {
        let p = |t, c, f| parse_amount(t, c, f);
        assert_eq!(p("3,900.00", "USD", "1,234.56").as_deref(), Some("3900.00"));
        assert_eq!(p(" 3900 ", "USD", "1,234.56").as_deref(), Some("3900"));
        assert_eq!(p("3.900,5", "EUR", "1.234,56").as_deref(), Some("3900.5"));
        assert_eq!(
            p("1 234 567,89", "EUR", "1 234,56").as_deref(),
            Some("1234567.89")
        );
        assert_eq!(p("0", "USD", "1,234.56").as_deref(), Some("0"));
        for bad in [
            "",
            "abc",
            "-5",
            "3,90",
            "39,00.00",
            "3900.",
            ".5",
            "3900.001",
            "1e5",
            "3.900,00",
            "1234567890123",
        ] {
            assert_eq!(p(bad, "USD", "1,234.56"), None, "{bad}");
        }
        assert_eq!(p("4850.5", "JPY", "1,234.56"), None);
    }
}
