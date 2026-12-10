//! Reading the lines `colima start` prints (logrus: `time=… level=info msg="starting colima" context=vm`, or the short `INFO[0000] …` form)
//! into the words to show, the step they belong to and a fraction. The same rules as `desk_core::colima::progress` of the engine track;
//! this copy has no other dependency so the agent can run without that module (swap it in when the two meet). Case: `CASE-COLIMA-06`.

use desk_model::MachineStep;

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    pub step: Option<MachineStep>,
    pub fraction: Option<f64>,
}

/// A line that ends the command and comes back as its error, so it is not also progress.
pub fn is_failure(line: &str) -> bool {
    line.contains("level=fatal")
        || line.contains("level=error")
        || line.starts_with("FATA")
        || line.starts_with("ERRO")
}

/// The message of a logrus line, or the trimmed line when it has none.
fn message(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let Some(at) = line.find("msg=") else {
        return Some(strip_level(line));
    };
    let rest = &line[at + 4..];
    if !rest.starts_with('"') {
        return Some(rest.chars().take_while(|c| *c != ' ').collect());
    }
    let (mut out, mut escaped) = (String::new(), false);
    for c in rest.chars().skip(1) {
        if escaped {
            out.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            break;
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// `INFO[0000] starting colima` → `starting colima`.
fn strip_level(line: &str) -> String {
    for level in ["INFO", "WARN", "ERRO", "FATA", "DEBU"] {
        if let Some(rest) = line.strip_prefix(level) {
            if rest.starts_with('[') {
                if let Some(close) = line.find(']') {
                    return line[close + 1..].trim().to_string();
                }
            }
        }
    }
    line.to_string()
}

fn context(line: &str) -> Option<String> {
    let at = line.find("context=")?;
    let value: String = line[at + 8..]
        .chars()
        .take_while(|c| !c.is_whitespace())
        .collect();
    Some(value.trim_matches('"').to_string())
}

/// The percentage in `… 42%` → 0.42.
fn percentage(text: &str) -> Option<f64> {
    let at = text.find('%')?;
    let digits: String = text[..at]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits
        .parse::<f64>()
        .ok()
        .map(|p| (p / 100.0).clamp(0.0, 1.0))
}

fn lima_boot(lower: &str) -> bool {
    lower.starts_with("starting the instance")
        || lower.starts_with("[hostagent]")
        || lower.starts_with('(')
        || lower.starts_with("ssh local port")
        || lower.starts_with("resize instance")
        || lower.starts_with("ready.")
}

/// One line Colima printed. None for blank lines and failure lines.
pub fn read(line: &str) -> Option<Line> {
    if is_failure(line) {
        return None;
    }
    let mut text = message(line)?;
    if text.is_empty() {
        return None;
    }
    let context = context(line);
    if let Some(at) = text.find(" context=") {
        text = text[..at].trim().to_string();
    }
    if let Some(rest) = text.strip_prefix("[hostagent] ") {
        text = rest.to_string();
    }
    if text.starts_with("READY.") {
        text = "Machine ready".to_string();
    }
    let fraction = percentage(&text);
    let lower = text.to_lowercase();
    let kube = matches!(context.as_deref(), Some("kubernetes" | "k8s"));
    let step = if lower.starts_with("stopping") {
        None // an edit or restart stops first; those lines start no step of the start that follows
    } else if kube
        && (lower.starts_with("provisioning")
            || lower.contains("download")
            || lower.contains("installing")
            || lower.starts_with("loading oci images"))
    {
        Some(MachineStep::KubernetesDownload)
    } else if lower.contains("download")
        || lower.starts_with("decompressing")
        || (fraction.is_some() && context.is_none())
    {
        Some(MachineStep::Download)
    } else if lower.contains("docker context")
        || lower.contains("setting up context")
        || lower.starts_with("successfully created context")
    {
        Some(MachineStep::DockerCommands)
    } else if context.is_none() && lima_boot(&lower) {
        Some(MachineStep::Vm)
    } else {
        match context.as_deref() {
            Some("vm") => Some(MachineStep::Vm),
            Some("docker" | "containerd" | "incus") => Some(MachineStep::Docker),
            Some("kubernetes" | "k8s") => Some(MachineStep::Kubernetes),
            _ => None,
        }
    };
    Some(Line {
        text,
        step,
        fraction,
    })
}
