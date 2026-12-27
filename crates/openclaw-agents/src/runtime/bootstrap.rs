//! Workspace bootstrap files.
//!
//! An agent workspace holds plain markdown files that shape every session.
//! [`load_bootstrap_files`] reads them in a fixed order and caps their size,
//! so they can be added to the configured system prompt with
//! [`compose_system_prompt`].
//!
//! The files, their order and the default caps follow upstream `OpenClaw`'s
//! `docs/concepts/agent-workspace.md`:
//! <https://github.com/openclaw/openclaw/blob/main/docs/concepts/agent-workspace.md>
//!
//! `MEMORY.md` (main private session only) and `BOOTSTRAP.md` (first-run
//! ritual) are not loaded yet.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// Operating instructions, loaded every session.
pub const AGENTS_FILE: &str = "AGENTS.md";
/// Persona, tone and boundaries, loaded every session.
pub const SOUL_FILE: &str = "SOUL.md";
/// User preferences (optional), loaded every session with its own cap.
pub const USER_FILE: &str = "USER.md";
/// The agent's name, vibe and emoji.
pub const IDENTITY_FILE: &str = "IDENTITY.md";

/// The bootstrap files in the order they are added to the prompt.
pub const BOOTSTRAP_FILES: [&str; 4] = [AGENTS_FILE, SOUL_FILE, USER_FILE, IDENTITY_FILE];

/// Size caps for the bootstrap files, counted in characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootstrapLimits {
    /// Cap for each file (upstream `agents.defaults.bootstrapMaxChars`).
    pub max_chars: usize,
    /// Cap for all files together (upstream `agents.defaults.bootstrapTotalMaxChars`).
    pub total_max_chars: usize,
    /// Separate cap for `USER.md`, used in place of `max_chars`.
    pub user_max_chars: usize,
}

impl Default for BootstrapLimits {
    fn default() -> Self {
        Self {
            max_chars: 20_000,
            total_max_chars: 60_000,
            user_max_chars: 4_000,
        }
    }
}

/// Reads `AGENTS.md`, `SOUL.md`, `USER.md` and `IDENTITY.md` from
/// `workspace`, in that order, and joins them into one block of text.
///
/// Each file becomes a `## <name>` section. A file that is missing, empty or
/// unreadable adds nothing. A file longer than its cap, or than what is left
/// of the total cap, keeps its first characters and ends with a line saying
/// how much was kept. Returns an empty string when no file adds anything.
#[must_use]
pub fn load_bootstrap_files(workspace: &Path, limits: BootstrapLimits) -> String {
    let mut sections = Vec::new();
    let mut remaining = limits.total_max_chars;
    for name in BOOTSTRAP_FILES {
        let Some(content) = read_bootstrap_file(&workspace.join(name)) else {
            continue;
        };
        let cap = if name == USER_FILE {
            limits.user_max_chars
        } else {
            limits.max_chars
        };
        let (text, kept) = truncate(content.trim_end(), name, cap.min(remaining));
        remaining -= kept;
        sections.push(format!("## {name}\n\n{text}"));
    }
    sections.join("\n\n")
}

/// Joins the configured system prompt and the bootstrap text, the configured
/// prompt first. Returns `None` when both are empty.
#[must_use]
pub fn compose_system_prompt(system_prompt: Option<&str>, bootstrap: &str) -> Option<String> {
    let parts: Vec<&str> = [system_prompt.unwrap_or_default().trim(), bootstrap.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

fn read_bootstrap_file(path: &Path) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(content) if !content.trim().is_empty() => Some(content),
        Ok(_) => None,
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "skipping unreadable bootstrap file");
            None
        }
    }
}

