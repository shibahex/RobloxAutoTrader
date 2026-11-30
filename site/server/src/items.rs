//! Rolimons item names, so item ID settings show names and can be searched.
//! Loaded once on first use and kept for an hour.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;
use shared::ItemInfo;

const URL: &str = "https://api.rolimons.com/items/v2/itemdetails";
const KEEP: Duration = Duration::from_secs(3600);

#[derive(Default)]
pub struct Items {
    cache: Mutex<Option<(Instant, HashMap<String, ItemInfo>)>>,
}

/// What an item counts as for `metric` ("overall", "value", "rap"/"algo").
fn worth(item: &ItemInfo, metric: &str) -> i64 {
    match metric {
        "value" => item.rolimons_value.unwrap_or(0),
        "rap" | "algo" => item.rap,
        _ => item.value,
    }
}

impl Items {
    /// Blocking (network on first use).
    pub fn lookup(&self, ids: &[String]) -> Result<Vec<ItemInfo>, String> {
        self.with(|items| ids.iter().filter_map(|id| items.get(id).cloned()).collect())
    }

    /// Exact acronym / name matches first, then names starting with it, then
    /// names containing it.
    pub fn search(&self, query: &str) -> Result<Vec<ItemInfo>, String> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        if q.chars().all(|c| c.is_ascii_digit()) {
            return self.lookup(&[q]);
        }
        self.with(|items| {
            let mut hits: Vec<(u8, &ItemInfo)> = items
                .values()
                .filter_map(|item| {
                    let name = item.name.to_lowercase();
                    let rank = if item.acronym.to_lowercase() == q || name == q {
                        0
                    } else if name.starts_with(&q) {
                        1
                    } else if name.contains(&q) {
                        2
                    } else {
                        return None;
                    };
                    Some((rank, item))
                })
                .collect();
            hits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.value.cmp(&a.1.value)));
            hits.into_iter().take(12).map(|(_, i)| i.clone()).collect()
        })
    }

    /// A trade with real items that fits a profit range: something worth
    /// about `around` to give (or one of `mine`, an account's items), and 1-2
    /// items to get back worth between give + min and give + max. min/max
    /// are config text ("100", "0.08" = 8%, "None"). `seed` picks a different
    /// example each time. `metric`: which number the range is about:
    /// "overall" (value, or RAP for items without one), "value" (Rolimons
    /// value only) or "rap". Up to MORE other fitting gets come in `more`.
    pub fn example(
        &self,
        min: &str,
        max: &str,
        around: i64,
        seed: u64,
        metric: &str,
        mine: Option<&[ItemInfo]>,
    ) -> Result<shared::ProfitExample, String> {
        const MORE: usize = 20;
        let worth = |i: &ItemInfo| worth(i, metric);
        fn amount(text: &str, base: f64) -> Option<f64> {
            let n: f64 = text.trim().replace(',', "").parse().ok()?;
            Some(if n != 0.0 && n.abs() < 1.0 { base * n } else { n })
        }
        self.with(|items| {
            // Valued, not projected: the kind of item a trade is judged on
            let mut pool: Vec<&ItemInfo> = items
                .values()
                .filter(|i| i.rolimons_value.is_some() && !i.projected && worth(i) > 0 && i.rap > 0)
                .collect();
            pool.sort_by_key(|i| worth(i));
            let give = match mine {
                // One of the account's items with a worth in this metric
                Some(mine) => {
                    let mut usable: Vec<&ItemInfo> = mine.iter().filter(|i| worth(i) > 0).collect();
                    usable.sort_by_key(|i| std::cmp::Reverse(worth(i)));
                    usable.dedup_by_key(|i| i.id.clone());
                    usable.get((seed as usize) % usable.len().max(1)).map(|i| (*i).clone())
                }
                None => {
                    let mut near: Vec<_> =
                        pool.iter().filter(|i| worth(i) >= around / 2 && worth(i) <= around * 2).collect();
                    near.sort_by_key(|i| (worth(i) - around).abs());
                    near.truncate(12);
                    near.get((seed as usize) % near.len().max(1)).map(|i| (**i).clone())
                }
            };
            let Some(give) = give else {
                return Err(match mine {
                    Some(_) => "That account has no items with a price for this.".to_string(),
                    None => "No items to make an example with.".to_string(),
                });
            };
            let base = worth(&give) as f64;
            let low = amount(min, base).map(|a| (base + a).ceil() as i64);
            let high = amount(max, base).map(|a| (base + a).floor() as i64);
            let (lo, hi) = (low.unwrap_or(worth(&give) + 1), high.unwrap_or(worth(&give) * 2));
            let empty = || shared::ProfitExample {
                give: vec![give.clone()],
                get: vec![],
                low,
                high,
                algo: Default::default(),
                more: vec![],
                pinned_get: false,
            };
            if hi < lo {
                return Ok(empty());
            }
            let target = (lo + hi) / 2;
            let fits = |v: i64| v >= lo && v <= hi;
            let others: Vec<&&ItemInfo> = pool.iter().filter(|i| i.id != give.id).collect();
            // Every way found: one item in range, or a big one plus the one
            // that fills the gap best. Closest to the middle first.
            let mut ways: Vec<(i64, Vec<ItemInfo>)> = others
                .iter()
                .filter(|i| fits(worth(i)))
                .map(|i| ((worth(i) - target).abs(), vec![(**i).clone()]))
                .collect();
            for a in others.iter().filter(|i| worth(i) < hi).rev().take(120) {
                let need = target - worth(a);
                let at = others.partition_point(|i| worth(i) < need);
                for b in others[at.saturating_sub(1)..(at + 1).min(others.len())].iter() {
                    let total = worth(a) + worth(b);
                    if b.id != a.id && fits(total) && worth(b) <= worth(a) {
                        ways.push(((total - target).abs(), vec![(**a).clone(), (**b).clone()]));
                    }
                }
            }
            if ways.is_empty() {
                return Ok(empty());
            }
            ways.sort_by_key(|(off, w)| (*off, w.len()));
            // Shown first: seed varies it among the closest
            let first = (seed as usize / 3) % ways.len().min(5);
            let get = ways.remove(first).1;
            let more = ways.into_iter().take(MORE).map(|(_, w)| w).collect();
            Ok(shared::ProfitExample {
                give: vec![give.clone()],
                get,
                low,
                high,
                algo: Default::default(),
                more,
                pinned_get: false,
            })
        })?
    }

    /// The other way round: you get `want` (say a Mass Sender item), and the
    /// bot finds 1-3 items to give (from `mine`, or any) so the win lands in
    /// min..max. A % is of what you give, like the bot counts it.
    pub fn example_for(
        &self,
        want: Vec<ItemInfo>,
        min: &str,
        max: &str,
        seed: u64,
        metric: &str,
        mine: Option<&[ItemInfo]>,
    ) -> Result<shared::ProfitExample, String> {
        const MORE: usize = 20;
        let worth = |i: &ItemInfo| worth(i, metric);
        let get: i64 = want.iter().map(worth).sum();
        if get <= 0 {
            return Err("The items you want have no price for this.".into());
        }
        // What you give, G: get - G must be within min..max. A % (between
        // -1 and 1) is of G: get >= G * (1 + p), so G <= get / (1 + p).
        fn limit(text: &str, get: i64) -> Option<f64> {
            let n: f64 = text.trim().replace(',', "").parse().ok()?;
            Some(if n != 0.0 && n.abs() < 1.0 { get as f64 / (1.0 + n) } else { get as f64 - n })
        }
        let hi = limit(min, get).unwrap_or(get as f64 * 1.5).floor() as i64;
        let lo = limit(max, get).unwrap_or(get as f64 * 0.5).ceil().max(1.0) as i64;
        let wanted: Vec<String> = want.iter().map(|i| i.id.clone()).collect();
        self.with(|items| {
            let mut pool: Vec<ItemInfo> = match mine {
                Some(mine) => mine.to_vec(),
                None => items
                    .values()
                    .filter(|i| i.rolimons_value.is_some() && !i.projected && i.rap > 0)
                    .cloned()
                    .collect(),
            };
            pool.retain(|i| worth(i) > 0 && !wanted.contains(&i.id));
            pool.sort_by_key(|i| worth(i));
            pool.dedup_by_key(|i| i.id.clone());
            let empty = |more| shared::ProfitExample {
                give: vec![],
                get: want.clone(),
                low: Some(lo),
                high: Some(hi),
                algo: Default::default(),
                more,
                pinned_get: true,
            };
            if hi < lo || pool.is_empty() {
                return Ok(empty(vec![]));
            }
            let target = (lo + hi) / 2;
            let fits = |v: i64| v >= lo && v <= hi;
            let at = |need: i64| pool.partition_point(|i| worth(i) < need);
            let mut ways: Vec<(i64, Vec<ItemInfo>)> = Vec::new();
            for i in &pool {
                if fits(worth(i)) {
                    ways.push(((worth(i) - target).abs(), vec![i.clone()]));
                }
            }
            // Two or three: the biggest items under the top, then the ones
            // that fill the gap best
            let big: Vec<&ItemInfo> = pool.iter().filter(|i| worth(i) < hi).rev().take(80).collect();
            for (n, a) in big.iter().enumerate() {
                let need = target - worth(a);
                let k = at(need);
                for b in pool[k.saturating_sub(1)..(k + 1).min(pool.len())].iter() {
                    if b.id != a.id && worth(b) <= worth(a) && fits(worth(a) + worth(b)) {
                        ways.push(((worth(a) + worth(b) - target).abs(), vec![(*a).clone(), b.clone()]));
                    }
                }
                if n < 25 {
                    for b in big.iter().skip(n + 1).take(25) {
                        let need = target - worth(a) - worth(b);
                        if need <= 0 {
                            continue;
                        }
                        let k = at(need);
                        for c in pool[k.saturating_sub(1)..(k + 1).min(pool.len())].iter() {
                            let total = worth(a) + worth(b) + worth(c);
                            if c.id != a.id && c.id != b.id && worth(c) <= worth(b) && fits(total) {
                                ways.push(((total - target).abs(), vec![(*a).clone(), (*b).clone(), c.clone()]));
                            }
                        }
                    }
                }
            }
            if ways.is_empty() {
                return Ok(empty(vec![]));
            }
            ways.sort_by_key(|(off, w)| (*off, w.len()));
            ways.dedup_by(|a, b| {
                let ids = |w: &Vec<ItemInfo>| {
                    let mut v: Vec<&str> = w.iter().map(|i| i.id.as_str()).collect();
                    v.sort();
                    v.join(",")
                };
                ids(&a.1) == ids(&b.1)
            });
            let first = (seed as usize / 3) % ways.len().min(5);
            let give = ways.remove(first).1;
            let more = ways.into_iter().take(MORE).map(|(_, w)| w).collect();
            Ok(shared::ProfitExample { give, ..empty(more) })
        })?
    }

    /// Every item `keep` picks (blocking, network on first use).
    pub fn all_where(&self, keep: impl Fn(&ItemInfo) -> bool) -> Result<Vec<ItemInfo>, String> {
        self.with(|items| items.values().filter(|i| keep(i)).cloned().collect())
    }

    fn with<T>(&self, read: impl FnOnce(&HashMap<String, ItemInfo>) -> T) -> Result<T, String> {
        let mut cache = self.cache.lock().map_err(|_| "item cache broke")?;
        let stale = cache.as_ref().is_none_or(|(at, _)| at.elapsed() > KEEP);
        if stale {
            *cache = Some((Instant::now(), fetch()?));
        }
        Ok(read(&cache.as_ref().expect("just filled").1))
    }
}

