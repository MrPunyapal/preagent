//! Opt-in, deterministic model selection. The user supplies every model ID.
use crate::{
    cli::Options,
    router::{Decision, Tier},
};
use std::{collections::BTreeMap, fs::File, io::Read};

// OpenCode V2 accepts provider/model[#variant]. Restrict auto policies to
// explicit, portable identifiers and never select a different provider.
fn opencode_provider(value: &str) -> Option<&str> {
    if value.len() > 256 {
        return None;
    }
    let (reference, variant) = value
        .split_once('#')
        .map_or((value, None), |(r, v)| (r, Some(v)));
    let portable = |part: &str, extra: &[u8]| {
        part.as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
    };
    if variant.is_some_and(|v| !portable(v, b"._-")) {
        return None;
    }
    let (provider, model) = reference.split_once('/')?;
    if !portable(provider, b"._-") || !model.split('/').all(|p| portable(p, b"._:@+-")) {
        return None;
    }
    Some(provider)
}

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
        for line in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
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
        if !matches!(agent, "codex" | "claude" | "opencode") {
            return Err("automatic model policy supports codex, claude and opencode".into());
        }
        if agent == "opencode" {
            let mut chosen_provider = None;
            for tier in ["simple", "standard", "complex"] {
                if fields.contains_key(format!("{tier}_effort").as_str()) {
                    return Err("OpenCode auto policy uses native #variant, not effort keys".into());
                }
                let model = get(&format!("{tier}_model"))?;
                let provider = opencode_provider(model).ok_or_else(|| {
                    format!("{tier}_model must use explicit OpenCode provider/model[#variant]")
                })?;
                if chosen_provider.is_some_and(|previous| previous != provider) {
                    return Err(
                        "OpenCode auto policy requires the same provider in all tiers".into(),
                    );
                }
                chosen_provider = Some(provider);
            }
        }
        let tier = |name: &str| {
            let model = get(&format!("{name}_model"))?;
            if agent == "opencode" {
                return crate::preset::parse(&format!("agent={agent}\nmodel={model}\n"));
            }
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
    fn definitions(&self) -> Result<Vec<(String, String)>, String> {
        if self.simple.agent == crate::cli::Agent::OpenCode {
            return Err("delegates supports Codex and Claude policies only".into());
        }
        Ok([("simple",&self.simple),("standard",&self.standard),("complex",&self.complex)]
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
        }).collect())
    }
    pub fn export(&self, output: Option<&str>) -> Result<String, String> {
        let files = self.definitions()?;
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
        let files = p.definitions().unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].0, "preagent-simple.toml");
        assert!(files[2].1.contains("model = \"large\""));
        assert!(files[2].1.contains("model_reasoning_effort = \"high\""));
        let c = Policy::parse(&P.replace("agent=codex", "agent=claude")).unwrap();
        assert_eq!(c.definitions().unwrap()[2].0, "preagent-complex.md");
        assert!(c.definitions().unwrap()[1].1.contains("effort: \"medium\""));
    }
    const OC: &str = "agent=opencode\nsimple_model=example/small#fast\nstandard_model=example/middle\ncomplex_model=example/vendor/large:local#deep\n";

    #[test]
    fn opencode_policy_selects_only_explicit_models_and_native_variants() {
        let p = Policy::parse(OC).unwrap();
        let ctx = crate::context::RepoContext::default();
        for (task, model) in [
            ("Fix a README typo", "example/small#fast"),
            ("Add pagination to users API", "example/middle"),
            (
                "Fix authentication vulnerability",
                "example/vendor/large:local#deep",
            ),
        ] {
            let d = crate::router::classify(task, &ctx);
            let chosen = p.select(&d).1;
            assert_eq!(chosen.agent, crate::cli::Agent::OpenCode);
            assert_eq!(chosen.model.as_deref(), Some(model));
            assert!(chosen.effort.is_none());
        }
        let mut uncertain = crate::router::classify("Fix a README typo", &ctx);
        uncertain.uncertain = true;
        assert_eq!(
            p.select(&uncertain).1.model.as_deref(),
            Some("example/middle")
        );
        assert!(p.definitions().is_err());
    }

    #[test]
    fn opencode_policy_rejects_ambiguous_or_mixed_provider_ids() {
        for invalid in [
            "small",
            "example/",
            "/small",
            "example//small",
            "example/small/",
            "example/small#",
            "example/small#one#two",
            "example/small #fast",
            "example/small#fast/extra",
            "other/small",
            "example/--help",
            "example/small#-high",
            "example/.*",
            &format!("example/{}", "x".repeat(256)),
        ] {
            assert!(
                Policy::parse(&OC.replace("example/small#fast", invalid)).is_err(),
                "{invalid}"
            );
        }
        for invalid in [
            format!("{OC}simple_effort=low\n"),
            format!("{OC}provider=example\n"),
            format!("{OC}simple_model=example/other\n"),
            OC.replace("complex_model=example/vendor/large:local#deep\n", ""),
            OC.replace("agent=opencode", "agent=codex"),
        ] {
            assert!(Policy::parse(&invalid).is_err(), "{invalid}");
        }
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