// Keeps the first `cap` characters of `content` and marks the cut. Returns the
// text and how many characters of `content` it kept.
fn truncate(content: &str, name: &str, cap: usize) -> (String, usize) {
    let total = content.chars().count();
    if total <= cap {
        return (content.to_string(), total);
    }
    let end = content
        .char_indices()
        .nth(cap)
        .map_or(content.len(), |(index, _)| index);
    let head = content[..end].trim_end();
    let marker = format!("[... {name} truncated: kept {cap} of {total} characters]");
    let text = if head.is_empty() {
        marker
    } else {
        format!("{head}\n\n{marker}")
    };
    (text, cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, content: &str) {
        fs::write(dir.join(name), content).unwrap();
    }

    #[test]
    fn no_files_add_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            load_bootstrap_files(dir.path(), BootstrapLimits::default()),
            ""
        );
        assert_eq!(compose_system_prompt(None, ""), None);
        assert_eq!(
            compose_system_prompt(Some("Be brief."), "").as_deref(),
            Some("Be brief.")
        );
    }

    #[test]
    fn all_four_files_load_in_order() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), IDENTITY_FILE, "Name: Claw\n");
        write(dir.path(), USER_FILE, "Prefers metric units.\n");
        write(dir.path(), SOUL_FILE, "Calm and direct.\n");
        write(dir.path(), AGENTS_FILE, "Check the calendar first.\n");
        let text = load_bootstrap_files(dir.path(), BootstrapLimits::default());
        assert_eq!(
            text,
            "## AGENTS.md\n\nCheck the calendar first.\n\n\
             ## SOUL.md\n\nCalm and direct.\n\n\
             ## USER.md\n\nPrefers metric units.\n\n\
             ## IDENTITY.md\n\nName: Claw"
        );
        assert_eq!(
            compose_system_prompt(Some("You are an assistant."), &text),
            Some(format!("You are an assistant.\n\n{text}"))
        );
    }

    #[test]
    fn missing_or_empty_optional_files_add_nothing() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), AGENTS_FILE, "Rules.");
        write(dir.path(), SOUL_FILE, "  \n");
        write(dir.path(), IDENTITY_FILE, "Name: Claw");
        let text = load_bootstrap_files(dir.path(), BootstrapLimits::default());
        assert_eq!(
            text,
            "## AGENTS.md\n\nRules.\n\n## IDENTITY.md\n\nName: Claw"
        );
    }

    #[test]
    fn a_file_over_its_cap_is_truncated_with_a_marker() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), AGENTS_FILE, &"a".repeat(25));
        write(dir.path(), USER_FILE, &"é".repeat(12));
        let limits = BootstrapLimits {
            max_chars: 20,
            total_max_chars: 100,
            user_max_chars: 10,
        };
        let text = load_bootstrap_files(dir.path(), limits);
        assert_eq!(
            text,
            format!(
                "## AGENTS.md\n\n{}\n\n[... AGENTS.md truncated: kept 20 of 25 characters]\n\n\
                 ## USER.md\n\n{}\n\n[... USER.md truncated: kept 10 of 12 characters]",
                "a".repeat(20),
                "é".repeat(10)
            )
        );
    }

    #[test]
    fn remaining_budget_counts_characters_across_utf8_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), AGENTS_FILE, "abc");
        write(dir.path(), SOUL_FILE, "a🌍z");
        let limits = BootstrapLimits {
            max_chars: 10,
            total_max_chars: 5,
            user_max_chars: 10,
        };
        assert_eq!(
            load_bootstrap_files(dir.path(), limits),
            "## AGENTS.md\n\nabc\n\n## SOUL.md\n\na🌍\n\n[... SOUL.md truncated: kept 2 of 3 characters]"
        );
    }

    #[test]
    fn the_total_cap_applies_across_files() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), AGENTS_FILE, &"a".repeat(8));
        write(dir.path(), SOUL_FILE, &"s".repeat(8));
        write(dir.path(), IDENTITY_FILE, "Name: Claw");
        let limits = BootstrapLimits {
            max_chars: 10,
            total_max_chars: 12,
            user_max_chars: 10,
        };
        let text = load_bootstrap_files(dir.path(), limits);
        assert_eq!(
            text,
            format!(
                "## AGENTS.md\n\n{}\n\n\
                 ## SOUL.md\n\nssss\n\n[... SOUL.md truncated: kept 4 of 8 characters]\n\n\
                 ## IDENTITY.md\n\n[... IDENTITY.md truncated: kept 0 of 10 characters]",
                "a".repeat(8)
            )
        );
    }

    #[test]
    fn default_limits_match_upstream() {
        let limits = BootstrapLimits::default();
        assert_eq!(
            [
                limits.max_chars,
                limits.total_max_chars,
                limits.user_max_chars
            ],
            [20_000, 60_000, 4_000]
        );
    }
}
