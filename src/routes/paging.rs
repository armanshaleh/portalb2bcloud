//! Page numbers, rows per page and column sorting for long tables (audit log, email queue).
//! Sorting only ever uses a column from the caller's allow-list, so user input never reaches the SQL.

use serde::{Deserialize, Serialize};

pub const PER_CHOICES: [i64; 3] = [25, 50, 100];

#[derive(Deserialize, Default, Clone, Debug)]
pub struct PageQuery {
    pub page: Option<String>,
    pub per: Option<String>,
    pub sort: Option<String>,
    pub dir: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct Pager {
    pub page: i64,
    pub pages: i64,
    pub per: i64,
    pub total: i64,
    pub first: i64,
    pub last: i64,
    pub sort: String,
    pub dir: String,
    /// The other filters of the page, already encoded for a query string.
    pub base: String,
    /// Fragment added to every link (e.g. "#email-queue").
    pub anchor: String,
    pub per_choices: Vec<i64>,
}

/// A sortable column: the key used in links and the SQL expression it orders by.
pub struct Col {
    pub key: &'static str,
    pub sql: &'static str,
}

pub struct Order {
    pub key: &'static str,
    pub sql: &'static str,
    pub desc: bool,
}

impl Order {
    pub fn clause(&self, tiebreak: &str) -> String {
        format!("{} {} NULLS LAST, {tiebreak}", self.sql, if self.desc { "DESC" } else { "ASC" })
    }
}

impl PageQuery {
    pub fn per(&self) -> i64 {
        self.per.as_deref().and_then(|p| p.parse().ok()).filter(|p| PER_CHOICES.contains(p)).unwrap_or(PER_CHOICES[0])
    }

    /// The chosen column (the first one when the key is unknown) and direction (newest/largest first by default).
    pub fn order(&self, cols: &[Col]) -> Order {
        let col = self.sort.as_deref().and_then(|k| cols.iter().find(|c| c.key == k)).unwrap_or(&cols[0]);
        Order { key: col.key, sql: col.sql, desc: self.dir.as_deref() != Some("asc") }
    }

    /// LIMIT and OFFSET for a table of `total` rows, plus the pager for the template.
    pub fn pager(&self, total: i64, order: &Order, filters: &[(&str, &str)], anchor: &str) -> (i64, i64, Pager) {
        let per = self.per();
        let pages = ((total + per - 1) / per).max(1);
        let page = self.page.as_deref().and_then(|p| p.parse::<i64>().ok()).unwrap_or(1).clamp(1, pages);
        let offset = (page - 1) * per;
        let base = filters
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("{k}={}", encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        let pager = Pager {
            page,
            pages,
            per,
            total,
            first: if total == 0 { 0 } else { offset + 1 },
            last: (offset + per).min(total),
            sort: order.key.to_string(),
            dir: if order.desc { "desc".into() } else { "asc".into() },
            base,
            anchor: anchor.to_string(),
            per_choices: PER_CHOICES.to_vec(),
        };
        (per, offset, pager)
    }
}

impl PageQuery {
    /// Halaman dari daftar yang sudah urut di memori (daftar kanvas dengan "Per Halaman" + pager).
    pub fn slice<T>(&self, items: Vec<T>, filters: &[(&str, &str)]) -> (Vec<T>, Pager) {
        const DEFAULT: [Col; 1] = [Col { key: "created", sql: "created_at" }];
        let order = self.order(&DEFAULT);
        let (per, offset, pager) = self.pager(items.len() as i64, &order, filters, "");
        (items.into_iter().skip(offset as usize).take(per as usize).collect(), pager)
    }
}

/// Percent-encodes a query-string value.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLS: &[Col] = &[Col { key: "time", sql: "created_at" }, Col { key: "to", sql: "to_addr" }];

    #[test]
    fn unknown_sort_and_per_fall_back() {
        let q = PageQuery { page: Some("99".into()), per: Some("7".into()), sort: Some("drop table".into()), dir: Some("asc".into()) };
        let o = q.order(COLS);
        assert_eq!(o.sql, "created_at");
        assert!(!o.desc);
        let (limit, offset, p) = q.pager(60, &o, &[("q", "a b&c"), ("status", "")], "#x");
        assert_eq!((limit, offset, p.page, p.pages), (25, 50, 3, 3));
        assert_eq!((p.first, p.last), (51, 60));
        assert_eq!(p.base, "q=a+b%26c");
    }

    #[test]
    fn empty_table_has_one_page() {
        let q = PageQuery::default();
        let o = q.order(COLS);
        let (_, offset, p) = q.pager(0, &o, &[], "");
        assert_eq!((offset, p.page, p.pages, p.first, p.last), (0, 1, 1, 0, 0));
        assert!(o.desc);
    }
}
