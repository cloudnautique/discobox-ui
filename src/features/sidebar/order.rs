//! The order boxes sort in.

/// Finder-style ordering: case-insensitive, with runs of digits compared by value.
pub fn natural_cmp(mut a: &str, mut b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    while let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) {
        let order = if x.is_ascii_digit() && y.is_ascii_digit() {
            let (n, rest_a) = a.split_at(a.bytes().take_while(u8::is_ascii_digit).count());
            let (m, rest_b) = b.split_at(b.bytes().take_while(u8::is_ascii_digit).count());
            (a, b) = (rest_a, rest_b);
            n.trim_start_matches('0').len().cmp(&m.trim_start_matches('0').len()).then(n.cmp(m))
        } else {
            a = &a[x.len_utf8()..];
            b = &b[y.len_utf8()..];
            x.to_lowercase().cmp(y.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    a.is_empty().cmp(&b.is_empty()).reverse()
}
