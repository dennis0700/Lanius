//! Operator-configured model exclusion (`EXCLUDED_MODELS`).
//!
//! [`ModelFilter`] holds a list of model-name patterns. An excluded model is
//! left out of `/v1/models` and requests for it are rejected (see
//! [`super::ModelResolver::ensure_allowed`]). Patterns are exact model names
//! or globs where `*` matches any run of characters; matching is
//! case-insensitive and runs on [`normalize_model_name`] output, so
//! `claude-sonnet-4-6` and `claude-sonnet-4.6` are the same model. Dots and
//! dashes in version numbers are interchangeable, so `claude-sonnet-4-*`
//! also matches `claude-sonnet-4.6`.
//!
//! Clones share the same pattern list, so a running gateway can be updated
//! in place through [`ModelFilter::set`] (the desktop app does this when a
//! model is toggled).

use std::sync::{Arc, RwLock};

use super::resolver::normalize_model_name;

/// A shared, updatable set of excluded model-name patterns.
#[derive(Debug, Clone, Default)]
pub struct ModelFilter {
    patterns: Arc<RwLock<Vec<String>>>,
}

impl ModelFilter {
    /// Creates a filter from `patterns`, ignoring blank entries.
    ///
    /// # Examples
    ///
    /// ```
    /// use lanius_core::model::ModelFilter;
    ///
    /// let filter = ModelFilter::new(["qwen3-*", "claude-opus-4-5"]);
    /// assert!(filter.is_excluded("qwen3-coder-next"));
    /// assert!(filter.is_excluded("claude-opus-4.5"));
    /// assert!(!filter.is_excluded("claude-opus-5"));
    /// ```
    pub fn new<I, S>(patterns: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let filter = Self::default();
        filter.set(patterns);
        filter
    }

    /// Replaces the pattern list. Every clone of this filter sees the change.
    ///
    /// # Examples
    ///
    /// ```
    /// use lanius_core::model::ModelFilter;
    ///
    /// let filter = ModelFilter::default();
    /// let shared = filter.clone();
    /// filter.set(["glm-5"]);
    /// assert!(shared.is_excluded("glm-5"));
    /// ```
    pub fn set<I, S>(&self, patterns: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut compiled: Vec<String> = Vec::new();
        for pattern in patterns {
            let pattern = pattern.as_ref().trim();
            if pattern.is_empty() {
                continue;
            }
            let pattern = canonical(pattern);
            if !compiled.contains(&pattern) {
                compiled.push(pattern);
            }
        }
        match self.patterns.write() {
            Ok(mut guard) => *guard = compiled,
            Err(poisoned) => *poisoned.into_inner() = compiled,
        }
    }

    /// Whether no patterns are configured.
    pub fn is_empty(&self) -> bool {
        self.read(|patterns| patterns.is_empty())
    }

    /// Whether `model` matches any configured pattern.
    pub fn is_excluded(&self, model: &str) -> bool {
        let model = model.trim();
        if model.is_empty() {
            return false;
        }
        let model = canonical(model);
        self.read(|patterns| patterns.iter().any(|pattern| glob_match(pattern, &model)))
    }

    fn read<T>(&self, f: impl FnOnce(&[String]) -> T) -> T {
        match self.patterns.read() {
            Ok(guard) => f(&guard),
            Err(poisoned) => f(&poisoned.into_inner()),
        }
    }
}

/// Lower-cases and normalizes a model name or pattern, and makes dots and
/// dashes interchangeable by using dashes throughout.
fn canonical(name: &str) -> String {
    normalize_model_name(name)
        .to_ascii_lowercase()
        .replace('.', "-")
}

/// Matches `text` against `pattern`, where `*` matches any (possibly empty)
/// run of characters and everything else matches literally.
fn glob_match(pattern: &str, text: &str) -> bool {
    let pattern = pattern.as_bytes();
    let text = text.as_bytes();
    let (mut p, mut t) = (0, 0);
    let mut backtrack: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && pattern[p] == b'*' {
            backtrack = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == text[t] {
            p += 1;
            t += 1;
        } else if let Some((star, matched)) = backtrack {
            p = star + 1;
            t = matched + 1;
            backtrack = Some((star, matched + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&byte| byte == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_names_match_every_spelling_of_the_same_model() {
        let filter = ModelFilter::new(["claude-sonnet-4-6"]);
        for name in [
            "claude-sonnet-4.6",
            "claude-sonnet-4-6",
            "CLAUDE-SONNET-4.6",
            "claude-sonnet-4-6-20260101",
            "claude-sonnet-4-6[1m]",
        ] {
            assert!(filter.is_excluded(name), "{name}");
        }
        assert!(!filter.is_excluded("claude-sonnet-4.5"));
        assert!(!filter.is_excluded("claude-sonnet-4"));
    }

    #[test]
    fn wildcards_match_any_run_of_characters() {
        let filter = ModelFilter::new(["qwen3-*", "*-luna", "claude-*-4-5"]);
        assert!(filter.is_excluded("qwen3-coder-next"));
        assert!(filter.is_excluded("gpt-5.6-luna"));
        assert!(filter.is_excluded("claude-opus-4.5"));
        assert!(filter.is_excluded("claude-haiku-4-5"));
        assert!(!filter.is_excluded("qwen3"));
        assert!(!filter.is_excluded("gpt-5.6-terra"));
        assert!(!filter.is_excluded("claude-opus-4.6"));
    }

    #[test]
    fn glob_matcher_handles_edge_cases() {
        assert!(glob_match("*", ""));
        assert!(glob_match("*", "anything"));
        assert!(glob_match("a*b*c", "a-b-b-c"));
        assert!(glob_match("**x", "x"));
        assert!(!glob_match("a*b", "a-c"));
        assert!(!glob_match("abc", "ab"));
        assert!(!glob_match("", "a"));
    }

    #[test]
    fn blank_patterns_and_names_are_ignored() {
        let filter = ModelFilter::new(["", "  "]);
        assert!(filter.is_empty());
        assert!(!filter.is_excluded("auto"));
        assert!(!ModelFilter::new(["*"]).is_excluded("  "));
    }

    #[test]
    fn clones_share_updates() {
        let filter = ModelFilter::new(["glm-5"]);
        let shared = filter.clone();
        filter.set(Vec::<String>::new());
        assert!(!shared.is_excluded("glm-5"));
        assert!(shared.is_empty());
    }
}
