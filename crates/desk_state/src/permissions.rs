// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Docker socket permission page (Linux): what the app found when it tried `/var/run/docker.sock`, what that means, and the exact
//! commands to copy. Spec: `docs/spec-linux-platform.md` (linux-S16..S24).
//!
//! The reducer is pure. The page's view reads the facts (a connect attempt, `/etc/group`, the process's groups) and sends them in as
//! [`PermissionsAction::Checked`]; the app never runs `sudo`: it only shows the command.

/// What a connect to the Docker socket did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Connect {
    Ok,
    /// The socket exists and this person may not use it (EACCES).
    Denied,
    /// There is no socket file.
    Missing,
    /// The file exists and nothing answers (the daemon is stopped).
    Refused,
    Other(String),
}

/// What the app could read about the person, the `docker` group and a rootless Docker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// The login name, when it could be read and is safe to put in a command.
    pub user: Option<String>,
    pub connect: Connect,
    /// `/etc/group` has a group called `docker`.
    pub group_exists: bool,
    /// `/etc/group` lists the person in `docker`.
    pub listed_in_group: bool,
    /// This running session already has the `docker` group (it is among the process's groups).
    pub session_has_group: bool,
    /// `$XDG_RUNTIME_DIR/docker.sock` exists: a rootless Docker is running for this person.
    pub rootless_socket: Option<String>,
}

/// What the facts mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Diagnosis {
    /// The socket answers: nothing to explain.
    Reachable,
    /// Not in the `docker` group (or no such group).
    NotInGroup,
    /// In the group, but this session started before that: a new login (or `newgrp docker`) is needed.
    NeedsNewLogin,
    /// No socket: Docker is not installed or not started.
    NoDocker,
    /// The socket is there and the daemon does not answer.
    DaemonStopped,
    Other(String),
}

pub fn diagnose(f: &Facts) -> Diagnosis {
    match &f.connect {
        Connect::Ok => Diagnosis::Reachable,
        Connect::Missing => Diagnosis::NoDocker,
        Connect::Refused => Diagnosis::DaemonStopped,
        Connect::Other(m) => Diagnosis::Other(m.clone()),
        Connect::Denied if f.listed_in_group && !f.session_has_group => Diagnosis::NeedsNewLogin,
        Connect::Denied => Diagnosis::NotInGroup,
    }
}

/// One thing to copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandLine {
    /// The id the Copy button and the test driver use.
    pub id: &'static str,
    /// One line telling what the command does.
    pub label: &'static str,
    pub text: String,
}

/// The commands for a diagnosis, in the order a person runs them. Empty for `Reachable` and `Other`.
pub fn commands(f: &Facts) -> Vec<CommandLine> {
    let user = f.user.as_deref().unwrap_or("$USER");
    let cmd = |id, label, text: String| CommandLine { id, label, text };
    match diagnose(f) {
        Diagnosis::Reachable | Diagnosis::Other(_) => vec![],
        Diagnosis::NotInGroup => {
            let mut v = Vec::new();
            if !f.group_exists {
                v.push(cmd(
                    "create-group",
                    "Create the docker group (once)",
                    "sudo groupadd docker".into(),
                ));
            }
            v.push(cmd(
                "add-user",
                "Add yourself to the docker group",
                format!("sudo usermod -aG docker {user}"),
            ));
            v.push(cmd(
                "new-group",
                "Use the new group in this terminal, or log out and in again",
                "newgrp docker".into(),
            ));
            v
        }
        Diagnosis::NeedsNewLogin => vec![cmd(
            "new-group",
            "Use the group in this terminal, or log out and in again",
            "newgrp docker".into(),
        )],
        Diagnosis::NoDocker => vec![cmd(
            "start-docker",
            "Start Docker (install Docker Engine from your distribution first if it is missing)",
            "sudo systemctl enable --now docker".into(),
        )],
        Diagnosis::DaemonStopped => vec![cmd(
            "start-docker",
            "Start Docker",
            "sudo systemctl start docker".into(),
        )],
    }
}

