use crate::monotonic_us;
use anyhow::{bail, Context};
use reqwest::{Client, Method};
use serde_json::Value;

pub struct Reply {
    pub status: u16,
    pub elapsed_us: u64,
    pub body: Value,
}

impl Reply {
    pub fn succeeded(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

#[derive(Clone)]
pub struct Http {
    client: Client,
    base: String,
}

impl Http {
    pub fn new(base: &str) -> Self {
        Self {
            client: Client::new(),
            base: base.trim_end_matches('/').to_string(),
        }
    }

    pub async fn call(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<&Value>,
        query: &[(&str, &str)],
    ) -> anyhow::Result<Reply> {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.base));
        if !query.is_empty() {
            request = request.query(query);
        }
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let started = monotonic_us();
        let response = request
            .send()
            .await
            .with_context(|| format!("sending {path}"))?;
        let status = response.status().as_u16();
        let bytes = response
            .bytes()
            .await
            .with_context(|| format!("reading {path}"))?;
        let elapsed_us = monotonic_us().saturating_sub(started);
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Ok(Reply {
            status,
            elapsed_us,
            body,
        })
    }

    pub async fn expect(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<&Value>,
    ) -> anyhow::Result<Value> {
        let reply = self.call(method, path, token, body, &[]).await?;
        if !reply.succeeded() {
            bail!("{path} answered {}: {}", reply.status, reply.body);
        }
        Ok(reply.body)
    }
}

#[derive(Default)]
pub struct Tally {
    samples: Vec<u64>,
    pub throttled: usize,
    pub failed: usize,
}

impl Tally {
    pub fn add(&mut self, reply: &anyhow::Result<Reply>) -> bool {
        match reply {
            Ok(reply) if reply.succeeded() => {
                self.samples.push(reply.elapsed_us);
                true
            }
            Ok(reply) if reply.status == 429 => {
                self.throttled += 1;
                false
            }
            _ => {
                self.failed += 1;
                false
            }
        }
    }

    pub fn sorted(&self) -> Vec<u64> {
        let mut values = self.samples.clone();
        values.sort_unstable();
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(status: u16, elapsed_us: u64) -> anyhow::Result<Reply> {
        Ok(Reply {
            status,
            elapsed_us,
            body: Value::Null,
        })
    }

    #[test]
    fn only_successful_replies_enter_the_latency_samples() {
        let mut tally = Tally::default();
        assert!(tally.add(&reply(200, 300)));
        assert!(tally.add(&reply(201, 100)));
        assert!(!tally.add(&reply(429, 5)));
        assert!(!tally.add(&reply(500, 7)));
        assert!(!tally.add(&Err(anyhow::anyhow!("connection refused"))));
        assert_eq!(tally.sorted(), [100, 300]);
        assert_eq!(tally.throttled, 1);
        assert_eq!(tally.failed, 2);
    }
}
