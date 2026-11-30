//! Two hand-drawn SVG charts: a line chart (a player's value over time) and
//! stacked bars (trades per day). Colors come from CSS variables validated for
//! both themes (--c-*), every chart has a legend and a hover readout.

use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::ui::num;

const W: f64 = 720.0;
const H: f64 = 220.0;
const PAD_L: f64 = 56.0;
const PAD_R: f64 = 12.0;
const PAD_T: f64 = 12.0;
const PAD_B: f64 = 28.0;

/// "1.2M", "45k", "900".
fn short(n: f64) -> String {
    let a = n.abs();
    if a >= 1e6 {
        format!("{:.1}M", n / 1e6)
    } else if a >= 1e4 {
        format!("{:.0}k", n / 1e3)
    } else if a >= 1e3 {
        format!("{:.1}k", n / 1e3)
    } else {
        format!("{n:.0}")
    }
}

/// 3-4 round gridline values from 0 (or the minimum) to the top.
fn ticks(lo: f64, hi: f64) -> Vec<f64> {
    let span = (hi - lo).max(1.0);
    let raw = span / 3.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].iter().map(|m| m * mag).find(|s| *s >= raw).unwrap_or(raw);
    // From the step at or under lo to the first step at or over hi, so the
    // top gridline is never below the tallest mark
    let start = (lo / step).floor() * step;
    let end = (hi / step).ceil() * step;
    (0..12).map(|i| start + step * i as f64).take_while(|v| *v <= end + step * 0.01).collect()
}

/// Index under the pointer, from a mouse event on the plot area.
fn hovered(ev: &leptos::ev::MouseEvent, count: usize) -> Option<usize> {
    let target = ev.current_target()?.dyn_into::<web_sys::Element>().ok()?;
    let rect = target.get_bounding_client_rect();
    if rect.width() <= 0.0 || count == 0 {
        return None;
    }
    let x = (ev.client_x() as f64 - rect.left()) / rect.width() * W;
    let plot = W - PAD_L - PAD_R;
    let f = ((x - PAD_L) / plot).clamp(0.0, 1.0);
    Some(((f * (count.max(2) - 1) as f64).round() as usize).min(count - 1))
}

pub struct Series {
    pub name: &'static str,
    /// CSS class giving its color (--c-value...).
    pub class: &'static str,
    pub values: Vec<i64>,
}