/// The commands for a rootless Docker: no group, no root. Shown as the other way, below the main one.
pub fn rootless_commands() -> Vec<CommandLine> {
    vec![
        CommandLine {
            id: "rootless-setup",
            label: "Set up a Docker that runs as you",
            text: "dockerd-rootless-setuptool.sh install".into(),
        },
        CommandLine {
            id: "rootless-context",
            label: "Make docker use it",
            text: "docker context use rootless".into(),
        },
    ]
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Checking,
    Done(Facts),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PermissionsState {
    pub phase: Phase,
    /// The command id whose Copy was pressed last (the button reads "Copied" for a moment).
    pub copied: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PermissionsAction {
    /// Start (or restart) the check: the view reads the facts and answers with `Checked`.
    Check,
    Checked(Facts),
    /// A Copy button was pressed: the view puts the command on the clipboard.
    Copy(&'static str),
    /// The "Copied" mark timed out.
    ClearCopied,
}

/// What the app must do next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PermissionsEffect {
    /// Read the facts (connect, groups) and send `Checked`.
    ReadFacts,
    /// Put this text on the clipboard.
    Clipboard(String),
}

pub fn reduce(state: &mut PermissionsState, action: PermissionsAction) -> Vec<PermissionsEffect> {
    match action {
        PermissionsAction::Check => {
            state.phase = Phase::Checking;
            state.copied = None;
            vec![PermissionsEffect::ReadFacts]
        }
        PermissionsAction::Checked(f) => {
            state.phase = Phase::Done(f);
            vec![]
        }
        PermissionsAction::Copy(id) => {
            let Phase::Done(f) = &state.phase else {
                return vec![];
            };
            let text = commands(f)
                .into_iter()
                .chain(rootless_commands())
                .find(|c| c.id == id)
                .map(|c| c.text);
            match text {
                Some(t) => {
                    state.copied = Some(id);
                    vec![PermissionsEffect::Clipboard(t)]
                }
                None => vec![],
            }
        }
        PermissionsAction::ClearCopied => {
            state.copied = None;
            vec![]
        }
    }
}

/// A login name that is safe to paste into a shell line: letters, digits, `.`, `_`, `-`, not starting with `-`.
pub fn safe_user(name: &str) -> Option<String> {
    let ok = !name.is_empty()
        && name.len() <= 32
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    ok.then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(connect: Connect) -> Facts {
        Facts {
            user: Some("alice".into()),
            connect,
            group_exists: true,
            listed_in_group: false,
            session_has_group: false,
            rootless_socket: None,
        }
    }

    #[test]
    fn linux_s16_denied_and_not_in_the_group_shows_the_usermod_command_for_this_user() {
        let f = facts(Connect::Denied);
        assert_eq!(diagnose(&f), Diagnosis::NotInGroup);
        let c = commands(&f);
        assert_eq!(c[0].text, "sudo usermod -aG docker alice");
        assert_eq!(c[1].text, "newgrp docker");
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn linux_s17_a_missing_group_is_created_first_and_an_unknown_user_stays_a_variable() {
        let mut f = facts(Connect::Denied);
        f.group_exists = false;
        f.user = None;
        let c = commands(&f);
        assert_eq!(c[0].text, "sudo groupadd docker");
        assert_eq!(c[1].text, "sudo usermod -aG docker $USER");
    }

    #[test]
    fn linux_s18_in_the_group_but_not_in_this_session_asks_for_a_new_login() {
        let mut f = facts(Connect::Denied);
        f.listed_in_group = true;
        assert_eq!(diagnose(&f), Diagnosis::NeedsNewLogin);
        assert_eq!(
            commands(&f)
                .iter()
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>(),
            ["newgrp docker"]
        );
    }

    #[test]
    fn linux_s19_no_socket_and_a_stopped_daemon_are_not_a_group_problem() {
        assert_eq!(diagnose(&facts(Connect::Missing)), Diagnosis::NoDocker);
        assert_eq!(diagnose(&facts(Connect::Refused)), Diagnosis::DaemonStopped);
        assert_eq!(
            commands(&facts(Connect::Refused))[0].text,
            "sudo systemctl start docker"
        );
        assert!(commands(&facts(Connect::Ok)).is_empty());
    }

    #[test]
    fn linux_s20_no_command_is_ever_run_by_the_reducer_only_copied() {
        let mut s = PermissionsState::default();
        assert_eq!(
            reduce(&mut s, PermissionsAction::Check),
            vec![PermissionsEffect::ReadFacts]
        );
        assert!(reduce(&mut s, PermissionsAction::Checked(facts(Connect::Denied))).is_empty());
        assert_eq!(
            reduce(&mut s, PermissionsAction::Copy("add-user")),
            vec![PermissionsEffect::Clipboard(
                "sudo usermod -aG docker alice".into()
            )]
        );
        assert_eq!(s.copied, Some("add-user"));
        reduce(&mut s, PermissionsAction::ClearCopied);
        assert_eq!(s.copied, None);
        // A command that is not on the page cannot be copied.
        assert!(reduce(&mut s, PermissionsAction::Copy("rm-rf")).is_empty());
        assert_eq!(s.copied, None);
    }

    #[test]
    fn linux_s21_a_login_name_with_shell_characters_is_not_used_in_a_command() {
        assert_eq!(safe_user("alice.b-c_d").as_deref(), Some("alice.b-c_d"));
        for bad in ["", "a b", "a;rm", "$(x)", "-x", "a`b`"] {
            assert_eq!(safe_user(bad), None, "{bad}");
        }
    }
}
