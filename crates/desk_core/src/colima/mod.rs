//! The Colima adapter: [`desk_model::clients::Machines`] over the `colima` command line (list, details, config, start, stop, force stop,
//! restart, create, edit, delete, usage, version, logs). `COLIMA_HOME` of the environment chooses the state folder. Linux runs machines with
//! QEMU only, so a create or edit with the `vz` or `krunkit` VM type is refused with a plain error.
//!
//! Port of `Sources/DeskEngine/Colima` of the Swift app. Cases: `docs/test-cases-engine-colima.md` (ECOL).

mod config_file;
mod flags;
mod locate;
mod logs;
mod parse;
mod process;
mod runner;
#[cfg(test)]
pub(crate) mod tests;
mod usage;

pub use config_file::{
    config_path, lima_home, lima_instance, parse as parse_config, state_folder, Env,
};
pub use flags::{arguments as start_arguments, fixed_field_change};
pub use locate::{child_environment, find_colima};
pub use logs::{files as log_files, tail as tail_file};
pub use parse::{
    error_message, is_failure_line, log_message, parse_list, parse_status, parse_version,
    plain_words, progress, Progress, Step,
};
pub use usage::{parse as parse_usage, script as usage_script};

use async_channel::Sender;
use async_trait::async_trait;
use desk_model::clients::Machines;
use desk_model::*;
use runner::{Job, Output, RunError};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Time limits per kind of command.
#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    pub query: Duration,
    pub probe: Duration,
    /// Start, stop, restart, delete: a first start downloads an image.
    pub operation: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            query: Duration::from_secs(20),
            probe: Duration::from_secs(10),
            operation: Duration::from_secs(30 * 60),
        }
    }
}

/// Colima machines over the `colima` CLI.
#[derive(Clone)]
pub struct ColimaMachines {
    env: Env,
    chosen_path: Option<String>,
    timeouts: Timeouts,
}

impl ColimaMachines {
    /// `env`: the environment the child processes get (and `COLIMA_HOME` is read from).
    pub fn new(env: Env) -> Self {
        Self {
            env,
            chosen_path: None,
            timeouts: Timeouts::default(),
        }
    }

    pub fn from_process_env() -> Self {
        Self::new(std::env::vars().collect())
    }

    /// The `colima` path the person chose in Settings.
    pub fn with_path(mut self, path: Option<String>) -> Self {
        self.chosen_path = path;
        self
    }

    pub fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    pub fn colima_path(&self) -> Option<PathBuf> {
        find_colima(&self.env, self.chosen_path.as_deref())
    }

    // MARK: Plumbing

    async fn run(
        &self,
        args: &[String],
        timeout: Duration,
        sink: Option<runner::LineSink>,
    ) -> DeskResult<Output> {
        let executable = self
            .colima_path()
            .ok_or_else(DeskError::colima_not_installed)?;
        let env = child_environment(&self.env, Some(&executable));
        let job = Job {
            executable,
            args: args.to_vec(),
            env,
            timeout,
            on_stderr_line: sink,
        };
        runner::run(job).await.map_err(|e| match e {
            RunError::Missing => DeskError::colima_not_installed(),
            RunError::TimedOut => DeskError::new(
                ErrorCode::Timeout,
                format!(
                    "colima {} took too long",
                    args.first().map_or("", String::as_str)
                ),
            )
            .with_recovery("Try again"),
            RunError::Io(message) => DeskError::new(
                ErrorCode::CommandFailed,
                format!("colima could not run: {message}"),
            )
            .with_recovery("Try again"),
        })
    }

    fn check(output: &Output, verb: &str, args: &[String]) -> DeskResult<()> {
        if output.code == 0 {
            return Ok(());
        }
        let message = error_message(&output.stderr);
        Err(DeskError::new(
            ErrorCode::CommandFailed,
            if message.is_empty() {
                format!("colima {verb} failed (exit {})", output.code)
            } else {
                message
            },
        )
        .with_recovery(format!(
            "Run {} in a terminal for the full output",
            hint_command(args, verb)
        )))
    }

    /// A start, stop or delete: Colima's progress lines (as printed, with their `context=`) go to `progress`; failure lines come back as the
    /// error instead.
    async fn control(
        &self,
        args: Vec<String>,
        verb: &str,
        progress: Option<&Sender<String>>,
    ) -> DeskResult<()> {
        let sink: Option<runner::LineSink> = progress.cloned().map(|tx| {
            Arc::new(move |line: String| {
                if !is_failure_line(&line) && log_message(&line).is_some() {
                    let _ = tx.send_blocking(line);
                }
            }) as runner::LineSink
        });
        let output = self.run(&args, self.timeouts.operation, sink).await?;
        Self::check(&output, verb, &args)
    }

