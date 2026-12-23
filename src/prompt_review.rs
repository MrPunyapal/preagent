//! Deterministic, optional advice; never mutates or forwards the original prompt.
use crate::router::{Decision, Intent, Tier};

pub(crate) fn suggestions(decision: &Decision) -> Vec<&str> {
    let mut items = vec![
        "State the desired outcome and what must remain unchanged.",
        "Name the verification or test that would demonstrate success.",
    ];
    if decision.uncertain {
        items.push(
            "Include the observed symptom, reproduction steps, and relevant error or file names.",
        );
    }
    match decision.intent {
        Intent::Security => {
            items.push("Specify the security boundary and negative acceptance tests.")
        }
        Intent::Refactoring | Intent::Architecture => {
            items.push("Identify interfaces and behavior that must remain compatible.")
        }
        Intent::Documentation => {
            items.push("Identify the audience and the exact documentation scope.")
        }
        _ => {}
    }
    match decision.tier {
        Tier::Simple => {
            items.push("Consider a low-effort preset if the scope is genuinely narrow.")
        }
        Tier::Standard => {
            items.push("Consider a medium-effort preset; review scope and impact first.")
        }
        Tier::Complex => items
            .push("Prefer a higher-effort preset and explicit verification for high-risk changes."),
    }
    items
}

pub fn text(decision: &Decision) -> String {
    format!(
        "Prompt review (advisory only; original unchanged):\n{}",
        suggestions(decision)
            .into_iter()
            .map(|item| format!("- {item}"))
            .collect::<Vec<_>>()
            .join("\n")
    )
}

pub fn json(decision: &Decision) -> String {
    format!(
        "[{}]",
        suggestions(decision)
            .into_iter()
            .map(crate::slm::json_quote)
            .collect::<Vec<_>>()
            .join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn high_risk_advice_is_explicit() {
        let d = crate::router::classify(
            "Fix authentication vulnerability",
            &crate::context::RepoContext::default(),
        );
        assert!(text(&d).contains("higher-effort"));
        assert!(json(&d).contains("security boundary"));
    }
}
