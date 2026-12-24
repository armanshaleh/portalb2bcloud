//! Pure business math: Coretax DJP totals, pre-order lines, billing lifecycle, pro-rata.
//! All money is whole rupiah (`i64`). Quantities may be fractional (`Decimal`).

use chrono::{Datelike, NaiveDate};
use rust_decimal::prelude::*;

pub const VAT_PERCENT: i64 = 12;
/// Bea meterai: company policy stamps paid receipts above Rp 10.000.000 (Rp 10.000 stamp).
pub const STAMP_DUTY: i64 = 10_000;
pub const STAMP_RECEIPT_THRESHOLD: i64 = 10_000_000;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Line {
    pub description: String,
    pub quantity: Decimal,
    pub unit_price: i64,
}

impl Line {
    pub fn amount(&self) -> i64 {
        (self.quantity * Decimal::from(self.unit_price))
            .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero)
            .to_i64()
            .unwrap_or(i64::MAX)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub struct Totals {
    pub subtotal: i64,
    pub dpp: i64,
    pub vat: i64,
    pub stamp_duty: i64,
    pub total: i64,
}

/// Rounds `n / d` to the nearest integer, halves away from zero (non-negative inputs).
fn div_round(n: i64, d: i64) -> i64 {
    (n + d / 2) / d
}

/// ENT (PKP, berfaktur): DPP = 11/12 × subtotal, PPN 12% of DPP. IND (non-faktur): no VAT, DPP = subtotal.
/// Stamp duty is never added to the bill: a physical stamp goes on the paid receipt (see `receipt_needs_stamp`).
pub fn compute_totals(items: &[Line], is_ent: bool) -> Totals {
    let subtotal: i64 = items.iter().map(Line::amount).sum();
    let dpp = if is_ent { div_round(subtotal * 11, 12) } else { subtotal };
    let vat = if is_ent { div_round(dpp * VAT_PERCENT, 100) } else { 0 };
    Totals { subtotal, dpp, vat, stamp_duty: 0, total: subtotal + vat }
}

/// Seperti `compute_totals`, tetapi `exempt` rupiah dari subtotal tidak kena PPN (biaya bulanan Internet Partnership).
/// Instalasi tetap kena PPN.
pub fn compute_totals_exempt(items: &[Line], exempt: i64, is_ent: bool) -> Totals {
    let t = compute_totals(items, is_ent);
    if exempt <= 0 || !is_ent {
        return t;
    }
    let base = (t.subtotal - exempt).max(0);
    let dpp = div_round(base * 11, 12);
    let vat = div_round(dpp * VAT_PERCENT, 100);
    Totals { subtotal: t.subtotal, dpp, vat, stamp_duty: t.stamp_duty, total: t.subtotal + vat + t.stamp_duty }
}

/// Paid receipts of enterprise customers above Rp 10.000.000 get a stamp box; personal customers never do.
pub fn receipt_needs_stamp(is_ent: bool, paid: bool, total: i64) -> bool {
    is_ent && paid && total > STAMP_RECEIPT_THRESHOLD
}

pub fn cycle_months(cycle: &str) -> i64 {
    match cycle {
        "QUARTERLY" => 3,
        "ANNUALLY" => 12,
        _ => 1,
    }
}

/// Quotation lines for a pre-order: recurring fee × cycle months × qty, plus one-time setup fee × qty.
pub fn preorder_lines(name: &str, unit_price: i64, setup_fee: i64, quantity: i64, cycle: &str) -> Vec<Line> {
    let months = cycle_months(cycle);
    let mut lines = vec![Line {
        description: format!("{name} ({}, {months} mo)", cycle.to_lowercase()),
        quantity: Decimal::from(quantity),
        unit_price: unit_price * months,
    }];
    if setup_fee > 0 {
        lines.push(Line { description: format!("{name} — one-time setup fee"), quantity: Decimal::from(quantity), unit_price: setup_fee });
    }
    lines
}

pub const STAGES: [&str; 5] = ["REMIND_7", "REMIND_3", "OVERDUE_1", "SUSPEND_7", "TERMINATE_30"];

pub fn days_from_due(due: NaiveDate, today: NaiveDate) -> i64 {
    (today - due).num_days()
}

/// Highest stage reached today that is newer than the last stage already applied.
pub fn next_stage(due: NaiveDate, today: NaiveDate, last: Option<&str>) -> Option<&'static str> {
    let d = days_from_due(due, today);
    let reached = if d >= 30 {
        "TERMINATE_30"
    } else if d >= 7 {
        "SUSPEND_7"
    } else if d >= 1 {
        "OVERDUE_1"
    } else if d >= -3 {
        "REMIND_3"
    } else if d >= -7 {
        "REMIND_7"
    } else {
        return None;
    };
    let idx = |s: &str| STAGES.iter().position(|x| *x == s);
    let last_idx = last.and_then(idx).map(|i| i as i64).unwrap_or(-1);
    (idx(reached).unwrap() as i64 > last_idx).then_some(reached)
}

pub fn stage_copy(stage: &str, doc_number: &str) -> (&'static str, String) {
    match stage {
        "REMIND_7" => ("Payment reminder (7 days)", format!("{doc_number} is due in 7 days.")),
        "REMIND_3" => ("Payment reminder (3 days)", format!("{doc_number} is due in 3 days.")),
        "OVERDUE_1" => ("Invoice overdue", format!("{doc_number} is overdue. Please pay or tell us when you will pay.")),
        "SUSPEND_7" => ("Invoice 7 days overdue", format!("{doc_number} is 7 days overdue. Please pay or agree a payment date with us.")),
        _ => ("Invoice 30 days overdue", format!("{doc_number} is 30 days overdue. Services may be suspended after three unpaid months.")),
    }
}