    fn profile<'a>(&self, target: &'a TargetId) -> DeskResult<&'a str> {
        target
            .as_str()
            .strip_prefix("colima/")
            .filter(|p| !p.is_empty())
            .ok_or_else(|| DeskError::target_not_found(target))
    }

    /// Fills the Docker socket of a running machine from its profile folder when the list does not carry it, and VM type, mount type and
    /// Kubernetes from the profile's colima.yaml.
    fn enrich(&self, mut machine: Machine) -> Machine {
        if machine.docker_socket.is_none() && machine.status == MachineStatus::Running {
            let socket = state_folder(&self.env)
                .join(&machine.name)
                .join("docker.sock");
            if socket.exists() {
                machine.docker_socket = Some(socket.to_string_lossy().to_string());
            }
        }
        if let Ok(text) = std::fs::read_to_string(config_path(&machine.name, &self.env)) {
            let config = parse_config(&text, &machine.name);
            machine.vm_type = config.vm_type;
            machine.mount_type = config.mount_type;
            machine.kubernetes = config.kubernetes;
        }
        machine
    }

    async fn list_machines(&self) -> DeskResult<Vec<Machine>> {
        let args = vec!["list".to_string(), "--json".to_string()];
        let output = self.run(&args, self.timeouts.query, None).await?;
        Self::check(&output, "list", &args)?;
        Ok(parse_list(&output.stdout)?
            .into_iter()
            .map(|m| self.enrich(m))
            .collect())
    }

    fn valid_name(name: &str) -> DeskResult<()> {
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            // `colima` and `colima-<x>` already mean other machines to Colima (the default one and `<x>`).
            if name == "colima" || name.starts_with("colima-") {
                return Err(DeskError::invalid_input(
                    "\"colima\" and names starting with \"colima-\" mean other machines to Colima",
                )
                .with_recovery("Choose another name"));
            }
            Ok(())
        } else {
            Err(DeskError::invalid_input(
                "A machine name has letters, digits, - and _ only",
            ))
        }
    }

    /// Colima on Linux has QEMU only; on macOS every VM type Colima knows is fine (Colima itself checks the rest).
    fn linux_vm_type(config: &MachineConfig) -> DeskResult<()> {
        if std::env::consts::OS != "linux" || config.vm_type == VmType::Qemu {
            return Ok(());
        }
        Err(
            DeskError::invalid_input("Colima on Linux runs machines with QEMU only")
                .with_recovery("Choose QEMU as the VM type"),
        )
    }

    // MARK: Calls with more than the trait carries

    /// Starts a machine. `activate` makes it the current Docker context (the trait's `start` never switches the context). Colima's progress
    /// lines go to `progress` as printed; read them with [`progress`].
    pub async fn start_with_progress(
        &self,
        target: &TargetId,
        activate: bool,
        progress: Option<&Sender<String>>,
    ) -> DeskResult<()> {
        let name = self.profile(target)?;
        self.control(start_plain(name, activate), "start", progress)
            .await
    }

    pub async fn stop_with_progress(
        &self,
        target: &TargetId,
        force: bool,
        progress: Option<&Sender<String>>,
    ) -> DeskResult<()> {
        let name = self.profile(target)?;
        self.control(stop_args(name, force), "stop", progress).await
    }

    /// Not `colima restart` (it has no `--activate` flag and would switch the context): a stop, then a start from the saved config.
    pub async fn restart_with_progress(
        &self,
        target: &TargetId,
        activate: bool,
        progress: Option<&Sender<String>>,
    ) -> DeskResult<()> {
        let name = self.profile(target)?;
        self.control(stop_args(name, false), "restart", progress)
            .await?;
        self.control(start_plain(name, activate), "restart", progress)
            .await
    }

    pub async fn delete_with_progress(
        &self,
        target: &TargetId,
        with_data: bool,
        progress: Option<&Sender<String>>,
    ) -> DeskResult<()> {
        let name = self.profile(target)?;
        let mut args = vec![
            "delete".to_string(),
            "--profile".into(),
            name.into(),
            "--force".into(),
        ];
        if with_data {
            args.push("--data".into());
        }
        self.control(args, "delete", progress).await
    }

    /// Creates and starts a machine (refused when the name or the VM type is not allowed, or the machine exists); Colima's lines go to
    /// `progress`.
    pub async fn create_with_progress(
        &self,
        config: MachineConfig,
        progress: Option<&Sender<String>>,
    ) -> DeskResult<TargetId> {
        Self::valid_name(&config.name)?;
        Self::linux_vm_type(&config)?;
        if self
            .list_machines()
            .await?
            .iter()
            .any(|m| m.name == config.name)
        {
            return Err(DeskError::new(
                ErrorCode::MachineExists,
                format!("A machine named {} exists", config.name),
            )
            .with_recovery("Choose another name"));
        }
        self.start_config(&config, progress).await?;
        Ok(TargetId::colima(&config.name))
    }

    /// Saves a machine's config by starting it again from every field (refused when the machine is not there); Colima's lines go to
    /// `progress`.
    pub async fn edit_with_progress(
        &self,
        config: MachineConfig,
        progress: Option<&Sender<String>>,
    ) -> DeskResult<()> {
        Self::valid_name(&config.name)?;
        Self::linux_vm_type(&config)?;
        if !self
            .list_machines()
            .await?
            .iter()
            .any(|m| m.name == config.name)
        {
            return Err(DeskError::machine_not_found(&config.name));
        }
        self.start_config(&config, progress).await
    }

    /// Create or edit: a running machine is stopped first, then started with every field as a flag.
    pub async fn start_config(
        &self,
        config: &MachineConfig,
        progress: Option<&Sender<String>>,
    ) -> DeskResult<()> {
        Self::valid_name(&config.name)?;
        Self::linux_vm_type(config)?;
        let mut current = None;
        if let Some(existing) = self
            .list_machines()
            .await?
            .into_iter()
            .find(|m| m.name == config.name)
        {
            let present = self.config(&TargetId::colima(&config.name)).await?;
            if let Some(refusal) = fixed_field_change(&present, config) {
                return Err(refusal);
            }
            current = Some(present);
            if existing.status == MachineStatus::Running {
                self.control(stop_args(&config.name, false), "stop", progress)
                    .await?;
            }
        }
        let args = start_arguments(config, current.as_ref());
        self.control(args, "start", progress).await
    }
}

