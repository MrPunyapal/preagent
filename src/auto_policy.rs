//! Opt-in, deterministic model selection. The user supplies every model ID.
use crate::{
    cli::Options,
    router::{Decision, Tier},
};
use std::{collections::BTreeMap, fs::File, io::Read};

pub struct Policy {
    simple: Options,
    standard: Options,
    complex: Options,
}
impl Policy {
    pub fn load(path: &str) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("cannot open auto policy: {e}"))?;
        let mut bytes = Vec::new();
        file.take(8193)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("cannot read auto policy: {e}"))?;
        if bytes.len() > 8192 {
            return Err("auto policy exceeds 8 KiB".into());
        }
        let text = String::from_utf8(bytes).map_err(|_| "auto policy must be UTF-8")?;
        Self::parse(&text)
    }
    fn parse(text: &str) -> Result<Self, String> {
        let mut fields = BTreeMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or("policy lines must be key=value")?;
            let (key, value) = (key.trim(), value.trim());
            if !matches!(
                key,
                "agent"
                    | "simple_model"
                    | "simple_effort"
                    | "standard_model"
                    | "standard_effort"
                    | "complex_model"
                    | "complex_effort"
            ) {
                return Err(format!("unknown auto policy key: {key}"));
            }
            if value.is_empty() || value.starts_with('-') || value.chars().any(char::is_control) {
                return Err(format!("invalid policy value for {key}"));
            }
            if fields.insert(key, value).is_some() {
                return Err(format!("duplicate policy key: {key}"));
            }
        }
        let get = |name: &str| {
            fields
                .get(name)
                .copied()
                .ok_or_else(|| format!("auto policy missing {name}"))
        };
        let agent = get("agent")?;
        if !matches!(agent, "codex" | "claude") {
            return Err("automatic model and effort policy supports codex and claude".into());
        }
        let tier = |name: &str| {
            let model = get(&format!("{name}_model"))?;
            if model.len() > 256
                || !model
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._:/@+-".contains(&b))
            {
                return Err(format!("{name}_model must be a portable model identifier"));
            }
            let effort = get(&format!("{name}_effort"))?;
            crate::preset::parse(&format!("agent={agent}\nmodel={model}\neffort={effort}\n"))
        };
        Ok(Self {
            simple: tier("simple")?,
            standard: tier("standard")?,
            complex: tier("complex")?,
        })
    }
    pub fn select(&self, decision: &Decision) -> (Tier, &Options) {
        // Uncertainty must not be automatically downrouted to the lowest tier.
        let tier = effective_tier(decision);
        (
            tier,
            match tier {
                Tier::Simple => &self.simple,
                Tier::Standard => &self.standard,
                Tier::Complex => &self.complex,
            },
        )
    }
}

pub fn effective_tier(decision: &Decision) -> Tier {
    if decision.uncertain && decision.tier == Tier::Simple {
        Tier::Standard
    } else {
        decision.tier
    }
}

impl Policy {
    fn definitions(&self) -> Vec<(String, String)> {
        [("simple",&self.simple),("standard",&self.standard),("complex",&self.complex)]
        .iter().map(|(tier,opts)| {
            let role=format!("preagent-{tier}");
            let model=opts.model.as_deref().expect("validated model");
            let effort=opts.effort.as_deref().expect("validated effort");
            let instructions="Handle only the assigned task and preserve its requested scope. Inherit native permissions and provider; do not escalate permissions, create nested agents, change models or contact external services without authorization. Verify results and report limitations.";
            match opts.agent {
                crate::cli::Agent::Codex => (format!("{role}.toml"),format!("name = \"{role}\"\ndescription = \"Preagent {tier} tier; use only when explicitly opted into routing\"\nmodel = \"{model}\"\nmodel_reasoning_effort = \"{effort}\"\ndeveloper_instructions = \"{instructions}\"\n")),
                crate::cli::Agent::Claude => (format!("{role}.md"),format!("---\nname: {role}\ndescription: Preagent {tier} tier; use only when explicitly opted into routing\nmodel: \"{model}\"\neffort: \"{effort}\"\n---\n\n{instructions}\n")),
                crate::cli::Agent::OpenCode => unreachable!("validated agent"),
            }
        }).collect()
    }
    pub fn export(&self, output: Option<&str>) -> Result<String, String> {
        let files = self.definitions();
        if let Some(path) = output {
            let root = std::path::Path::new(path);
            // create_dir requires a new final directory (never follow/overwrite an existing destination).
            std::fs::create_dir(root)
                .map_err(|err| format!("cannot create new export directory: {err}"))?;
            for (name, text) in &files {
                use std::io::Write;
                let mut file = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(root.join(name))
                    .map_err(|err| format!("export incomplete; cannot create {name}: {err}"))?;
                file.write_all(text.as_bytes())
                    .map_err(|err| format!("export incomplete; cannot write {name}: {err}"))?;
            }
            Ok(
                "Exported three native subagent definitions; no agent configuration changed."
                    .into(),
            )
        } else {
            Ok(files
                .iter()
                .map(|(name, text)| format!("--- {name} ---\n{text}"))
                .collect::<Vec<_>>()
                .join("\n"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const P:&str="agent=codex\nsimple_model=small\nsimple_effort=low\nstandard_model=middle\nstandard_effort=medium\ncomplex_model=large\ncomplex_effort=high\n";
    #[test]
    fn selects_all_tiers_and_no_low_uncertain_route() {
        let p = Policy::parse(P).unwrap();
        let ctx = crate::context::RepoContext::default();
        for (task, expected) in [
            ("Fix a README typo", "small"),
            ("Add pagination to users API", "middle"),
            ("Fix authentication vulnerability", "large"),
        ] {
            let d = crate::router::classify(task, &ctx);
            assert_eq!(p.select(&d).1.model.as_deref(), Some(expected));
        }
        let mut d = crate::router::classify("Fix a README typo", &ctx);
        d.uncertain = true;
        assert_eq!(p.select(&d).1.model.as_deref(), Some("middle"));
    }
    #[test]
    fn generated_delegates_match_the_policy() {
        let p = Policy::parse(P).unwrap();
        let files = p.definitions();
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].0, "preagent-simple.toml");
        assert!(files[2].1.contains("model = \"large\""));
        assert!(files[2].1.contains("model_reasoning_effort = \"high\""));
        let c = Policy::parse(&P.replace("agent=codex", "agent=claude")).unwrap();
        assert_eq!(c.definitions()[2].0, "preagent-complex.md");
        assert!(c.definitions()[1].1.contains("effort: \"medium\""));
    }
    #[test]
    fn policy_never_invents_or_accepts_unsafe_options() {
        for invalid in [
            P.replace("complex_model=large\n", ""),
            format!("{P}agent=claude"),
            format!("{P}provider=anything"),
            P.replace("complex_effort=high", "complex_effort=invalid"),
            P.replace("agent=codex", "agent=opencode"),
        ] {
            assert!(Policy::parse(&invalid).is_err());
        }
    }
}
