//! Local diagnostics: inspect PATH without executing providers or sending data.
use std::env;
use std::net::{SocketAddr, TcpStream};
#[cfg(windows)]
use std::path::PathBuf;
use std::time::Duration;

pub struct Diagnostics {
    git: bool,
    codex: bool,
    claude: bool,
    opencode: bool,
    ollama: bool,
    #[cfg(windows)]
    shim_only_agents: Vec<&'static str>,
}

#[cfg(windows)]
pub(crate) fn native_executable(name: &str) -> Option<PathBuf> {
    // Reuse the same .exe-only PATH check for diagnostics and execution.
    // A .cmd/.bat shim must never receive an untrusted coding prompt.
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|directory| directory.join(format!("{name}.exe")))
        .find(|candidate| candidate.is_file())
}

#[cfg(windows)]
fn batch_shim_exists(name: &str) -> bool {
    let Some(path) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path).any(|directory| {
        ["cmd", "bat"]
            .iter()
            .any(|extension| directory.join(format!("{name}.{extension}")).is_file())
    })
}

fn executable_exists(name: &str) -> bool {
    #[cfg(windows)]
    {
        native_executable(name).is_some()
    }
    #[cfg(not(windows))]
    {
        let Some(path) = env::var_os("PATH") else {
            return false;
        };
        env::split_paths(&path).any(|directory| directory.join(name).is_file())
    }
}

pub fn check() -> Diagnostics {
    let git = executable_exists("git");
    let codex = executable_exists("codex");
    let claude = executable_exists("claude");
    let opencode = executable_exists("opencode");
    #[cfg(windows)]
    let shim_only_agents = [
        ("Codex", "codex", codex),
        ("Claude Code", "claude", claude),
        ("OpenCode", "opencode", opencode),
    ]
    .iter()
    .filter_map(|(label, name, found)| {
        if !found && batch_shim_exists(name) {
            Some(*label)
        } else {
            None
        }
    })
    .collect();
    let port = env::var("PREAGENT_OLLAMA_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|port| *port > 0)
        .unwrap_or(11434);
    Diagnostics {
        git,
        codex,
        claude,
        opencode,
        #[cfg(windows)]
        shim_only_agents,
        ollama: TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(250),
        )
        .is_ok(),
    }
}

impl Diagnostics {
    pub fn to_text(&self, verbose: bool) -> String {
        let state = |found| if found { "detected" } else { "not detected" };
        let mut output = format!(
            "Preagent local diagnostics (no cloud calls)\nGit: {}\nCodex: {}\nClaude Code: {}\nOpenCode: {}\nOllama loopback: {}\n\
             CLI detection checks PATH only; no credentials or model access were tested.",
            state(self.git),
            state(self.codex),
            state(self.claude),
            state(self.opencode),
            state(self.ollama)
        );

        if !self.codex && !self.claude && !self.opencode {
            output.push_str(
                "\n\nNext step: No native coding agent was detected. Install a supported agent \
                 and make its executable available on PATH. 'preagent run --dry-run' works without one.",
            );
        }
        #[cfg(windows)]
        if !self.shim_only_agents.is_empty() {
            output.push_str(&format!(
                "\nWindows: {} found only as .cmd/.bat shims; a native .exe is required for safe execution.",
                self.shim_only_agents.join(", ")
            ));
        }
        if !self.ollama {
            output.push_str(
                "\nOptional: Ollama loopback is not reachable. Start your existing local \
                 Ollama server if you want --slm or 'preagent models'. \
                 Rules-based routing works without Ollama.",
            );
        }
        if verbose {
            output.push_str(
                "\n\nDetails:\n\
                 - Agent and Git detection inspect PATH; no executable is launched.\n\
                 - Ollama detection checks only a local TCP connection, not model availability.\n\
                 - Detection does not verify agent credentials, subscriptions or model capability.\n\
                 - Run 'preagent quickstart' for safe examples and 'preagent help run' for agent options.",
            );
            #[cfg(windows)]
            output.push_str(
                "\n- Windows agent launchers must be native .exe files; .cmd/.bat shims are never run.",
            );
        }
        output
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"git\":{},\"codex\":{},\"claude\":{},\"opencode\":{},\"ollama_loopback\":{}}}",
            self.git, self.codex, self.claude, self.opencode, self.ollama
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_agents_produce_safe_next_steps_without_suggesting_paid_services() {
        let report = Diagnostics {
            git: false,
            codex: false,
            claude: false,
            opencode: false,
            ollama: false,
            #[cfg(windows)]
            shim_only_agents: Vec::new(),
        };
        let text = report.to_text(false);
        assert!(text.contains("No native coding agent was detected"));
        assert!(text.contains("Rules-based routing works without Ollama"));
        assert!(text.contains("run --dry-run"));
        assert!(!text.contains("download a model"));
        assert_eq!(
            report.to_json(),
            "{\"git\":false,\"codex\":false,\"claude\":false,\"opencode\":false,\"ollama_loopback\":false}"
        );
    }

    #[test]
    fn diagnostics_never_require_an_installed_agent() {
        let result = check();
        assert!(result.to_json().contains("\"ollama_loopback\":"));
        assert!(result.to_text(false).contains("no cloud calls"));
        assert!(result.to_text(true).contains("no executable is launched"));
    }
}
