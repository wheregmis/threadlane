//! The generated Codex policy shared by the backend and Git checkpoints.

/// Codex loads rules from a trusted project's `.codex/rules/`.
pub const RULES_FILE: &str = ".codex/rules/threadlane-deny.rules";

/// The suffix emitted for each Threadlane rule, including on older builds.
pub const RULE_SUFFIX: &str = r#"], decision = "forbidden", justification = "Shared effects go through the system's tools, such as publish_branch and open_pull_request.")"#;

/// Identifies an untracked runtime rule file, including leftovers from older builds.
/// This is a format check for housekeeping, not a policy or trust check.
pub fn is_generated_rules(contents: &str) -> bool {
    !contents.is_empty()
        && contents
            .lines()
            .all(|line| line.starts_with("prefix_rule(pattern = [") && line.ends_with(RULE_SUFFIX))
}
