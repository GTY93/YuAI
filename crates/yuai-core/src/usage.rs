//! 用量与费用估算：缺用量或单价时明确记为未知，绝不按 0 元处理。

use crate::models::{CostBucket, UsageRow};
use std::collections::BTreeMap;

/// 按每百万 Token 的单价估算单次请求费用；任一必要输入缺失时返回 None。
pub fn estimate_cost(
    prompt_tokens: Option<u64>,
    completion_tokens: Option<u64>,
    price_input: Option<f64>,
    price_output: Option<f64>,
) -> Option<f64> {
    let prompt = prompt_tokens?;
    let completion = completion_tokens?;
    let input_price = price_input?;
    let output_price = price_output?;
    if !input_price.is_finite()
        || !output_price.is_finite()
        || input_price < 0.0
        || output_price < 0.0
    {
        return None;
    }
    Some(prompt as f64 / 1_000_000.0 * input_price + completion as f64 / 1_000_000.0 * output_price)
}

#[derive(Debug, Default)]
pub struct Accumulator {
    pub requests: u32,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    pub missing_usage: u32,
    pub unknown_cost: u32,
    costs: BTreeMap<String, f64>,
}

impl Accumulator {
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        prompt_tokens: Option<u64>,
        completion_tokens: Option<u64>,
        total_tokens: Option<u64>,
        usage_reported: bool,
        price_input: Option<f64>,
        price_output: Option<f64>,
        currency: Option<&str>,
    ) {
        self.requests += 1;
        let has_usage = usage_reported && prompt_tokens.is_some() && completion_tokens.is_some();
        if !has_usage {
            self.missing_usage += 1;
            self.unknown_cost += 1;
            if let Some(total) = total_tokens {
                self.total_tokens += total;
            }
            return;
        }
        let prompt = prompt_tokens.unwrap_or(0);
        let completion = completion_tokens.unwrap_or(0);
        self.prompt_tokens += prompt;
        self.completion_tokens += completion;
        self.total_tokens += total_tokens.unwrap_or(prompt + completion);
        match estimate_cost(prompt_tokens, completion_tokens, price_input, price_output) {
            Some(cost) => {
                let bucket = currency.filter(|c| !c.is_empty()).unwrap_or("CNY");
                *self.costs.entry(bucket.to_string()).or_insert(0.0) += cost;
            }
            None => self.unknown_cost += 1,
        }
    }

    pub fn into_row(self, key: impl Into<String>, label: impl Into<String>) -> UsageRow {
        let costs = self
            .costs
            .into_iter()
            .map(|(currency, amount)| CostBucket { currency, amount })
            .collect();
        UsageRow {
            key: key.into(),
            label: label.into(),
            requests: self.requests,
            prompt_tokens: self.prompt_tokens,
            completion_tokens: self.completion_tokens,
            total_tokens: self.total_tokens,
            missing_usage: self.missing_usage,
            unknown_cost: self.unknown_cost,
            costs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_is_unknown_when_usage_or_price_missing() {
        assert_eq!(estimate_cost(None, Some(10), Some(2.0), Some(8.0)), None);
        assert_eq!(estimate_cost(Some(10), Some(10), None, Some(8.0)), None);
        assert_eq!(
            estimate_cost(Some(1_000_000), Some(1_000_000), Some(2.0), Some(8.0)),
            Some(10.0)
        );
    }

    #[test]
    fn accumulator_marks_unknown_instead_of_zero() {
        let mut acc = Accumulator::default();
        acc.add(None, None, None, false, Some(2.0), Some(8.0), Some("CNY"));
        acc.add(Some(100), Some(50), Some(150), true, None, None, None);
        acc.add(
            Some(1_000_000),
            Some(0),
            Some(1_000_000),
            true,
            Some(2.0),
            Some(8.0),
            Some("CNY"),
        );
        let row = acc.into_row("k", "label");
        assert_eq!(row.requests, 3);
        assert_eq!(row.missing_usage, 1);
        assert_eq!(row.unknown_cost, 2);
        assert_eq!(row.total_tokens, 1_000_150);
        assert_eq!(row.costs.len(), 1);
        assert!((row.costs[0].amount - 2.0).abs() < 1e-9);
    }

    #[test]
    fn currencies_are_kept_separate() {
        let mut acc = Accumulator::default();
        acc.add(
            Some(1_000_000),
            Some(0),
            None,
            true,
            Some(1.0),
            Some(1.0),
            Some("CNY"),
        );
        acc.add(
            Some(1_000_000),
            Some(0),
            None,
            true,
            Some(1.0),
            Some(1.0),
            Some("USD"),
        );
        let row = acc.into_row("k", "l");
        assert_eq!(row.costs.len(), 2);
    }
}
