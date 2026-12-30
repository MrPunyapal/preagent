//! Explicit, bounded, simple line-based agent profiles. No automatic discovery.
use crate::cli::{self, Action, Options};
use std::{collections::BTreeSet, fs::File, io::Read};

const MAX_BYTES: u64 = 8192;

pub fn apply(options: &mut Options, path: &str) -> Result<(), String> {
    let file = File::open(path).map_err(|err| format!("cannot open preset: {err}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("cannot read preset: {err}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("preset exceeds 8 KiB".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "preset must be UTF-8".to_string())?;
    let preset = parse(&text)?;
    options.agent = preset.agent;
    options.model = preset.model;
    options.effort = preset.effort;
    options.oss = preset.oss;
    options.local_provider = preset.local_provider;
    Ok(())
}

pub(crate) fn parse(text: &str) -> Result<Options, String> {
    let mut args = vec!["run".to_string()];
    let mut seen = BTreeSet::new();
    for line in text.strip_prefix('\u{feff}').unwrap_or(text).lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, val) = line
            .split_once('=')
            .ok_or("preset lines must be key=value")?;
        let (key, val) = (key.trim(), val.trim());
        if !seen.insert(key) {
            return Err(format!("duplicate preset key: {key}"));
        }
        if val.is_empty() || val.starts_with('-') || val.chars().any(char::is_control) {
            return Err(format!("invalid preset value for {key}"));
        }
        let flag = match key {
            "agent" => "--agent",
            "model" => "--model",
            "effort" => "--effort",
            "local_provider" => "--local-provider",
            "oss" => {
                match val {
                    "true" => args.push("--oss".into()),
                    "false" => {}
                    _ => return Err("oss must be true or false".into()),
                }
                continue;
            }
            _ => return Err(format!("unknown preset key: {key}")),
        };
        args.extend([flag.to_string(), val.to_string()]);
    }
    if !seen.contains("agent") {
        return Err("preset requires explicit agent=codex|claude|opencode".into());
    }
    args.extend(["--".into(), "preset validation only".into()]);
    match cli::parse(args)? {
        Action::Run(options) => Ok(options),
        _ => Err("invalid preset".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn valid_preset_reuses_agent_validation() {
        let opts =
            parse("agent=codex\noss=true\nlocal_provider=ollama\nmodel=local-model\neffort=none\n")
                .unwrap();
        assert!(opts.oss);
        assert_eq!(opts.model.as_deref(), Some("local-model"));
        assert_eq!(opts.effort.as_deref(), Some("none"));
    }
    #[test]
    fn rejects_unsafe_or_invalid_options() {
        for text in [
            "model=x",
            "agent=claude\noss=true",
            "agent=codex\nagent=claude",
            "agent=opencode\neffort=high",
            "agent=codex\nmodel=--help",
            "agent=codex\nmodel=bad\0name",
            "agent=codex\ncommand=exec",
        ] {
            assert!(parse(text).is_err(), "{text:?}");
        }
    }
}