/// Lines over time on one axis. `labels`: one per point (dates).
#[component]
pub fn LineChart(labels: Vec<String>, series: Vec<Series>) -> impl IntoView {
    let count = labels.len();
    let all: Vec<f64> = series.iter().flat_map(|s| s.values.iter().map(|v| *v as f64)).collect();
    let (lo, hi) = (all.iter().cloned().fold(f64::MAX, f64::min), all.iter().cloned().fold(f64::MIN, f64::max));
    let pad = ((hi - lo) * 0.08).max(1.0);
    let grid = ticks((lo - pad).max(0.0), hi + pad);
    // The scale runs gridline to gridline
    let (lo, hi) = (grid.first().copied().unwrap_or(0.0), grid.last().copied().unwrap_or(1.0).max(lo + 1.0));
    let x = move |i: usize| PAD_L + (W - PAD_L - PAD_R) * i as f64 / (count.max(2) - 1) as f64;
    let y = move |v: f64| PAD_T + (H - PAD_T - PAD_B) * (1.0 - (v - lo) / (hi - lo));
    let hover = RwSignal::new(None::<usize>);
    let paths: Vec<(&'static str, String)> = series
        .iter()
        .map(|s| {
            let d = s
                .values
                .iter()
                .enumerate()
                .map(|(i, v)| format!("{}{:.1},{:.1}", if i == 0 { "M" } else { "L" }, x(i), y(*v as f64)))
                .collect::<String>();
            (s.class, d)
        })
        .collect();
    let readout: Vec<(&'static str, &'static str, Vec<i64>)> =
        series.iter().map(|s| (s.name, s.class, s.values.clone())).collect();
    let readout = StoredValue::new(readout);
    let labels = StoredValue::new(labels);
    let first = labels.with_value(|l| l.first().cloned().unwrap_or_default());
    let last = labels.with_value(|l| l.last().cloned().unwrap_or_default());

    view! {
        <figure class="chart">
            <div class="legend">
                {series.iter().map(|s| view! {
                    <span class="legend-item"><span class=format!("swatch line {}", s.class)></span>{s.name}</span>
                }).collect_view()}
            </div>
            <div class="chart-box">
                <svg viewBox=format!("0 0 {W} {H}") role="img"
                    on:mousemove=move |ev| hover.set(hovered(&ev, count))
                    on:mouseleave=move |_| hover.set(None)>
                    {grid.iter().map(|v| view! {
                        <line class="grid" x1=PAD_L x2={W - PAD_R} y1=y(*v) y2=y(*v)></line>
                        <text class="axis" x={PAD_L - 8.0} y={y(*v) + 4.0} text-anchor="end">{short(*v)}</text>
                    }).collect_view()}
                    <text class="axis" x=PAD_L y={H - 8.0}>{first}</text>
                    <text class="axis" x={W - PAD_R} y={H - 8.0} text-anchor="end">{last}</text>
                    {paths.into_iter().map(|(class, d)| view! {
                        <path class=format!("series {class}") d=d></path>
                    }).collect_view()}
                    {move || hover.get().map(|i| view! {
                        <line class="crosshair" x1=x(i) x2=x(i) y1=PAD_T y2={H - PAD_B}></line>
                        {readout.with_value(|r| r.iter().map(|(_, class, values)| view! {
                            <circle class=format!("marker {class}") cx=x(i) cy=y(values[i] as f64) r="4.5"></circle>
                        }).collect_view())}
                    })}
                </svg>
                {move || hover.get().map(|i| {
                    let left = x(i) / W * 100.0;
                    view! {
                        <div class="tip" style=format!("left: {left:.1}%")>
                            <strong>{labels.with_value(|l| l[i].clone())}</strong>
                            {readout.with_value(|r| r.iter().map(|(name, class, values)| view! {
                                <span><span class=format!("swatch {class}")></span>{format!("{name} {}", num(values[i]))}</span>
                            }).collect_view())}
                        </div>
                    }
                })}
            </div>
        </figure>
    }
}

/// A day's bar: parts stacked from the bottom, then the rest of `total` as an
/// empty track ("waiting").
pub struct Bar {
    pub label: String,
    pub parts: Vec<u32>,
    pub total: u32,
}

/// Stacked bars. `parts`: (name, CSS class) for each part, bottom first.
#[component]
pub fn StackedBars(bars: Vec<Bar>, parts: Vec<(&'static str, &'static str)>, rest: &'static str) -> impl IntoView {
    let count = bars.len();
    let tallest = bars.iter().map(|b| b.total.max(b.parts.iter().sum())).max().unwrap_or(0).max(1) as f64;
    let grid = ticks(0.0, tallest);
    let top = grid.last().copied().unwrap_or(tallest).max(tallest);
    let slot = (W - PAD_L - PAD_R) / count.max(1) as f64;
    let bar_w = (slot * 0.62).min(34.0);
    let y = move |v: f64| PAD_T + (H - PAD_T - PAD_B) * (1.0 - v / top);
    let hover = RwSignal::new(None::<usize>);
    let bars = StoredValue::new(bars);
    let names = StoredValue::new(parts.clone());

    // One bar: the empty track, then each part with a 2px gap; the top part
    // gets the rounded end
    let draw = move |i: usize| {
        bars.with_value(|bars| {
            let b = &bars[i];
            let cx = PAD_L + slot * (i as f64 + 0.5);
            let x0 = cx - bar_w / 2.0;
            let mut shapes = Vec::new();
            let total = b.total.max(b.parts.iter().sum()) as f64;
            if total > 0.0 {
                shapes.push(
                    view! {
                        <rect class="track" x=x0 width=bar_w y=y(total) height={y(0.0) - y(total)} rx="4"></rect>
                    }
                    .into_any(),
                );
            }
            let mut base = 0.0;
            let last = b.parts.iter().rposition(|p| *p > 0);
            for (k, part) in b.parts.iter().enumerate() {
                if *part == 0 {
                    continue;
                }
                let (y1, y0) = (y(base + *part as f64), y(base));
                let gap = if k > 0 && base > 0.0 { 2.0 } else { 0.0 };
                let h = (y0 - y1 - gap).max(1.0);
                let class = names.with_value(|n| n[k].1);
                let rounded = Some(k) == last;
                shapes.push(if rounded {
                    // Rounded top only: a rect with rx plus a square patch under it
                    view! {
                        <g class=format!("series {class}")>
                            <rect x=x0 width=bar_w y=y1 height=h rx="4"></rect>
                            <rect x=x0 width=bar_w y={y1 + (h / 2.0).min(4.0)} height={(h - 4.0).max(0.0)}></rect>
                        </g>
                    }
                    .into_any()
                } else {
                    view! { <rect class=format!("series {class}") x=x0 width=bar_w y=y1 height=h></rect> }.into_any()
                });
                base += *part as f64;
            }
            shapes.collect_view()
        })
    };

    view! {
        <figure class="chart">
            <div class="legend">
                {parts.iter().map(|(name, class)| view! {
                    <span class="legend-item"><span class=format!("swatch {class}")></span>{*name}</span>
                }).collect_view()}
                <span class="legend-item"><span class="swatch track"></span>{rest}</span>
            </div>
            <div class="chart-box">
                <svg viewBox=format!("0 0 {W} {H}") role="img"
                    on:mousemove=move |ev| hover.set(hovered_bar(&ev, count))
                    on:mouseleave=move |_| hover.set(None)>
                    {grid.iter().map(|v| view! {
                        <line class="grid" x1=PAD_L x2={W - PAD_R} y1=y(*v) y2=y(*v)></line>
                        <text class="axis" x={PAD_L - 8.0} y={y(*v) + 4.0} text-anchor="end">{short(*v)}</text>
                    }).collect_view()}
                    {(0..count).map(|i| {
                        let cx = PAD_L + slot * (i as f64 + 0.5);
                        let label = bars.with_value(|b| b[i].label.clone());
                        // At most ~8 dates under the bars, counting back from the last
                        let step = count.div_ceil(8).max(1);
                        let show = (count - 1 - i).is_multiple_of(step);
                        view! {
                            <g class:dim=move || hover.get().is_some_and(|h| h != i)>{draw(i)}</g>
                            {show.then(|| view! { <text class="axis" x=cx y={H - 8.0} text-anchor="middle">{label}</text> })}
                        }
                    }).collect_view()}
                </svg>
                {move || hover.get().map(|i| {
                    let left = (PAD_L + slot * (i as f64 + 0.5)) / W * 100.0;
                    bars.with_value(|bars| {
                        let b = &bars[i];
                        let waiting = b.total.saturating_sub(b.parts.iter().sum());
                        view! {
                            <div class="tip" style=format!("left: {left:.1}%")>
                                <strong>{format!("{}: {} sent", b.label, b.total)}</strong>
                                {names.with_value(|n| n.iter().zip(&b.parts).map(|((name, class), v)| view! {
                                    <span><span class=format!("swatch {class}")></span>{format!("{name} {v}")}</span>
                                }).collect_view())}
                                <span><span class="swatch track"></span>{format!("{rest} {waiting}")}</span>
                            </div>
                        }
                    })
                })}
            </div>
        </figure>
    }
}

fn hovered_bar(ev: &leptos::ev::MouseEvent, count: usize) -> Option<usize> {
    let target = ev.current_target()?.dyn_into::<web_sys::Element>().ok()?;
    let rect = target.get_bounding_client_rect();
    if rect.width() <= 0.0 || count == 0 {
        return None;
    }
    let x = (ev.client_x() as f64 - rect.left()) / rect.width() * W;
    let slot = (W - PAD_L - PAD_R) / count as f64;
    let i = ((x - PAD_L) / slot).floor();
    (i >= 0.0 && (i as usize) < count).then_some(i as usize)
}