fn fetch() -> Result<HashMap<String, ItemInfo>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).build().into();
    let body: Value = agent
        .get(URL)
        .call()
        .map_err(|e| format!("Couldn't reach Rolimons for item names: {e}"))?
        .body_mut()
        .read_json()
        .map_err(|e| format!("Rolimons sent something unexpected: {e}"))?;
    let items = body.get("items").and_then(Value::as_object).ok_or("Rolimons sent no items")?;
    // [name, acronym, rap, value, default value, demand, trend, projected, hyped, rare]
    Ok(items
        .iter()
        .filter_map(|(id, info)| {
            let info = info.as_array()?;
            Some((
                id.clone(),
                ItemInfo {
                    id: id.clone(),
                    name: info.first()?.as_str()?.trim().to_string(),
                    acronym: info.get(1).and_then(Value::as_str).unwrap_or_default().to_string(),
                    value: info.get(4).and_then(Value::as_i64).unwrap_or_default(),
                    thumb: None,
                    rap: info.get(2).and_then(Value::as_i64).unwrap_or_default(),
                    // -1 = no Rolimons value
                    rolimons_value: info.get(3).and_then(Value::as_i64).filter(|v| *v >= 0),
                    // 1 = projected
                    projected: info.get(7).and_then(Value::as_i64) == Some(1),
                },
            ))
        })
        .collect())
}
