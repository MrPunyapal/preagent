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
    ollama: OllamaStatus,
    #[cfg(windows)]
    shim_only_agents: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum OllamaStatus {
    InvalidConfiguration(String),
    Unreachable,
    Reachable,
}

impl OllamaStatus {
    fn is_reachable(&self) -> bool {
        matches!(self, Self::Reachable)
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::InvalidConfiguration(_) => "invalid_configuration",
            Self::Unreachable => "unreachable",
            Self::Reachable => "reachable",
        }
    }
}

fn probe_ollama(port: Result<u16, String>, probe: impl FnOnce(SocketAddr) -> bool) -> OllamaStatus {
    match port {
        Ok(port) => {
            let address = SocketAddr::from(([127, 0, 0, 1], port));
            if probe(address) {
                OllamaStatus::Reachable
            } else {
                OllamaStatus::Unreachable
            }
        }
        Err(error) => OllamaStatus::InvalidConfiguration(error),
    }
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
    Diagnostics {
        git,
        codex,
        claude,
        opencode,
        #[cfg(windows)]
        shim_only_agents,
        ollama: probe_ollama(crate::slm::local_port(), |address| {
            TcpStream::connect_timeout(&address, Duration::from_millis(250)).is_ok()
        }),
    }
}

impl Diagnostics {
    pub fn to_text(&self, verbose: bool) -> String {
        let state = |found| if found { "detected" } else { "not detected" };
        let ollama_state = match &self.ollama {
            OllamaStatus::InvalidConfiguration(_) => "not checked (invalid configuration)",
            OllamaStatus::Unreachable => "not reachable",
            OllamaStatus::Reachable => "reachable (TCP only)",
        };
        let mut output = format!(
            "Preagent local diagnostics (no cloud calls)\nGit: {}\nCodex: {}\nClaude Code: {}\nOpenCode: {}\nOllama loopback: {}\n\
             CLI detection checks PATH only; no credentials or model access were tested.",
            state(self.git),
            state(self.codex),
            state(self.claude),
            state(self.opencode),
            ollama_state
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
        match &self.ollama {
            OllamaStatus::InvalidConfiguration(error) => output.push_str(&format!(
                "\nOllama configuration error: {error}. Correct PREAGENT_OLLAMA_PORT or unset it. \
                 Rules-based routing works without Ollama."
            )),
            OllamaStatus::Unreachable => output.push_str(
                "\nOptional Ollama runtime is not reachable at 127.0.0.1. Start your existing \
                 local server if you want --slm or 'preagent models'. Rules-based routing \
                 works without Ollama.",
            ),
            OllamaStatus::Reachable => output.push_str(
                "\nOllama accepted a local TCP connection. Model discovery and inference were not tested.",
            ),
        }
        if verbose {
            output.push_str(
                "\n\nDetails:\n\
                 - Agent and Git detection inspect PATH; no executable is launched.\n\
                 - Ollama detection checks only a local TCP connection, not model availability or inference.\n\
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
            "{{\"git\":{},\"codex\":{},\"claude\":{},\"opencode\":{},\"ollama_loopback\":{},\"ollama_status\":\"{}\"}}",
            self.git,
            self.codex,
            self.claude,
            self.opencode,
            self.ollama.is_reachable(),
            self.ollama.as_str()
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
            ollama: OllamaStatus::Unreachable,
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
            "{\"git\":false,\"codex\":false,\"claude\":false,\"opencode\":false,\"ollama_loopback\":false,\"ollama_status\":\"unreachable\"}"
        );
    }

    #[test]
    fn diagnostics_never_require_an_installed_agent() {
        let result = check();
        assert!(result.to_json().contains("\"ollama_loopback\":"));
        assert!(result.to_text(false).contains("no cloud calls"));
        assert!(result.to_text(true).contains("no executable is launched"));
    }

    #[test]
    fn invalid_configuration_does_not_attempt_a_connection() {
        let mut attempted = false;
        let status = probe_ollama(Err("invalid configuration".into()), |_| {
            attempted = true;
            true
        });
        assert!(!attempted);
        assert_eq!(
            status,
            OllamaStatus::InvalidConfiguration("invalid configuration".into())
        );
        assert!(!status.is_reachable());
        assert_eq!(status.as_str(), "invalid_configuration");
    }

    #[test]
    fn ollama_probe_uses_only_loopback_and_reports_tcp_state() {
        let mut observed = None;
        let status = probe_ollama(Ok(43210), |address| {
            observed = Some(address);
            true
        });
        assert_eq!(observed.unwrap(), SocketAddr::from(([127, 0, 0, 1], 43210)));
        assert_eq!(status, OllamaStatus::Reachable);
        assert!(status.is_reachable());
    }
}
