//! Optional LLM-backed cluster advisor. Enabled with the `llm` feature.
//!
//! Falls back to [`HeuristicClusterAdvisor`] on any failure, so the LLM is
//! never on the critical path.

use std::time::Duration;

use async_trait::async_trait;

use raftbook_resilience::{retry, with_timeout, RetryPolicy};

use crate::advisor::{ClusterAdvice, ClusterAdvisor, ClusterSnapshot, HeuristicClusterAdvisor};

/// Configuration for the LLM cluster advisor.
#[derive(Debug, Clone)]
pub struct LlmConfig {
    /// OpenAI-compatible chat-completions endpoint.
    pub endpoint: String,
    /// Model name.
    pub model: String,
    /// API key. An empty key disables the LLM.
    pub api_key: String,
    /// Per-request timeout.
    pub timeout: Duration,
    /// Maximum attempts before falling back.
    pub max_attempts: u32,
}

impl Default for LlmConfig {
    fn default() -> Self {
        LlmConfig {
            endpoint: "https://api.openai.com/v1/chat/completions".to_string(),
            model: "gpt-4o-mini".to_string(),
            api_key: String::new(),
            timeout: Duration::from_secs(4),
            max_attempts: 2,
        }
    }
}

/// An advisor that asks an LLM to narrate cluster health, falling back to a
/// heuristic on any failure.
pub struct LlmClusterAdvisor {
    config: LlmConfig,
    client: reqwest::Client,
    fallback: HeuristicClusterAdvisor,
}

impl LlmClusterAdvisor {
    /// Build an LLM advisor with a heuristic fallback.
    #[must_use]
    pub fn new(config: LlmConfig) -> Self {
        LlmClusterAdvisor {
            config,
            client: reqwest::Client::new(),
            fallback: HeuristicClusterAdvisor::new(),
        }
    }

    async fn try_remote(&self, snapshot: ClusterSnapshot) -> Result<String, String> {
        let prompt = format!(
            "You are an SRE for a Raft-replicated matching engine. size={}, \
             reachable={}, has_leader={}, max_commit_lag={}. Reply with one concise \
             sentence describing cluster health and the single most important action.",
            snapshot.size, snapshot.reachable, snapshot.has_leader, snapshot.max_commit_lag
        );
        let body = serde_json::json!({
            "model": self.config.model,
            "messages": [{ "role": "user", "content": prompt }],
            "temperature": 0.2,
        });
        let policy = RetryPolicy {
            max_attempts: self.config.max_attempts,
            ..RetryPolicy::default()
        };
        retry(
            policy,
            |_: &String| true,
            || async {
                let fut = self
                    .client
                    .post(&self.config.endpoint)
                    .bearer_auth(&self.config.api_key)
                    .json(&body)
                    .send();
                let resp = match with_timeout(self.config.timeout, fut).await {
                    Ok(Ok(r)) => r,
                    Ok(Err(e)) => return Err(e.to_string()),
                    Err(_) => return Err("timeout".to_string()),
                };
                let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
                json["choices"][0]["message"]["content"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "missing content".to_string())
            },
        )
        .await
    }
}

#[async_trait]
impl ClusterAdvisor for LlmClusterAdvisor {
    async fn advise(&self, snapshot: ClusterSnapshot) -> ClusterAdvice {
        let mut base = self.fallback.advise(snapshot).await;
        if self.config.api_key.is_empty() {
            return base;
        }
        match self.try_remote(snapshot).await {
            Ok(summary) => {
                base.summary = summary;
                base
            }
            Err(err) => {
                tracing::warn!(error = %err, "LLM cluster advisor failed; using heuristic");
                base
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> ClusterSnapshot {
        ClusterSnapshot {
            size: 3,
            reachable: 3,
            has_leader: true,
            max_commit_lag: 0,
        }
    }

    #[tokio::test]
    async fn empty_key_uses_heuristic() {
        let advisor = LlmClusterAdvisor::new(LlmConfig::default());
        let a = advisor.advise(snapshot()).await;
        assert_eq!(a, HeuristicClusterAdvisor::new().evaluate(snapshot()));
    }

    #[tokio::test]
    async fn unreachable_endpoint_falls_back() {
        let config = LlmConfig {
            api_key: "k".to_string(),
            endpoint: "http://127.0.0.1:1/v1/chat/completions".to_string(),
            timeout: Duration::from_millis(50),
            max_attempts: 1,
            ..LlmConfig::default()
        };
        let advisor = LlmClusterAdvisor::new(config);
        let a = advisor.advise(snapshot()).await;
        assert_eq!(
            a.level,
            HeuristicClusterAdvisor::new().evaluate(snapshot()).level
        );
    }
}