fn days_in_month(y: i32, m: u32) -> u32 {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    NaiveDate::from_ymd_opt(ny, nm, 1).unwrap().pred_opt().unwrap().day()
}

/// Pro-rata charge for activation mid-month (inclusive of activation day).
pub fn pro_rata(monthly_price: i64, activation: NaiveDate) -> i64 {
    let days = days_in_month(activation.year(), activation.month()) as i64;
    let remaining = days - activation.day() as i64 + 1;
    div_round(monthly_price * remaining, days)
}

#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct ReportTotals {
    pub invoiced: i64,
    pub paid: i64,
    pub outstanding: i64,
    pub vat: i64,
}

/// Only released invoices count; VAT is counted from paid invoices only.
pub fn report_totals<'a>(docs: impl IntoIterator<Item = (&'a str, &'a str, i64, i64)>) -> ReportTotals {
    let mut t = ReportTotals::default();
    for (doc_type, status, total, vat) in docs {
        if doc_type != "INV" || !matches!(status, "APPROVED" | "SENT" | "PAID") {
            continue;
        }
        t.invoiced += total;
        if status == "PAID" {
            t.paid += total;
            t.vat += vat;
        } else {
            t.outstanding += total;
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partnership_vat_only_on_installation() {
        let lines = preorder_lines("Internet Partnership", 6_200_000, 2_500_000, 1, "MONTHLY");
        let t = compute_totals_exempt(&lines, 6_200_000, true);
        assert_eq!((t.subtotal, t.dpp, t.vat, t.total), (8_700_000, 2_291_667, 275_000, 8_975_000));
        let monthly = compute_totals_exempt(&lines[..1], 6_200_000, true);
        assert_eq!((monthly.vat, monthly.total), (0, 6_200_000));
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn line(q: i64, p: i64) -> Line {
        Line { description: "x".into(), quantity: Decimal::from(q), unit_price: p }
    }

    #[test]
    fn ent_dpp_and_vat() {
        let t = compute_totals(&[line(1, 12_000_000)], true);
        assert_eq!(t.dpp, 11_000_000);
        assert_eq!(t.vat, 1_320_000);
        assert_eq!(t.stamp_duty, 0);
        assert_eq!(t.total, 12_000_000 + 1_320_000);
    }
    #[test]
    fn stamp_only_on_paid_enterprise_receipts_above_10_juta() {
        assert!(receipt_needs_stamp(true, true, 10_000_001));
        assert!(!receipt_needs_stamp(true, true, 10_000_000));
        assert!(!receipt_needs_stamp(true, true, 7_500_000));
        assert!(!receipt_needs_stamp(true, false, 50_000_000));
        assert!(!receipt_needs_stamp(false, true, 50_000_000));
    }
    #[test]
    fn ind_has_no_vat() {
        assert_eq!(compute_totals(&[line(2, 500_000)], false).vat, 0);
    }
    #[test]
    fn fractional_quantity_rounds() {
        let l = Line { description: "x".into(), quantity: Decimal::new(15, 1), unit_price: 333 };
        assert_eq!(l.amount(), 500); // 499.5 → 500
    }
    #[test]
    fn lifecycle_stages() {
        assert_eq!(next_stage(d("2026-11-20"), d("2026-11-13"), None), Some("REMIND_7"));
        assert_eq!(next_stage(d("2026-11-20"), d("2026-11-17"), Some("REMIND_7")), Some("REMIND_3"));
        assert_eq!(next_stage(d("2026-11-20"), d("2026-11-21"), Some("REMIND_3")), Some("OVERDUE_1"));
        assert_eq!(next_stage(d("2026-11-20"), d("2026-11-27"), Some("OVERDUE_1")), Some("SUSPEND_7"));
        assert_eq!(next_stage(d("2026-11-20"), d("2026-12-20"), Some("SUSPEND_7")), Some("TERMINATE_30"));
        assert_eq!(next_stage(d("2026-11-20"), d("2026-11-28"), Some("SUSPEND_7")), None);
        assert_eq!(next_stage(d("2026-11-20"), d("2026-11-12"), None), None);
    }
    #[test]
    fn pro_rata_half_month() {
        assert_eq!(pro_rata(3_000_000, d("2026-11-16")), 1_500_000);
        assert_eq!(pro_rata(3_100_000, d("2026-02-01")), 3_100_000);
    }
    #[test]
    fn preorder_lines_quarterly_and_setup() {
        let l = preorder_lines("Rack", 1_000_000, 0, 2, "QUARTERLY");
        assert_eq!(l, vec![Line { description: "Rack (quarterly, 3 mo)".into(), quantity: Decimal::from(2), unit_price: 3_000_000 }]);
        let l = preorder_lines("Rack", 1_000_000, 500_000, 1, "MONTHLY");
        assert_eq!(l[1].unit_price, 500_000);
        assert_eq!(compute_totals(&l, false).total, 1_500_000);
    }
    #[test]
    fn report_counts_only_released() {
        let statuses = ["PENDING_APPROVAL", "REJECTED", "CANCELLED", "APPROVED", "SENT", "PAID"];
        let t = report_totals(statuses.iter().map(|s| ("INV", *s, 1_110_000, 110_000)));
        assert_eq!(t, ReportTotals { invoiced: 3_330_000, paid: 1_110_000, outstanding: 2_220_000, vat: 110_000 });
    }
}
