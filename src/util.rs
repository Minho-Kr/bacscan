//! Small helpers: hex, float formatting, UTC timestamps and terminal colors.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02X}", x)).collect()
}

pub fn parse_hex(s: &str) -> Option<Vec<u8>> {
    let s: String = s.chars().filter(|c| !c.is_whitespace() && *c != ':' && *c != '-').collect();
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Format a float without float noise: REAL values get ~7 significant digits.
pub fn fmt_float(v: f64, single: bool) -> String {
    if !v.is_finite() {
        return v.to_string();
    }
    let digits = if single { 7 } else { 15 };
    let mag = if v == 0.0 { 0 } else { v.abs().log10().floor() as i32 };
    let decimals = (digits - 1 - mag).clamp(0, 12) as usize;
    let s = format!("{:.*}", decimals, v);
    if s.contains('.') {
        let t = s.trim_end_matches('0').trim_end_matches('.');
        if t == "-0" { "0".into() } else { t.to_string() }
    } else {
        s
    }
}

/// Days since 1970-01-01 -> (year, month, day). Howard Hinnant's civil-from-days.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Current UTC time as (year, month, day, weekday 1=Mon, hour, minute, second, millis).
pub fn utc_now() -> (i64, u32, u32, u32, u32, u32, u32, u32) {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, day) = civil_from_days(days);
    let weekday = ((days + 3).rem_euclid(7) + 1) as u32; // 1970-01-01 was a Thursday
    (y, m, day, weekday, (rem / 3600) as u32, ((rem % 3600) / 60) as u32, (rem % 60) as u32, d.subsec_millis())
}

pub fn utc_timestamp() -> String {
    let (y, mo, d, _, h, mi, s, ms) = utc_now();
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", y, mo, d, h, mi, s, ms)
}

#[derive(Clone, Copy)]
pub struct Colors {
    pub on: bool,
}

impl Colors {
    pub fn new(disable: bool) -> Self {
        use std::io::IsTerminal;
        Colors { on: !disable && std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal() }
    }
    fn wrap(&self, code: &str, s: &str) -> String {
        if self.on {
            format!("\x1b[{}m{}\x1b[0m", code, s)
        } else {
            s.to_string()
        }
    }
    pub fn changed(&self, s: &str) -> String {
        self.wrap("1;33", s)
    }
    pub fn dim(&self, s: &str) -> String {
        self.wrap("2", s)
    }
    pub fn bold(&self, s: &str) -> String {
        self.wrap("1", s)
    }
    pub fn err(&self, s: &str) -> String {
        self.wrap("31", s)
    }
}

/// Render rows as an aligned text table (display width counts chars).
pub fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut w: Vec<usize> = headers.iter().map(|h| h.chars().count()).collect();
    for r in rows {
        for (i, c) in r.iter().enumerate() {
            if i < w.len() {
                w[i] = w[i].max(visible_len(c));
            }
        }
    }
    let mut out = String::new();
    let line = |cells: Vec<String>, out: &mut String| {
        let n = cells.len();
        for (i, c) in cells.into_iter().enumerate() {
            out.push_str(&c);
            if i + 1 < n {
                out.push_str(&" ".repeat(w[i].saturating_sub(visible_len(&c)) + 2));
            }
        }
        out.push('\n');
    };
    line(headers.iter().map(|s| s.to_string()).collect(), &mut out);
    line(w.iter().map(|n| "-".repeat(*n)).collect(), &mut out);
    for r in rows {
        line(r.clone(), &mut out);
    }
    out
}

/// Character count ignoring ANSI escape sequences.
pub fn visible_len(s: &str) -> usize {
    let mut n = 0;
    let mut esc = false;
    for c in s.chars() {
        if esc {
            if c == 'm' {
                esc = false;
            }
        } else if c == '\x1b' {
            esc = true;
        } else {
            n += 1;
        }
    }
    n
}

pub fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_dates() {
        assert_eq!(fmt_float(21.5, true), "21.5");
        assert_eq!(fmt_float(23.45f32 as f64, true), "23.45");
        assert_eq!(fmt_float(0.0, true), "0");
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_805), (2026, 12, 18));
        assert_eq!(parse_hex("81 0b"), Some(vec![0x81, 0x0B]));
        assert_eq!(csv_field("a,b"), "\"a,b\"");
    }
}
