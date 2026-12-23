//! FSRS-6 long-term scheduling compatible with LexLedger v0.1.1.
//!
//! The original application used ts-fsrs 5.4.2, default weights, requested
//! retention 0.9, fuzz disabled, and short-term scheduling disabled. Preserve
//! its double-precision rounding, calendar-day calculation, interval ordering
//! and serialized card format when migrating existing learning records.
//!
//! Derived from the scheduling and algorithm behavior of
//! https://github.com/open-spaced-repetition/ts-fsrs (v5.4.2).
//!
//! MIT License
//! Copyright (c) 2026 Open Spaced Repetition
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{json, Map, Value};

pub const ALGORITHM: &str = "FSRS-6.0 (ts-fsrs 5.4.2-compatible)";
const WEIGHTS: [f64; 21] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835,
    0.0614, 0.2629, 1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542,
];
const DAY_MS: i64 = 86_400_000;
const MIN_STABILITY: f64 = 0.001;
const MAX_STABILITY: f64 = 36_500.0;
const DECAY_FACTOR_PRECISION: f64 = 100_000_000.0;

#[derive(Clone, Copy)]
struct Memory {
    difficulty: f64,
    stability: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Rating {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

const RATINGS: [Rating; 4] = [Rating::Again, Rating::Hard, Rating::Good, Rating::Easy];

// JavaScript rounds exact half points towards positive infinity (including when
// the value is negative). Use the same convention for persisted model weights.
fn js_round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

fn round8(value: f64) -> f64 {
    js_round(value * DECAY_FACTOR_PRECISION) / DECAY_FACTOR_PRECISION
}

fn initial_difficulty(rating: Rating) -> f64 {
    round8(WEIGHTS[4] - (((rating as u32 - 1) as f64) * WEIGHTS[5]).exp() + 1.0)
}

fn retrievability(days: i64, stability: f64) -> f64 {
    let decay = -WEIGHTS[20];
    let factor = round8((decay.powf(-1.0) * 0.9_f64.ln()).exp() - 1.0);
    round8((1.0 + factor * days as f64 / stability).powf(decay))
}

fn next_memory(memory: Memory, elapsed_days: i64, rating: Rating) -> Result<Memory, String> {
    let Memory {
        difficulty: d,
        stability: s,
    } = memory;
    if d == 0.0 && s == 0.0 {
        return Ok(Memory {
            difficulty: initial_difficulty(rating).clamp(1.0, 10.0),
            stability: WEIGHTS[rating as usize - 1].max(0.1),
        });
    }
    if d < 1.0 || s < MIN_STABILITY {
        return Err("无效的 FSRS 记忆状态".into());
    }
    let r = retrievability(elapsed_days, s);
    let stability = if rating == Rating::Again {
        let after_forget = round8(
            (WEIGHTS[11]
                * d.powf(-WEIGHTS[12])
                * ((s + 1.0).powf(WEIGHTS[13]) - 1.0)
                * ((1.0 - r) * WEIGHTS[14]).exp())
            .clamp(MIN_STABILITY, MAX_STABILITY),
        );
        // Short-term scheduling is disabled, so a lapse cannot increase S.
        round8(s).clamp(MIN_STABILITY, after_forget)
    } else {
        let hard_penalty = if rating == Rating::Hard {
            WEIGHTS[15]
        } else {
            1.0
        };
        let easy_bonus = if rating == Rating::Easy {
            WEIGHTS[16]
        } else {
            1.0
        };
        round8(
            (s * (1.0
                + WEIGHTS[8].exp()
                    * (11.0 - d)
                    * s.powf(-WEIGHTS[9])
                    * (((1.0 - r) * WEIGHTS[10]).exp() - 1.0)
                    * hard_penalty
                    * easy_bonus))
                .clamp(MIN_STABILITY, MAX_STABILITY),
        )
    };
    let delta = -WEIGHTS[6] * (rating as u32 as f64 - 3.0);
    let next_d = d + round8(delta * (10.0 - d) / 9.0);
    let difficulty =
        round8(WEIGHTS[7] * initial_difficulty(Rating::Easy) + (1.0 - WEIGHTS[7]) * next_d)
            .clamp(1.0, 10.0);
    if !stability.is_finite() || !difficulty.is_finite() {
        return Err("FSRS 调度结果无效".into());
    }
    Ok(Memory {
        difficulty,
        stability,
    })
}

fn interval_days(memory: Memory) -> i64 {
    // Requested retention is 0.9. With the default FSRS-6 weights,
    // ts-fsrs computes an interval modifier of exactly 1.
    js_round(memory.stability).clamp(1.0, MAX_STABILITY) as i64
}

fn timestamp(value: &Value) -> Result<i64, String> {
    let millis = if let Some(value) = value.as_i64() {
        value
    } else if let Some(value) = value.as_str() {
        DateTime::parse_from_rfc3339(value)
            .map_err(|_| "无效的 FSRS 日期".to_string())?
            .timestamp_millis()
    } else {
        return Err("无效的 FSRS 日期".into());
    };
    DateTime::<Utc>::from_timestamp_millis(millis)
        .ok_or_else(|| "FSRS 日期超出范围".to_string())?;
    Ok(millis)
}

fn iso_date(millis: i64) -> Result<String, String> {
    DateTime::<Utc>::from_timestamp_millis(millis)
        .map(|t| t.to_rfc3339_opts(SecondsFormat::Millis, true))
        .ok_or_else(|| "FSRS 日期超出范围".to_string())
}

pub fn due_ms(card: &Value) -> Result<i64, String> {
    timestamp(card.get("due").ok_or("FSRS 卡片缺少到期时间")?)
}

fn number(card: &Map<String, Value>, name: &str) -> Result<f64, String> {
    card.get(name)
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("FSRS 卡片缺少有效字段 {name}"))
}

fn count(card: &Map<String, Value>, name: &str) -> Result<u64, String> {
    card.get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("FSRS 卡片缺少有效字段 {name}"))
}

