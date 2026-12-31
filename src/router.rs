use crate::context::RepoContext;

/// Require token boundaries so "author" does not trigger "auth", or
/// "contest" trigger "test". Phrases such as "clean up" remain supported.
/// This is a conservative deterministic signal, not language understanding.
fn contains_phrase(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(index, _)| {
        let before = text[..index]
            .chars()
            .next_back()
            .map_or(true, |c| !c.is_alphanumeric() && c != '_');
        let after = text[index + phrase.len()..]
            .chars()
            .next()
            .map_or(true, |c| !c.is_alphanumeric() && c != '_');
        before && after
    })
}

/// Match only complete copy-edit requests so a second instruction still
/// gets the normal migration risk signal.
fn migration_copy_edit(prompt: &str) -> bool {
    let prompt = prompt.trim();
    let prompt = prompt.strip_suffix('.').unwrap_or(prompt);
    let Some((action, target)) = prompt.split_once(" in ") else {
        return false;
    };
    matches!(
        action,
        "fix a typo" | "fix typo" | "correct a typo" | "correct a spelling mistake"
    ) && matches!(
        target,
        "the help text for database migrations"
            | "the documentation for database migrations"
            | "the database migration help text"
            | "the database migration documentation"
    )
}

#[derive(Clone, Copy)]
enum Symptom {
    DuplicateRun,
    IncompleteWork,
}

impl Symptom {
    fn review_hint(self) -> &'static str {
        match self {
            Self::DuplicateRun => "note when the duplicate runs occur, what triggers them, and whether they repeat any side effects.",
            Self::IncompleteWork => "capture the last completed step, what was saved, and what happens if you retry.",
        }
    }
}

