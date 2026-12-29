//! Experimental research screen for offline counterparty concentration analysis.
//! The API may change. A flag calls for review and does not establish intent.
//! Integration with `MarketSurveillance` requires a separate decision.

#[derive(Debug, thiserror::Error)]
pub enum ScreenError {
    #[error("window must be positive")]
    InvalidWindow,
    #[error("invalid trade at {0}")]
    InvalidTrade(usize),
    #[error("missing identifier at {0}")]
    MissingIdentifier(usize),
}
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Debug)]
pub struct Trade {
    /// Unix seconds, UTC.
    pub timestamp: i64,
    pub buyer: String,
    pub seller: String,
    pub price: f64,
    pub quantity: u64,
    pub market: String,
}

/// Return one review flag per input row. Each non-overlapping window is
/// evaluated at its close. Includes ambiguous hubs. Never use the flag before the end of that window.
pub fn screen(rows: &[Trade], window_seconds: i64) -> Result<Vec<bool>, ScreenError> {
    Ok(classify(rows, window_seconds)?
        .into_iter()
        .map(|x| x != Signal::Unflagged)
        .collect())
}

/// A deferred row might be a legitimate dealer or a planted hub.
/// Keep it visible in reports instead of treating it as verified clean.
#[derive(Debug, Copy, Clone, PartialEq, Eq, serde::Serialize)]
pub enum Signal {
    Unflagged,
    Review,
    AmbiguousHub,
}

/// Classify at window close, preserving row order. Two-account pairs remain
/// reviewable because either endpoint necessarily touches every trade.
pub fn classify(rows: &[Trade], window_seconds: i64) -> Result<Vec<Signal>, ScreenError> {
    phase(rows, window_seconds, 0)
}

/// Offline only. Wait until BOTH windows close. Keep ambiguous classifications
/// if the windows disagree and count a row at most once.
pub fn staggered(rows: &[Trade], window_seconds: i64) -> Result<Vec<Signal>, ScreenError> {
    let mut primary = classify(rows, window_seconds)?;
    if window_seconds > 1 {
        for (x, y) in primary
            .iter_mut()
            .zip(phase(rows, window_seconds, window_seconds / 2)?)
        {
            if *x == Signal::Unflagged || y == Signal::AmbiguousHub {
                *x = y;
            }
        }
    }
    Ok(primary)
}