fn state(card: &Map<String, Value>) -> Result<u64, String> {
    match card.get("state") {
        Some(Value::Number(n)) if n.as_u64().is_some_and(|n| n <= 3) => Ok(n.as_u64().unwrap()),
        Some(Value::String(s)) => match s.to_ascii_lowercase().as_str() {
            "new" => Ok(0),
            "learning" => Ok(1),
            "review" => Ok(2),
            "relearning" => Ok(3),
            _ => Err("无效的 FSRS 卡片状态".into()),
        },
        _ => Err("无效的 FSRS 卡片状态".into()),
    }
}

/// Schedule one explicit answer using the same binary rating mapping as
/// LexLedger v0.1.1: remembered is Good, forgotten is Again.
///
/// The input is a previously saved card, or None for a fresh word. Its extra
/// JSON fields are preserved. The caller must persist the returned card and the
/// review event in one transaction.
pub fn schedule(before: Option<&Value>, at_ms: i64, ok: bool) -> Result<Value, String> {
    let reviewed = iso_date(at_ms)?;
    let mut card = if let Some(before) = before {
        due_ms(before)?;
        before.as_object().ok_or("无效的 FSRS 卡片")?.clone()
    } else {
        Map::from_iter([
            ("state".into(), json!(0)),
            ("stability".into(), json!(0)),
            ("difficulty".into(), json!(0)),
            ("reps".into(), json!(0)),
            ("lapses".into(), json!(0)),
        ])
    };
    let is_new = state(&card)? == 0;
    let elapsed_days = match card.get("last_review") {
        Some(value) if !is_new && !value.is_null() => {
            // DateDiffInDays in ts-fsrs uses the UTC calendar day, not a
            // rolling 24-hour duration and not the system's local timezone.
            at_ms.div_euclid(DAY_MS) - timestamp(value)?.div_euclid(DAY_MS)
        }
        _ => 0,
    };
    if elapsed_days < 0 {
        return Err("复习时间不得早于上次复习日期".into());
    }
    let memory = Memory {
        stability: number(&card, "stability")?,
        difficulty: number(&card, "difficulty")?,
    };

    // The long-term scheduler calculates all four grades before enforcing
    // their ordering, even though the UI exposes only Again and Good.
    let states = [
        next_memory(memory, elapsed_days, RATINGS[0])?,
        next_memory(memory, elapsed_days, RATINGS[1])?,
        next_memory(memory, elapsed_days, RATINGS[2])?,
        next_memory(memory, elapsed_days, RATINGS[3])?,
    ];
    let mut intervals = states.map(interval_days);
    intervals[0] = intervals[0].min(intervals[1]);
    for index in 1..4 {
        intervals[index] = intervals[index].max(intervals[index - 1] + 1);
    }
    let index = if ok { 2 } else { 0 };
    let memory = states[index];
    let scheduled = intervals[index];
    let due = at_ms
        .checked_add(scheduled.checked_mul(DAY_MS).ok_or("FSRS 日期超出范围")?)
        .ok_or("FSRS 日期超出范围")?;
    let reps = count(&card, "reps")?
        .checked_add(1)
        .ok_or("FSRS 复习次数溢出")?;
    let lapses = count(&card, "lapses")?
        .checked_add(u64::from(!is_new && !ok))
        .ok_or("FSRS 错误次数溢出")?;
    card.insert("due".into(), json!(iso_date(due)?));
    card.insert("last_review".into(), json!(reviewed));
    card.insert("elapsed_days".into(), json!(elapsed_days));
    card.insert("scheduled_days".into(), json!(scheduled));
    card.insert("stability".into(), json!(memory.stability));
    card.insert("difficulty".into(), json!(memory.difficulty));
    card.insert("state".into(), json!(2));
    card.insert("learning_steps".into(), json!(0));
    card.insert("reps".into(), json!(reps));
    card.insert("lapses".into(), json!(lapses));
    Ok(Value::Object(card))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_ts_fsrs_v0542_golden_cards() {
        let fixtures: Value =
            serde_json::from_str(include_str!("../tests/fixtures/scheduler-golden.json")).unwrap();
        assert_eq!(fixtures["engine"], "v5.4.2 using FSRS-6.0");
        for case in fixtures["cases"].as_array().unwrap() {
            let mut previous = (!case["initial"].is_null()).then(|| case["initial"].clone());
            for (index, action) in case["actions"].as_array().unwrap().iter().enumerate() {
                let actual = schedule(
                    previous.as_ref(),
                    action["at"].as_i64().unwrap(),
                    action["ok"].as_bool().unwrap(),
                )
                .unwrap();
                let expected = &action["card"];
                for (field, value) in expected.as_object().unwrap() {
                    if field == "difficulty" || field == "stability" {
                        let delta =
                            (actual[field].as_f64().unwrap() - value.as_f64().unwrap()).abs();
                        assert!(
                            delta < 0.000_000_1,
                            "{} step {index} {field}: expected {value}, got {}",
                            case["name"],
                            actual[field]
                        );
                    } else {
                        assert_eq!(
                            &actual[field], value,
                            "{} step {index} {field}",
                            case["name"]
                        );
                    }
                }
                previous = Some(actual);
            }
        }
    }

    #[test]
    fn preserves_extra_fields_and_rejects_invalid_card() {
        let at = 1_800_000_000_000;
        let mut previous = schedule(None, at, true).unwrap();
        previous["future_field"] = json!({"model": 6});
        let next = schedule(Some(&previous), at + DAY_MS, false).unwrap();
        assert_eq!(next["future_field"], previous["future_field"]);
        assert_eq!(next["lapses"], 1);
        assert!(due_ms(&next).unwrap() > at + DAY_MS);
        assert!(schedule(Some(&previous), at - DAY_MS, true).is_err());
        assert!(schedule(Some(&json!({"state":2,"due":"invalid"})), at, true).is_err());
    }
}