fn start_plain(name: &str, activate: bool) -> Vec<String> {
    // --activate=false: starting a machine never switches the person's Docker or kube context, unless it is the machine the person chose
    // for docker commands. --save-config=false: it also must not write `autoActivate` into the person's colima.yaml.
    vec![
        "start".into(),
        "--profile".into(),
        name.into(),
        format!("--activate={activate}"),
        "--save-config=false".into(),
    ]
}

fn stop_args(name: &str, force: bool) -> Vec<String> {
    let mut args = vec!["stop".to_string(), "--profile".into(), name.into()];
    if force {
        args.push("--force".into());
    }
    args
}

/// The command to run by hand, with the machine's `--profile` (a bare `colima start` would act on `default` and switch the Docker context).
/// A plain start names the profile and `--activate=false`; a create or edit names every flag, so running it makes the machine with the
/// settings chosen in the sheet, not Colima's defaults.
pub(crate) fn hint_command(args: &[String], verb: &str) -> String {
    let Some(command) = args.first() else {
        return format!("colima {verb}");
    };
    let plain = ["--activate=false", "--save-config=false"];
    if command == "start"
        && args[1..]
            .iter()
            .any(|a| a.starts_with('-') && a != "--profile" && !plain.contains(&a.as_str()))
    {
        let mut parts = vec!["colima".to_string()];
        parts.extend(args.iter().filter(|a| *a != "--save-config=false").cloned());
        return parts
            .iter()
            .map(|p| shell_quoted(p))
            .collect::<Vec<_>>()
            .join(" ");
    }
    let mut parts = vec!["colima".to_string(), command.clone()];
    if let Some(flag) = args.iter().position(|a| a == "--profile") {
        if let Some(name) = args.get(flag + 1) {
            parts.push("--profile".into());
            parts.push(name.clone());
        }
    }
    if command == "start" {
        parts.push("--activate=false".into());
    }
    parts.join(" ")
}