fn phase(rows: &[Trade], window_seconds: i64, offset: i64) -> Result<Vec<Signal>, ScreenError> {
    if window_seconds <= 0 {
        return Err(ScreenError::InvalidWindow);
    }
    let mut buckets = BTreeMap::new();
    for (i, t) in rows.iter().enumerate() {
        if !t.price.is_finite() || t.price < 0.0 || t.quantity == 0 {
            return Err(ScreenError::InvalidTrade(i));
        }
        if [&t.market, &t.buyer, &t.seller]
            .iter()
            .any(|s| s.trim().is_empty())
        {
            return Err(ScreenError::MissingIdentifier(i));
        }
        if t.buyer != t.seller {
            buckets
                .entry((
                    &t.market,
                    (i128::from(t.timestamp) - i128::from(offset))
                        .div_euclid(i128::from(window_seconds)),
                ))
                .or_insert_with(Vec::new)
                .push(i);
        }
    }
    let mut flags = vec![Signal::Unflagged; rows.len()];
    for ids in buckets.values() {
        let mut volume = BTreeMap::<&str, u128>::new();
        let mut edges = BTreeMap::new();
        for &i in ids {
            let t = &rows[i];
            let (a, b) = (t.buyer.as_str(), t.seller.as_str());
            let q = u128::from(t.quantity);
            *volume.entry(a).or_default() += q;
            *volume.entry(b).or_default() += q;
            let edge = edges.entry((a.min(b), a.max(b))).or_insert((0u128, 0usize));
            edge.0 += q;
            edge.1 += 1;
        }
        // Connect repeat counterparties only if their edge represents at least
        // 10% of each end's traded quantity.
        let mut graph = BTreeMap::<&str, Vec<&str>>::new();
        for ((a, b), (q, count)) in edges {
            if count >= 2 && q * 10 >= volume[a].max(volume[b]) {
                graph.entry(a).or_default().push(b);
                graph.entry(b).or_default().push(a);
            }
        }
        let mut group = BTreeMap::new();
        let mut seen = BTreeSet::new();
        for &root in graph.keys() {
            if !seen.insert(root) {
                continue;
            }
            let mut stack = vec![root];
            while let Some(a) = stack.pop() {
                group.insert(a, root);
                for &b in &graph[a] {
                    if seen.insert(b) {
                        stack.push(b);
                    }
                }
            }
        }
        // A trade leaving a component counts once against its closure.
        let mut internal = BTreeMap::<&str, (u128, Vec<usize>)>::new();
        let mut outside = BTreeMap::<&str, u128>::new();
        for &i in ids {
            let t = &rows[i];
            let a = group.get(t.buyer.as_str()).copied();
            let b = group.get(t.seller.as_str()).copied();
            if let (Some(g), Some(h)) = (a, b) {
                if g == h {
                    let e = internal.entry(g).or_default();
                    e.0 += u128::from(t.quantity);
                    e.1.push(i);
                    continue;
                }
            }
            for g in [a, b].into_iter().flatten() {
                *outside.entry(g).or_default() += u128::from(t.quantity);
            }
        }
        for (g, (inside, indices)) in internal {
            if indices.len() < 10 || inside < 2 * outside.get(g).copied().unwrap_or(0) {
                continue;
            }
            // Reject one-directional customer flow. A balanced legitimate
            // dealer can still look like a ring in these fields alone.
            let mut flows = BTreeMap::new();
            for &i in &indices {
                let t = &rows[i];
                flows.entry(&t.buyer).or_insert((0u128, 0u128)).0 += u128::from(t.quantity);
                flows.entry(&t.seller).or_insert((0u128, 0u128)).1 += u128::from(t.quantity);
            }
            let matched: u128 = flows.values().map(|&(buy, sell)| buy.min(sell)).sum();
            if matched * 5 >= inside * 3 {
                // Defer dealer-like stars even with small cross trades.
                // Require at least 95% of internal volume at one endpoint.
                let hub = flows.len() > 2
                    && flows
                        .values()
                        .any(|&(buy, sell)| buy + sell >= inside - inside / 20);
                let decision = if hub {
                    Signal::AmbiguousHub
                } else {
                    Signal::Review
                };
                for i in indices {
                    flags[i] = decision;
                }
            }
        }
    }
    Ok(flags)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(i: usize) -> Trade {
        Trade {
            timestamp: 100,
            buyer: format!("{}", i % 3),
            seller: format!("{}", (i + 1) % 3),
            price: 0.5,
            quantity: 1,
            market: "m".into(),
        }
    }
    #[test]
    fn historical_boundaries() {
        let mut rows: Vec<_> = (0..10).map(row).collect();
        assert_eq!(screen(&rows, 60).unwrap(), vec![true; 10]);
        rows[0].timestamp = 120;
        assert_eq!(screen(&rows, 60).unwrap(), vec![false; 10]);
        rows[0].timestamp = 100;
        rows[0].market = "other".into();
        assert_eq!(screen(&rows, 60).unwrap(), vec![false; 10]);
        assert!(screen(&rows, 0).is_err());
        rows[0].quantity = 0;
        assert!(screen(&rows, 60).is_err());
    }
    #[test]
    fn closure_uses_volume_and_preserves_input_order() {
        let mut rows: Vec<_> = (0..12).map(row).collect();
        for i in 0..4 {
            let mut t = row(i);
            t.seller = format!("external-{i}");
            rows.push(t);
        }
        let mut flags = screen(&rows, 60).unwrap();
        assert_eq!(flags.iter().filter(|&&x| x).count(), 12);
        rows.reverse();
        flags.reverse();
        assert_eq!(screen(&rows, 60).unwrap(), flags);
        rows[0].quantity = 4;
        assert_eq!(screen(&rows, 60).unwrap(), vec![false; 16]);
    }

    #[test]
    fn one_direction_is_not_a_ring() {
        let mut rows: Vec<_> = (0..20).map(row).collect();
        for t in &mut rows {
            t.buyer = "dealer".into();
        }
        assert_eq!(screen(&rows, 60).unwrap(), vec![false; 20]);
    }

    #[test]
    fn reciprocal_hub_is_deferred_even_when_sides_or_quantities_vary() {
        let mut rows: Vec<_> = (0..24).map(row).collect();
        for (i, t) in rows.iter_mut().enumerate() {
            t.buyer = "dealer".into();
            t.seller = format!("client-{}", (i / 2) % 3);
            t.quantity = 1 + ((i / 2) % 3) as u64;
            if i % 2 == 1 {
                std::mem::swap(&mut t.buyer, &mut t.seller);
            }
        }
        assert_eq!(classify(&rows, 60).unwrap(), vec![Signal::AmbiguousHub; 24]);
        assert_eq!(screen(&rows, 60).unwrap(), vec![true; 24]);
        rows.reverse();
        assert_eq!(classify(&rows, 60).unwrap(), vec![Signal::AmbiguousHub; 24]);
        for t in &mut rows {
            if t.buyer != "dealer" {
                t.buyer = "other".into();
            }
            if t.seller != "dealer" {
                t.seller = "other".into();
            }
        }
        assert_eq!(screen(&rows, 60).unwrap(), vec![true; 24]);
    }

    #[test]
    fn hub_boundary_uses_quantity_not_rows() {
        let mut rows: Vec<_> = (0..20).map(row).collect();
        for (i, t) in rows.iter_mut().enumerate() {
            t.buyer = "hub".into();
            t.seller = format!("client-{}", (i / 2) % 2);
            t.quantity = 19;
            if i % 2 == 1 {
                std::mem::swap(&mut t.buyer, &mut t.seller);
            }
        }
        rows.push(Trade {
            buyer: "client-0".into(),
            seller: "client-1".into(),
            quantity: 20,
            ..row(0)
        });
        assert_eq!(classify(&rows, 60).unwrap(), vec![Signal::AmbiguousHub; 21]);
        rows[20].quantity = 21;
        assert_eq!(classify(&rows, 60).unwrap(), vec![Signal::Review; 21]);
    }

    #[test]
    fn staggered_recovers_split_without_double_counting() {
        let mut rows: Vec<_> = (0..12).map(row).collect();
        for split in [3, 6, 9] {
            for (i, t) in rows.iter_mut().enumerate() {
                t.timestamp = if i < split { -1 } else { 0 };
            }
            assert_eq!(classify(&rows, 3600).unwrap(), vec![Signal::Unflagged; 12]);
            assert_eq!(staggered(&rows, 3600).unwrap(), vec![Signal::Review; 12]);
        }
        rows[0].timestamp = i64::MIN;
        rows[1].timestamp = i64::MAX;
        assert_eq!(staggered(&rows, 3600).unwrap()[..2], [Signal::Unflagged; 2]);
        assert!(staggered(&rows, 0).is_err());
    }
}
