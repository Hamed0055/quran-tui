use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
pub fn digits(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}'))
        .map(|c| match c {
            '٠'..='٩' | '۰'..='۹' => char::from_digit(c as u32 & 15, 10).unwrap(),
            _ => c,
        })
        .collect()
}
pub fn fold(s: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in digits(s).nfkd().flat_map(char::to_lowercase) {
        if is_combining_mark(c) || "ـʾʿ’'".contains(c) {
            continue;
        }
        if !c.is_alphanumeric() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ')
        }
        space = false;
        out.push(if c == 'ٱ' { 'ا' } else { c });
    }
    out
}