fn recognize_symptom(has: impl Fn(&[&str]) -> bool) -> Option<Symptom> {
    if has(&[
        "runs twice",
        "ran twice",
        "runs more than once",
        "duplicate runs",
    ]) {
        Some(Symptom::DuplicateRun)
    } else if has(&[
        "stop halfway",
        "stops halfway",
        "stopped halfway",
        "never finishes",
    ]) {
        Some(Symptom::IncompleteWork)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Intent {
    Documentation,
    Tests,
    Security,
    Architecture,
    Debugging,
    Refactoring,
    Feature,
    General,
}

impl Intent {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Documentation => "documentation",
            Self::Tests => "tests",
            Self::Security => "security",
            Self::Architecture => "architecture",
            Self::Debugging => "debugging",
            Self::Refactoring => "refactoring",
            Self::Feature => "feature",
            Self::General => "general",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Simple,
    Standard,
    Complex,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Simple => "simple",
            Self::Standard => "standard",
            Self::Complex => "complex",
        }
    }

    pub fn suggested_effort(self) -> &'static str {
        match self {
            Self::Simple => "low",
            Self::Standard => "medium",
            Self::Complex => "high",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Decision {
    pub intent: Intent,
    pub tier: Tier,
    pub heuristic_score: u8,
    pub is_repo: bool,
    pub changed_files: usize,
    pub reasons: Vec<&'static str>,
    pub uncertain: bool,
    pub investigation_hint: Option<&'static str>,
}

pub fn classify(prompt: &str, context: &RepoContext) -> Decision {
    let p = prompt.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| contains_phrase(&p, word));

    let security = has(&[
        "security",
        "vulnerability",
        "vulnerabilities",
        "cve",
        "exploit",
        "auth",
        "authentication",
        "authorization",
        "permission",
        "permissions",
        "secret",
        "secrets",
        "credential",
        "credentials",
        "payment",
        "payments",
        "sql injection",
        "command injection",
        "remote code execution",
        "path traversal",
        "xss",
        "csrf",
        "ssrf",
    ]);
    let migration_text_only = migration_copy_edit(&p);
    let architecture = !migration_text_only
        && has(&[
            "architecture",
            "architectural",
            "redesign",
            "distributed",
            "microservice",
            "microservices",
            "migration",
            "migrations",
            "migrate",
        ]);
    let explicit_fault = has(&[
        "bug",
        "bugs",
        "debug",
        "debugging",
        "error",
        "errors",
        "crash",
        "regression",
    ]);
    let debugging = explicit_fault || has(&["fix", "repair", "resolve"]);
    let refactoring = has(&[
        "refactor",
        "refactoring",
        "restructure",
        "cleanup",
        "clean up",
    ]);
    let feature = has(&["implement", "add", "build", "create", "feature"]);
    let docs = has(&[
        "readme",
        "documentation",
        "docs",
        "typo",
        "comment",
        "markdown",
        "spelling",
        "whitespace",
    ]);
    let tests = has(&["test", "tests", "testing", "coverage", "spec", "specs"]);
    let investigating = has(&[
        "find out why",
        "track down the cause",
        "investigate the cause",
    ]);
    let unexpected = has(&["sometimes", "occasionally", "unexpectedly", "randomly"]);
    let technical_constraints = has(&[
        "race condition",
        "deadlock",
        "concurrency",
        "distributed",
        "intermittent",
        "performance regression",
    ]);
    let symptom_to_investigate = if (debugging || investigating || unexpected)
        && !docs
        && !tests
        && !feature
        && !refactoring
        && !technical_constraints
        && !architecture
        && !security
        && !has(&[
            "by design",
            "as intended",
            "expected to run twice",
            "should run twice",
            "must run twice",
        ]) {
        recognize_symptom(has)
    } else {
        None
    };
    let trivial = docs
        && has(&["typo", "spelling", "whitespace", "readme"])
        && !(tests && has(&["failing"]))
        && !explicit_fault
        && !technical_constraints
        && !security
        && !architecture
        && !feature
        && !refactoring;

    let intent = if security {
        Intent::Security
    } else if architecture {
        Intent::Architecture
    } else if trivial {
        Intent::Documentation
    } else if debugging || symptom_to_investigate.is_some() {
        Intent::Debugging
    } else if refactoring {
        Intent::Refactoring
    } else if feature {
        Intent::Feature
    } else if tests {
        Intent::Tests
    } else if docs {
        Intent::Documentation
    } else {
        Intent::General
    };

    let mut score: u8 = 0;
    let mut reasons = Vec::new();

    if migration_text_only {
        reasons.push("copy edit limited to migration help or documentation");
    }
    if (debugging || refactoring || feature || tests) && !trivial {
        score += 2;
        reasons.push("implementation or verification requested");
    }
    if has(&[
        "entire",
        "whole codebase",
        "across the project",
        "many files",
        "multiple modules",
        "end-to-end",
    ]) {
        score += 3;
        reasons.push("broad scope");
    }
    if technical_constraints {
        score += 3;
        reasons.push("difficult technical constraints");
    }
    if architecture {
        score += 3;
        reasons.push("architecture or migration");
    }
    if security {
        score += 3;
        reasons.push("security-sensitive task");
    }
    if has(&["production", "critical", "data loss"]) {
        score += 2;
        reasons.push("production or high-impact change");
    }

    // Working-tree files can be unrelated to the prompt. Only route on them
    // when the user explicitly mentions these particular changes.
    let refers_to_changes = has(&[
        "these changes",
        "current diff",
        "working tree",
        "staged changes",
    ]);
    if refers_to_changes && context.changed_paths.len() >= 5 {
        score += 2;
        reasons.push("many changed files referenced");
    }
    let sensitive_changed = refers_to_changes
        && context.changed_paths.iter().any(|path| {
            let path = path.to_ascii_lowercase();
            let path = format!("/{path}");
            [
                "/auth/",
                "/security/",
                "/migrations/",
                "/payments/",
                "/.env",
            ]
            .iter()
            .any(|segment| path.contains(segment))
        });
    if sensitive_changed {
        score += 3;
        reasons.push("sensitive changed paths referenced");
    }

    // An unresolved symptom needs investigation, but does not establish a
    // cause or add risk on top of a tier the other signals already imply.
    if symptom_to_investigate.is_some() {
        score = score.max(2);
        reasons.push("reported symptom needs investigation");
    }
    score = score.min(10);
    let tier = if security || architecture || sensitive_changed || has(&["data loss"]) || score >= 5
    {
        Tier::Complex
    } else if score >= 2 {
        Tier::Standard
    } else {
        Tier::Simple
    };
    let uncertain = p.split_whitespace().count() < 4
        || intent == Intent::General
        || symptom_to_investigate.is_some();

    if reasons.is_empty() {
        reasons.push("no complexity signals detected");
    }
    Decision {
        intent,
        tier,
        heuristic_score: score,
        is_repo: context.is_repo,
        changed_files: context.changed_paths.len(),
        reasons,
        uncertain,
        investigation_hint: match symptom_to_investigate {
            Some(symptom) => Some(symptom.review_hint()),
            None if uncertain && investigating => Some(
                "capture a failing example, the expected behavior, and who or what is affected.",
            ),
            None => None,
        },
    }
}

impl Decision {
    pub fn review_guidance(&self) -> String {
        if !self.uncertain {
            return String::new();
        }
        let mut guidance =
            "Review recommended: the rules found limited signals. Check scope and impact before choosing effort.\n"
                .to_owned();
        if let Some(hint) = self.investigation_hint {
            guidance.push_str("Before choosing effort: ");
            guidance.push_str(hint);
            guidance.push('\n');
        }
        guidance
    }

    pub fn tier_label(&self) -> &'static str {
        if self.uncertain {
            "provisional"
        } else {
            "advisory"
        }
    }

    pub fn to_text(&self) -> String {
        let review = self.review_guidance();
        let tier_label = self.tier_label();
        let effort_label = if self.uncertain {
            "provisional, not applied"
        } else {
            "not applied"
        };
        format!(
            "{review}Intent: {}\nTier: {} ({tier_label})\nSuggested effort: {} ({effort_label})\nHeuristic score: {}/10\nGit repo detected: {}\nTracked changed files: {}\nNeeds review: {}\nReasons: {}\nModel: agent default (not automatically overridden)",
            self.intent.as_str(),
            self.tier.as_str(),
            self.tier.suggested_effort(),
            self.heuristic_score,
            self.is_repo,
            self.changed_files,
            if self.uncertain { "yes" } else { "no" },
            self.reasons.join("; ")
        )
    }

    pub fn to_json(&self) -> String {
        let reasons = self
            .reasons
            .iter()
            .map(|reason| format!("\"{reason}\""))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"intent\":\"{}\",\"tier\":\"{}\",\"suggested_effort\":\"{}\",\"heuristic_score\":{},\"is_repo\":{},\"changed_files\":{},\"uncertain\":{},\"reasons\":[{}],\"model_override\":null}}",
            self.intent.as_str(),
            self.tier.as_str(),
            self.tier.suggested_effort(),
            self.heuristic_score,
            self.is_repo,
            self.changed_files,
            self.uncertain,
            reasons
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(prompt: &str) -> Decision {
        classify(prompt, &RepoContext::default())
    }

    #[test]
    fn words_inside_other_words_do_not_trigger_security() {
        assert_eq!(
            route("Update author attribution in README").tier,
            Tier::Simple
        );
        assert_eq!(
            route("Contest winners are listed in README").tier,
            Tier::Simple
        );
    }

    #[test]
    fn full_authentication_word_is_security_sensitive() {
        assert_eq!(
            route("Fix authentication login failure").tier,
            Tier::Complex
        );
    }

    #[test]
    fn standalone_add_is_a_feature_signal() {
        assert_eq!(route("Add profile page").tier, Tier::Standard);
    }

    #[test]
    fn phrase_matching_observes_word_boundaries() {
        assert!(contains_phrase("clean up this module", "clean up"));
        assert!(!contains_phrase("authors", "auth"));
        assert!(!contains_phrase("contest", "test"));
        assert!(contains_phrase("Fix auth bug", "auth"));
    }

    #[test]
    fn small_documentation_change_stays_simple() {
        assert_eq!(route("Fix typo in README").tier, Tier::Simple);
    }

    #[test]
    fn mixed_documentation_and_debugging_keep_the_fault_tier() {
        for prompt in [
            "Fix a README typo and fix the failing login test",
            "Fix the failing login test and fix a README typo",
            "Fix a README typo and repair failing login tests",
            "Repair failing login tests and fix a README typo",
            "Repair the worker crash",
            "Fix a README typo and repair the worker crash",
            "Repair the worker crash and fix a README typo",
            "Fix a typo and resolve the startup regression",
            "Update the README and debug the worker",
            "Fix a README typo and investigate the login error",
        ] {
            let decision = route(prompt);
            assert_eq!(decision.tier, Tier::Standard, "{prompt}");
            assert_eq!(decision.intent, Intent::Debugging, "{prompt}");
        }
        assert_eq!(
            route("Fix a README typo and repair authentication").tier,
            Tier::Complex
        );
        assert_eq!(
            route("Fix a typo in the README test example").tier,
            Tier::Simple
        );
        for prompt in ["Fix a README typo", "Correct spelling in the README"] {
            assert_eq!(route(prompt).tier, Tier::Simple, "{prompt}");
        }
    }

    #[test]
    fn mixed_documentation_and_technical_constraints_keep_the_complex_tier() {
        for prompt in [
            "Fix a README typo and resolve the worker deadlock",
            "Resolve the worker deadlock and fix a README typo",
            "Fix a README typo and fix the race condition",
        ] {
            let decision = route(prompt);
            assert_eq!(decision.tier, Tier::Complex, "{prompt}");
            assert_eq!(decision.intent, Intent::Debugging, "{prompt}");
        }
    }

    #[test]
    fn ordinary_feature_is_standard() {
        assert_eq!(route("Add a profile feature").tier, Tier::Standard);
    }

    #[test]
    fn sensitive_auth_fix_is_complex() {
        assert_eq!(route("Fix authentication redirect bug").tier, Tier::Complex);
    }

    #[test]
    fn common_vulnerability_tasks_are_security_sensitive() {
        for prompt in [
            "Prevent SQL injection in the search endpoint",
            "Patch XSS in profile rendering",
            "Prevent CSRF on form submission",
            "Stop SSRF in the URL fetcher",
            "Block path traversal in file downloads",
            "Prevent command injection in the launcher",
            "Patch remote code execution in the parser",
        ] {
            let decision = route(prompt);
            assert_eq!(decision.intent, Intent::Security, "{prompt}");
            assert_eq!(decision.tier, Tier::Complex, "{prompt}");
        }
        assert_eq!(
            route("Explain xssafe variable naming").intent,
            Intent::General
        );
    }

    #[test]
    fn architecture_work_is_complex() {
        assert_eq!(route("Redesign the architecture").tier, Tier::Complex);
    }

    #[test]
    fn migration_and_data_loss_need_complex_review() {
        assert_eq!(route("Migrate billing database schema").tier, Tier::Complex);
        assert_eq!(route("Repair data loss regression").tier, Tier::Complex);
    }

    #[test]
    fn explicit_migration_copy_edits_stay_simple() {
        for prompt in [
            "Correct a spelling mistake in the help text for database migrations.",
            "Fix a typo in the database migration documentation",
            "  Fix typo in the database migration help text.  ",
            "Correct a typo in the documentation for database migrations.",
        ] {
            let decision = route(prompt);
            assert_eq!(decision.tier, Tier::Simple, "{prompt}");
            assert_eq!(decision.intent, Intent::Documentation, "{prompt}");
            assert_eq!(
                decision.reasons,
                ["copy edit limited to migration help or documentation"],
                "{prompt}"
            );
        }
    }

    #[test]
    fn migration_copy_edit_exception_keeps_work_and_mixed_requests_complex() {
        for prompt in [
            "Fix a typo in the database migration script.",
            "Rewrite the documentation for database migrations.",
            "Fix a typo in the database migration documentation and change the rollback.",
            "Fix a typo in the database migration documentation. Run the migration.",
            "Fix a typo in the database migration documentation\nThen run the migration.",
            "Run the migration, then fix a typo in the database migration documentation.",
        ] {
            let decision = route(prompt);
            assert_eq!(decision.tier, Tier::Complex, "{prompt}");
            assert!(
                decision.reasons.contains(&"architecture or migration"),
                "{prompt}"
            );
        }
    }

    #[test]
    fn sensitive_paths_at_repository_root_are_recognized() {
        for path in [
            "auth/login.rs",
            "security/rules.rs",
            "migrations/001.sql",
            ".env",
        ] {
            let context = RepoContext {
                is_repo: true,
                changed_paths: vec![path.to_string()],
            };
            assert_eq!(
                classify("Review these changes", &context).tier,
                Tier::Complex
            );
            assert_eq!(classify("Fix README typo", &context).tier, Tier::Simple);
        }
    }

    #[test]
    fn concurrency_is_complex() {
        assert_eq!(
            route("Fix intermittent concurrency crash").tier,
            Tier::Complex
        );
    }

    #[test]
    fn unrelated_git_changes_do_not_affect_routing() {
        let context = RepoContext {
            is_repo: true,
            changed_paths: vec!["src/auth/login.rs".to_string(); 9],
        };
        assert_eq!(classify("Fix typo in README", &context).tier, Tier::Simple);
    }

    #[test]
    fn referenced_security_paths_raise_tier() {
        let context = RepoContext {
            is_repo: true,
            changed_paths: vec!["src/security/rules.rs".to_string()],
        };
        assert_eq!(
            classify("Review these changes", &context).tier,
            Tier::Complex
        );
    }

    #[test]
    fn short_prompts_are_uncertain() {
        assert!(route("fix this").uncertain);
    }

    #[test]
    fn unresolved_symptoms_get_a_standard_floor_without_guessing_the_cause() {
        for prompt in [
            "The nightly job occasionally runs twice.",
            "The worker ran twice unexpectedly; it should run once.",
            "Our exports sometimes stop halfway. Track down the cause.",
        ] {
            let decision = route(prompt);
            assert_eq!(decision.intent, Intent::Debugging, "{prompt}");
            assert_eq!(decision.tier, Tier::Standard, "{prompt}");
            assert!(decision.uncertain, "{prompt}");
            assert_eq!(decision.reasons, ["reported symptom needs investigation"]);
        }
    }

    #[test]
    fn symptom_words_alone_do_not_change_intended_behavior_or_scope() {
        for prompt in [
            "The worker runs twice by design. Find out why.",
            "Fix a typo in the README example that runs twice.",
            "Add a test for a scheduled worker that runs twice.",
        ] {
            let decision = route(prompt);
            assert!(
                !decision
                    .reasons
                    .contains(&"reported symptom needs investigation"),
                "{prompt}"
            );
        }
        let known = route("Fix a race condition that runs the job twice.");
        assert_eq!(known.tier, Tier::Complex);
        assert!(!known.uncertain);
    }

    #[test]
    fn json_output_has_expected_fields() {
        let json = route("Fix the regression").to_json();
        assert!(json.contains("\"intent\":\"debugging\""));
        assert!(json.contains("\"model_override\":null"));
    }
}