fn shell_quoted(word: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "-_=./:,@%+".contains(c);
    if !word.is_empty() && word.chars().all(safe) {
        word.to_string()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

#[async_trait]
impl Machines for ColimaMachines {
    async fn list(&self) -> DeskResult<Vec<Machine>> {
        self.list_machines().await
    }

    async fn details(&self, target: &TargetId) -> DeskResult<Machine> {
        let name = self.profile(target)?;
        let listed = self
            .list_machines()
            .await?
            .into_iter()
            .find(|m| m.name == name);
        let args: Vec<String> = ["status", "--profile", name, "--json"]
            .map(String::from)
            .to_vec();
        let output = self.run(&args, self.timeouts.query, None).await?;
        if output.code != 0 && parse::is_not_running(&output.stderr) {
            let mut stopped = listed.ok_or_else(|| DeskError::machine_not_found(name))?;
            if stopped.status == MachineStatus::Running {
                stopped.status = MachineStatus::Stopped;
            }
            return Ok(stopped);
        }
        Self::check(&output, "status", &[])?;
        parse_status(&output.stdout, name, listed)
    }

    async fn config(&self, target: &TargetId) -> DeskResult<MachineConfig> {
        let name = self.profile(target)?;
        match std::fs::read_to_string(config_path(name, &self.env)) {
            Ok(text) => Ok(parse_config(&text, name)),
            Err(_) => {
                if !self.list_machines().await?.iter().any(|m| m.name == name) {
                    return Err(DeskError::machine_not_found(name));
                }
                Err(DeskError::new(
                    ErrorCode::CommandFailed,
                    format!("The configuration of machine {name} was not found"),
                )
                .with_recovery("Start the machine once from a terminal, then try again"))
            }
        }
    }

    async fn start(&self, target: &TargetId) -> DeskResult<()> {
        self.start_with_progress(target, false, None).await
    }

    async fn stop(&self, target: &TargetId) -> DeskResult<()> {
        self.stop_with_progress(target, false, None).await
    }

    async fn force_stop(&self, target: &TargetId) -> DeskResult<()> {
        self.stop_with_progress(target, true, None).await
    }

    async fn restart(&self, target: &TargetId) -> DeskResult<()> {
        self.restart_with_progress(target, false, None).await
    }

    async fn create(&self, config: MachineConfig) -> DeskResult<TargetId> {
        self.create_with_progress(config, None).await
    }

    async fn edit(&self, config: MachineConfig) -> DeskResult<()> {
        self.edit_with_progress(config, None).await
    }

    async fn delete(&self, target: &TargetId, with_data: bool) -> DeskResult<()> {
        self.delete_with_progress(target, with_data, None).await
    }

    async fn usage(&self, target: &TargetId) -> DeskResult<VmUsage> {
        let name = self.profile(target)?;
        let args: Vec<String> = ["ssh", "--profile", name, "--", "sh", "-c"]
            .map(String::from)
            .to_vec();
        let args = [args, vec![usage_script()]].concat();
        let output = self.run(&args, self.timeouts.probe, None).await?;
        if output.code != 0 && parse::is_not_running(&output.stderr) {
            return Err(DeskError::machine_not_running(name));
        }
        Self::check(&output, "ssh", &[])?;
        parse_usage(&output.stdout)
    }

    async fn version(&self) -> DeskResult<String> {
        let args = vec!["version".to_string()];
        let output = self.run(&args, self.timeouts.query, None).await?;
        Self::check(&output, "version", &[])?;
        parse_version(&output.stdout).ok_or_else(|| {
            DeskError::new(
                ErrorCode::CommandFailed,
                "Colima printed an unknown version",
            )
            .with_recovery("Update Colima and try again")
        })
    }

    async fn logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>> {
        let name = self.profile(target)?;
        Ok(logs::read(name, &self.env))
    }

    async fn process(&self, target: &TargetId) -> DeskResult<MachineProcessSample> {
        let name = self.profile(target)?;
        process::sample_profile(name, &self.env)
    }

    fn runner(&self) -> Option<Arc<dyn MachineRunner>> {
        Some(Arc::new(ColimaRunner(self.clone())))
    }
}

/// [`ColimaMachines`] as a [`MachineRunner`]: the long calls with Colima's lines (`activate: false`: an action never switches the person's
/// Docker context; the app does that itself). A type of its own, so `start` and the rest are not two methods of one type.
pub struct ColimaRunner(ColimaMachines);

#[async_trait]
impl MachineRunner for ColimaRunner {
    async fn start(&self, target: &TargetId, progress: &Sender<String>) -> DeskResult<()> {
        self.0
            .start_with_progress(target, false, Some(progress))
            .await
    }

    async fn stop(
        &self,
        target: &TargetId,
        force: bool,
        progress: &Sender<String>,
    ) -> DeskResult<()> {
        self.0
            .stop_with_progress(target, force, Some(progress))
            .await
    }

    async fn restart(&self, target: &TargetId, progress: &Sender<String>) -> DeskResult<()> {
        self.0
            .restart_with_progress(target, false, Some(progress))
            .await
    }

    async fn delete(
        &self,
        target: &TargetId,
        with_data: bool,
        progress: &Sender<String>,
    ) -> DeskResult<()> {
        self.0
            .delete_with_progress(target, with_data, Some(progress))
            .await
    }

    async fn create(
        &self,
        config: MachineConfig,
        progress: &Sender<String>,
    ) -> DeskResult<TargetId> {
        self.0.create_with_progress(config, Some(progress)).await
    }

    async fn edit(&self, config: MachineConfig, progress: &Sender<String>) -> DeskResult<()> {
        self.0.edit_with_progress(config, Some(progress)).await
    }
}
