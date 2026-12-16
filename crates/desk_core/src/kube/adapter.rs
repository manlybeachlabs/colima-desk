//! `Kube`, and the kube parts of `Logs` and `Exec`, over `kubectl [--kubeconfig <file>] --context <context>`.

use crate::kube::errors::{self, classify, kubectl_missing};
use crate::kube::parse;
use crate::kube::parse_more;
use crate::kube::proc::{self, Exit, Spawn};
use crate::kube::pty::PtySession;
use crate::kube::target::KubeTarget;
use async_channel::bounded;
use async_trait::async_trait;
use desk_model::clients::{EventStream, Exec, Kube, Logs, TerminalSession};
use desk_model::{
    yaml_resource, DeskError, DeskResult, ErrorCode, ExecOutput, KubeConfigMap, KubeEvent,
    KubeIngress, KubeNode, KubeObjectKind, KubeSecret, KubeService, LogOptions, LogStream,
    NodeMetrics, Pod, PodDetail, PodMetrics, PortForward, TargetId, TerminalSize, Workload,
    WorkloadKind,
};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How the adapter finds and starts kubectl.
#[derive(Debug, Clone)]
pub struct KubeConfig {
    /// A kubectl to use; none finds one on the PATH.
    pub kubectl: Option<PathBuf>,
    /// The whole environment kubectl gets (nothing else is inherited). `HOME`, `KUBECONFIG` and `PATH` matter.
    pub env: BTreeMap<String, String>,
    /// Add the PATH of the login shell and the usual tool folders (for auth plugins when a launcher started the app).
    pub login_shell_path: bool,
    /// The `colima` to fall back on: with no kubectl on the Mac, a Colima machine's cluster is read through
    /// `colima ssh --profile <profile> -- sudo k3s kubectl` (kube-engine S14). Port forwards still need the Mac's kubectl (S15).
    pub colima: Option<PathBuf>,
    /// kubectl reads and deletes must end within this (the API server may hang for ever otherwise).
    pub call_timeout: Duration,
    /// A port forward must say "Forwarding from" within this.
    pub ready_timeout: Duration,
}

impl KubeConfig {
    /// The live app: the process environment, kubectl and the plugins found as a login shell would.
    pub fn from_process() -> Self {
        Self {
            kubectl: None,
            colima: None,
            env: std::env::vars().collect(),
            login_shell_path: true,
            call_timeout: Duration::from_secs(30),
            ready_timeout: Duration::from_secs(15),
        }
    }

    /// Tests and fake runs: this kubectl, this environment, no look at the real PATH or the login shell.
    pub fn pinned(kubectl: PathBuf, env: BTreeMap<String, String>) -> Self {
        Self {
            kubectl: Some(kubectl),
            colima: None,
            env,
            login_shell_path: false,
            call_timeout: Duration::from_secs(30),
            ready_timeout: Duration::from_secs(15),
        }
    }
}

struct Forward {
    info: PortForward,
    running: Arc<proc::Running>,
    ready: Arc<AtomicBool>,
}

#[derive(Default)]
struct ForwardTable {
    live: Mutex<HashMap<String, Forward>>,
    /// Why a forward that was up ended by itself, until someone stops it.
    failures: Mutex<HashMap<String, String>>,
}

enum Ready {
    Up,
    Ended { said: String, timed_out: bool },
}

struct Inner {
    config: KubeConfig,
    forwards: Arc<ForwardTable>,
    next_id: AtomicU64,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Quitting the app ends every forward.
        if let Ok(mut live) = self.forwards.live.lock() {
            for (_, forward) in live.drain() {
                forward.running.kill();
            }
        }
    }
}

/// The Kubernetes client. Clone it freely; every clone shares the forwards.
#[derive(Clone)]
pub struct KubeAdapter {
    inner: Arc<Inner>,
}

impl KubeAdapter {
    pub fn new(config: KubeConfig) -> Self {
        Self {
            inner: Arc::new(Inner {
                config,
                forwards: Arc::new(ForwardTable::default()),
                next_id: AtomicU64::new(1),
            }),
        }
    }

    /// The pod logs side (`desk_model::clients::Logs`); container logs are the Docker adapter's.
    pub fn logs(&self) -> KubeLogs {
        KubeLogs {
            inner: self.inner.clone(),
        }
    }

    /// The pod terminal side (`desk_model::clients::Exec`).
    pub fn exec(&self) -> KubeExec {
        KubeExec {
            inner: self.inner.clone(),
        }
    }

    /// Why a forward that ended by itself ended (kubectl's last lines).
    pub async fn port_forward_failure(&self, id: &str) -> Option<String> {
        self.inner
            .forwards
            .failures
            .lock()
            .unwrap()
            .get(id)
            .cloned()
    }

    /// The line for `sh` that Open Shell in Terminal runs, and the environment it gets: `kubectl ... exec -it POD -n NS [-c C] -- sh -c
    /// '<bash or sh>'`, every word quoted for `sh` (a kubeconfig path or a pod name with a space stays one word).
    pub async fn shell_line(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
    ) -> DeskResult<(String, BTreeMap<String, String>)> {
        let kube = KubeTarget::from_id(target)?;
        let mut extra: Vec<String> = vec![
            "exec".into(),
            "-it".into(),
            pod.into(),
            "-n".into(),
            namespace.into(),
        ];
        if let Some(c) = container {
            extra.extend(["-c".into(), c.into()]);
        }
        extra.extend(["--".into(), "sh".into(), "-c".into(), SHELL_COMMAND.into()]);
        let spec = self.inner.prepare_with(&kube, extra, false).await?;
        let line = std::iter::once(spec.program.display().to_string())
            .chain(spec.args.iter().cloned())
            .map(|a| shell_quote(&a))
            .collect::<Vec<_>>()
            .join(" ");
        Ok((line, spec.env))
    }

    /// The program and arguments a call would run (for tests and logs of the app): resolves the target and the kubectl.
    pub async fn command_line(
        &self,
        target: &TargetId,
        args: &[&str],
    ) -> DeskResult<(PathBuf, Vec<String>)> {
        let kube = KubeTarget::from_id(target)?;
        let spec = self
            .inner
            .prepare(&kube, args.iter().map(|a| a.to_string()).collect())
            .await?;
        Ok((spec.program, spec.args))
    }
}

impl Inner {
    fn home(&self) -> Option<&str> {
        self.config.env.get("HOME").map(String::as_str)
    }

    /// The PATH kubectl gets: ours, and with `login_shell_path` the login shell's and the usual tool folders.
    async fn path(&self) -> String {
        let process = self.config.env.get("PATH").cloned().unwrap_or_default();
        if !self.config.login_shell_path {
            return process;
        }
        let login = match proc::login_shell_path_cached() {
            Some(login) => login,
            None => {
                let shell = self.config.env.get("SHELL").cloned();
                let (tx, rx) = bounded(1);
                std::thread::spawn(move || {
                    let _ = tx.send_blocking(proc::login_shell_path(shell.as_deref()));
                });
                rx.recv().await.unwrap_or_default()
            }
        };
        proc::merge_path(&process, &login, self.home())
    }

    /// The program for a call: kubectl, or (kubectl missing, a Colima machine's cluster, `colima` known) the machine's own k3s kubectl
    /// through `colima ssh`; that one reads the machine's kubeconfig, so the context and file arguments are not passed.
    async fn prepare(&self, target: &KubeTarget, extra: Vec<String>) -> DeskResult<Spawn> {
        self.prepare_with(target, extra, true).await
    }

    /// Like `prepare`; `fallback: false` is for a call that must run on the Mac (a port forward).
    async fn prepare_with(
        &self,
        target: &KubeTarget,
        extra: Vec<String>,
        fallback: bool,
    ) -> DeskResult<Spawn> {
        let path = self.path().await;
        let kubectl = match &self.config.kubectl {
            Some(pinned) => Some(pinned.clone()),
            None => proc::find_in_path("kubectl", &path),
        };
        let mut env = self.config.env.clone();
        env.insert("PATH".into(), path);
        let Some(kubectl) = kubectl else {
            if let (true, Some(colima), Some(profile)) =
                (fallback, &self.config.colima, &target.colima_profile)
            {
                let mut args: Vec<String> =
                    ["ssh", "--profile", profile, "--", "sudo", "k3s", "kubectl"]
                        .map(String::from)
                        .to_vec();
                args.extend(extra);
                return Ok(Spawn::new(colima.clone(), args, env));
            }
            return Err(kubectl_missing());
        };
        let mut args = target.base_args(self.home());
        args.extend(extra);
        Ok(Spawn::new(kubectl, args, env))
    }

    fn spawn_error(error: std::io::Error) -> DeskError {
        if error.kind() == std::io::ErrorKind::NotFound {
            kubectl_missing()
        } else {
            DeskError::new(ErrorCode::CommandFailed, "Could not start kubectl")
                .with_recovery(error.to_string())
        }
    }

    /// Runs kubectl to its end; kills it and fails with `Timeout` when it takes longer than the call timeout.
    async fn execute(&self, target: &KubeTarget, args: &[&str]) -> DeskResult<String> {
        let mut all: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        all.push("--request-timeout=20s".into());
        let mut spec = self.prepare(target, all).await?;
        spec.deadline = Some(self.config.call_timeout);
        let output = proc::run(spec).await.map_err(Self::spawn_error)?;
        if output.exit.killed {
            return Err(
                DeskError::new(ErrorCode::Timeout, "kubectl did not answer in time")
                    .with_recovery("Check the cluster and the network, then try again"),
            );
        }
        if !output.exit.success() {
            let said = if output.stderr.trim().is_empty() {
                &output.stdout
            } else {
                &output.stderr
            };
            return Err(classify(said, target));
        }
        Ok(output.stdout)
    }

    fn scope(namespace: Option<&str>) -> Vec<&str> {
        match namespace {
            Some(ns) => vec!["-n", ns],
            None => vec!["--all-namespaces"],
        }
    }
}

#[async_trait]
impl Kube for KubeAdapter {
    async fn namespaces(&self, target: &TargetId) -> DeskResult<Vec<String>> {
        let kube = KubeTarget::from_id(target)?;
        parse::namespaces(
            &self
                .inner
                .execute(&kube, &["get", "namespaces", "-o", "json"])
                .await?,
        )
    }

    async fn pods(&self, target: &TargetId, namespace: Option<&str>) -> DeskResult<Vec<Pod>> {
        let kube = KubeTarget::from_id(target)?;
        let mut args = vec!["get", "pods"];
        args.extend(Inner::scope(namespace));
        args.extend(["-o", "json"]);
        parse::pods(&self.inner.execute(&kube, &args).await?)
    }

    async fn services(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeService>> {
        let kube = KubeTarget::from_id(target)?;
        let mut args = vec!["get", "services"];
        args.extend(Inner::scope(namespace));
        args.extend(["-o", "json"]);
        parse::services(&self.inner.execute(&kube, &args).await?)
    }

    async fn delete(
        &self,
        target: &TargetId,
        kind: KubeObjectKind,
        namespace: &str,
        name: &str,
    ) -> DeskResult<()> {
        let kube = KubeTarget::from_id(target)?;
        let word = match kind {
            KubeObjectKind::Pod => "pod",
            KubeObjectKind::Service => "service",
        };
        match self
            .inner
            .execute(&kube, &["delete", word, name, "-n", namespace])
            .await
        {
            Ok(_) => Ok(()),
            Err(e) if e.code == ErrorCode::CommandFailed && e.message.contains("(NotFound)") => {
                Err(errors::not_found(word, name, namespace))
            }
            Err(e) => Err(e),
        }
    }

    async fn port_forward(
        &self,
        target: &TargetId,
        namespace: &str,
        service: &str,
        remote_port: u16,
        local_port: Option<u16>,
    ) -> DeskResult<PortForward> {
        let kube = KubeTarget::from_id(target)?;
        let local = match local_port {
            Some(port) => port,
            None => proc::free_local_port()
                .map_err(|_| DeskError::new(ErrorCode::CommandFailed, "No free local port"))?,
        };
        // `pod/NAME` forwards to a pod; a bare name is a service.
        let what = if service.contains('/') {
            service.to_string()
        } else {
            format!("service/{service}")
        };
        let mut spec = self
            .inner
            .prepare_with(
                &kube,
                vec![
                    "port-forward".into(),
                    "-n".into(),
                    namespace.into(),
                    what,
                    format!("{local}:{remote_port}"),
                ],
                false,
            )
            .await?;
        let ready = Arc::new(AtomicBool::new(false));
        let timed_out = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        let limit = self.inner.config.ready_timeout;
        {
            let (ready, timed_out) = (ready.clone(), timed_out.clone());
            spec.cancel = Some(Box::new(move || {
                let late = !ready.load(Ordering::SeqCst) && started.elapsed() > limit;
                if late {
                    timed_out.store(true, Ordering::SeqCst);
                }
                late
            }));
        }
        let running = Arc::new(proc::spawn(spec).map_err(Inner::spawn_error)?);
        let id = format!("fwd-{}", self.inner.next_id.fetch_add(1, Ordering::SeqCst));
        let info = PortForward {
            id: id.clone(),
            target: target.clone(),
            namespace: namespace.to_string(),
            service: service.to_string(),
            local_port: local,
            remote_port,
        };
        let table = self.inner.forwards.clone();
        table.live.lock().unwrap().insert(
            id.clone(),
            Forward {
                info: info.clone(),
                running: running.clone(),
                ready: ready.clone(),
            },
        );
        let (ready_tx, ready_rx) = bounded::<Ready>(1);
        // One reader owns the output for the whole life of the forward: it reports "Forwarding from" (ready), keeps the pipe drained
        // (kubectl prints a line per connection) and notices the end of kubectl.
        {
            let (id, running, table) = (id.clone(), running.clone(), table.clone());
            std::thread::spawn(move || {
                let mut last: VecDeque<String> = VecDeque::new();
                while let Ok(line) = running.lines.recv_blocking() {
                    if !ready.load(Ordering::SeqCst) && line.text.contains("Forwarding from") {
                        ready.store(true, Ordering::SeqCst);
                        let _ = ready_tx.try_send(Ready::Up);
                    }
                    last.push_back(line.text);
                    if last.len() > 10 {
                        last.pop_front();
                    }
                }
                let exit: Exit = running.wait_blocking();
                let said = last
                    .iter()
                    .filter(|l| {
                        !l.starts_with("Forwarding from") && !l.starts_with("Handling connection")
                    })
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n");
                let said = if said.is_empty() {
                    format!(
                        "kubectl port-forward ended (status {})",
                        exit.code.unwrap_or(-1)
                    )
                } else {
                    said
                };
                let was_up = ready.load(Ordering::SeqCst);
                if !was_up {
                    let _ = ready_tx.try_send(Ready::Ended {
                        said: said.clone(),
                        timed_out: timed_out.load(Ordering::SeqCst),
                    });
                }
                // Dropped from the table unless it was stopped on purpose (stop removes it first).
                if table.live.lock().unwrap().remove(&id).is_some() && was_up {
                    table.failures.lock().unwrap().insert(id, said);
                }
            });
        }
        match ready_rx.recv().await {
            Ok(Ready::Up) => {
                if self.inner.forwards.live.lock().unwrap().contains_key(&id) {
                    Ok(info)
                } else {
                    // kubectl died between "Forwarding from" and here.
                    let said = self
                        .inner
                        .forwards
                        .failures
                        .lock()
                        .unwrap()
                        .remove(&id)
                        .unwrap_or_default();
                    Err(classify(&said, &kube))
                }
            }
            Ok(Ready::Ended { said, timed_out }) => {
                running.kill();
                if timed_out {
                    Err(DeskError::new(
                        ErrorCode::Timeout,
                        "kubectl did not start forwarding in time",
                    )
                    .with_recovery("Check the cluster and the network, then try again"))
                } else {
                    Err(classify(&said, &kube))
                }
            }
            Err(_) => Err(DeskError::new(
                ErrorCode::CommandFailed,
                "kubectl port-forward ended",
            )),
        }
    }

    async fn stop_port_forward(&self, id: &str) -> DeskResult<()> {
        let table = &self.inner.forwards;
        if table.failures.lock().unwrap().remove(id).is_some() {
            return Ok(()); // it ended by itself already
        }
        let entry = table.live.lock().unwrap().remove(id);
        match entry {
            Some(forward) => {
                forward.running.kill();
                let _ = forward.running.wait().await;
                Ok(())
            }
            None => Err(DeskError::invalid_input("No port forward with that id")),
        }
    }

    async fn port_forwards(&self) -> DeskResult<Vec<PortForward>> {
        let live = self.inner.forwards.live.lock().unwrap();
        let mut list: Vec<PortForward> = live
            .values()
            .filter(|f| f.ready.load(Ordering::SeqCst))
            .map(|f| f.info.clone())
            .collect();
        list.sort_by_key(|f| f.local_port);
        Ok(list)
    }

    async fn top(&self, target: &TargetId, namespace: &str, pod: &str) -> DeskResult<PodMetrics> {
        let kube = KubeTarget::from_id(target)?;
        match self
            .inner
            .execute(&kube, &["top", "pod", pod, "-n", namespace, "--no-headers"])
            .await
        {
            Ok(text) => Ok(parse::top(&text).unwrap_or(PodMetrics::NotYet)),
            Err(e) if e.code == ErrorCode::CommandFailed => parse::top_failure(&e.message).ok_or(e),
            Err(e) => Err(e),
        }
    }

    /// `kubectl --context <c> version`: the kubeconfig's exec plugin runs (and opens its browser page when it has to). The person needs
    /// time for that, so the deadline is [`SIGN_IN_TIMEOUT`], not the 30 s of a read (ia-S62). Dropping the future kills kubectl.
    async fn sign_in(&self, target: &TargetId) -> DeskResult<()> {
        let kube = KubeTarget::from_id(target)?;
        let args = vec![
            "version".to_string(),
            "-o".to_string(),
            "json".to_string(),
            format!("--request-timeout={}s", SIGN_IN_TIMEOUT.as_secs()),
        ];
        let mut spec = self.inner.prepare(&kube, args).await?;
        spec.deadline = Some(SIGN_IN_TIMEOUT);
        let output = proc::run(spec).await.map_err(Inner::spawn_error)?;
        if output.exit.killed {
            return Err(DeskError::new(
                ErrorCode::Timeout,
                "The sign-in did not finish in three minutes",
            )
            .with_recovery("Sign in again and finish it in the browser"));
        }
        if !output.exit.success() {
            let said = if output.stderr.trim().is_empty() {
                &output.stdout
            } else {
                &output.stderr
            };
            return Err(classify(said, &kube));
        }
        Ok(())
    }

    async fn workloads(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<Workload>> {
        let kube = KubeTarget::from_id(target)?;
        let mut args = vec!["get", kind.resource()];
        args.extend(Inner::scope(namespace));
        args.extend(["--chunk-size=500", "-o", "json"]);
        parse_more::workloads(&self.inner.execute(&kube, &args).await?, kind)
    }

    async fn nodes(&self, target: &TargetId) -> DeskResult<Vec<KubeNode>> {
        let kube = KubeTarget::from_id(target)?;
        parse_more::nodes(
            &self
                .inner
                .execute(&kube, &["get", "nodes", "-o", "json"])
                .await?,
        )
    }

    async fn node_metrics(&self, target: &TargetId) -> DeskResult<Option<Vec<NodeMetrics>>> {
        let kube = KubeTarget::from_id(target)?;
        match self
            .inner
            .execute(&kube, &["top", "nodes", "--no-headers"])
            .await
        {
            Ok(text) => Ok(Some(parse_more::top_nodes(&text))),
            Err(e) if e.code == ErrorCode::CommandFailed => match parse::top_failure(&e.message) {
                Some(_) => Ok(None),
                None => Err(e),
            },
            Err(e) => Err(e),
        }
    }

    async fn events(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
        object: Option<(&str, &str)>,
    ) -> DeskResult<Vec<KubeEvent>> {
        let kube = KubeTarget::from_id(target)?;
        let mut args: Vec<String> = vec!["get".into(), "events".into()];
        args.extend(Inner::scope(namespace).into_iter().map(String::from));
        if let Some((kind, name)) = object {
            args.push(format!(
                "--field-selector=involvedObject.kind={kind},involvedObject.name={name}"
            ));
        }
        args.extend(["--chunk-size=500".into(), "-o".into(), "json".into()]);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        parse_more::events(&self.inner.execute(&kube, &refs).await?)
    }

    async fn config_maps(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeConfigMap>> {
        let kube = KubeTarget::from_id(target)?;
        let mut args = vec!["get", "configmaps"];
        args.extend(Inner::scope(namespace));
        args.extend(["--chunk-size=500", "-o", "json"]);
        parse_more::config_maps(&self.inner.execute(&kube, &args).await?)
    }

    async fn secrets(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeSecret>> {
        let kube = KubeTarget::from_id(target)?;
        let mut args = vec!["get", "secrets"];
        args.extend(Inner::scope(namespace));
        args.extend(["--chunk-size=500", "-o", "json"]);
        parse_more::secrets(&self.inner.execute(&kube, &args).await?)
    }

    async fn secret_value(
        &self,
        target: &TargetId,
        namespace: &str,
        name: &str,
        key: &str,
    ) -> DeskResult<String> {
        let kube = KubeTarget::from_id(target)?;
        // A key with dots (`tls.crt`) is escaped in the JSONPath.
        let path = format!("jsonpath={{.data.{}}}", key.replace('.', "\\."));
        let raw = self
            .inner
            .execute(
                &kube,
                &["get", "secret", name, "-n", namespace, "-o", &path],
            )
            .await?;
        parse_more::base64_text(raw.trim()).ok_or_else(|| {
            DeskError::new(ErrorCode::CommandFailed, "The secret's value is not base64")
        })
    }

    async fn ingresses(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeIngress>> {
        let kube = KubeTarget::from_id(target)?;
        let mut args = vec!["get", "ingresses"];
        args.extend(Inner::scope(namespace));
        args.extend(["-o", "json"]);
        parse_more::ingresses(&self.inner.execute(&kube, &args).await?)
    }

    async fn pod_detail(
        &self,
        target: &TargetId,
        namespace: &str,
        name: &str,
    ) -> DeskResult<PodDetail> {
        let kube = KubeTarget::from_id(target)?;
        parse_more::pod_detail(
            &self
                .inner
                .execute(&kube, &["get", "pod", name, "-n", namespace, "-o", "json"])
                .await?,
        )
    }

    async fn yaml(
        &self,
        target: &TargetId,
        kind: &str,
        namespace: Option<&str>,
        name: &str,
    ) -> DeskResult<String> {
        let kube = KubeTarget::from_id(target)?;
        let mut args = vec!["get", yaml_resource(kind), name];
        if let Some(ns) = namespace {
            args.extend(["-n", ns]);
        }
        args.extend(["-o", "yaml"]);
        let text = self.inner.execute(&kube, &args).await?;
        // The managed fields are kubectl's bookkeeping, long and of no use to read.
        Ok(strip_managed_fields(&text))
    }

    async fn exec_command(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        command: &str,
    ) -> DeskResult<ExecOutput> {
        let kube = KubeTarget::from_id(target)?;
        let mut args: Vec<String> = vec!["exec".into(), pod.into(), "-n".into(), namespace.into()];
        if let Some(c) = container {
            args.extend(["-c".into(), c.into()]);
        }
        args.extend(["--".into(), "sh".into(), "-c".into(), command.into()]);
        let mut spec = self.inner.prepare(&kube, args).await?;
        spec.deadline = Some(EXEC_TIMEOUT);
        let output = proc::run(spec).await.map_err(Inner::spawn_error)?;
        if output.exit.killed {
            return Err(DeskError::new(
                ErrorCode::Timeout,
                "The command did not end within a minute",
            )
            .with_recovery("Open a shell in Terminal for a long command"));
        }
        let code = output.exit.code.unwrap_or(-1);
        // kubectl's own failure (no such pod or container, the cluster refused): plain words, not the command's output.
        let said = output.stderr.to_lowercase();
        if code != 0
            && output.stdout.is_empty()
            && (said.contains("error from server")
                || said.contains("unable to upgrade connection")
                || said.contains("does not have a host assigned")
                || said.contains("container not found")
                || said.contains("unable to connect"))
        {
            return Err(classify(&output.stderr, &kube));
        }
        // kubectl's own note on a pod of several containers is not the command's output.
        let stderr = output
            .stderr
            .lines()
            .filter(|l| !l.starts_with("Defaulted container"))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(ExecOutput {
            stdout: output.stdout,
            stderr,
            code,
        })
    }

    async fn open_shell_in_terminal(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
    ) -> DeskResult<String> {
        let (line, env) = self.shell_line(target, namespace, pod, container).await?;
        crate::install::open_in_terminal(&line, &env)?;
        Ok(line)
    }

    async fn scale(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: &str,
        name: &str,
        replicas: u32,
    ) -> DeskResult<()> {
        let kube = KubeTarget::from_id(target)?;
        let what = format!("{}/{name}", kind.resource());
        let count = format!("--replicas={replicas}");
        self.inner
            .execute(&kube, &["scale", &what, "-n", namespace, &count])
            .await
            .map(|_| ())
    }

    async fn rollout_restart(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: &str,
        name: &str,
    ) -> DeskResult<()> {
        let kube = KubeTarget::from_id(target)?;
        let what = format!("{}/{name}", kind.resource());
        self.inner
            .execute(&kube, &["rollout", "restart", &what, "-n", namespace])
            .await
            .map(|_| ())
    }

    async fn server_version(&self, target: &TargetId) -> DeskResult<String> {
        let kube = KubeTarget::from_id(target)?;
        let text = self
            .inner
            .execute(&kube, &["version", "-o", "json"])
            .await?;
        parse_more::server_version(&text)
            .ok_or_else(|| DeskError::new(ErrorCode::CommandFailed, "No server version"))
    }
}

/// A command in a container may run this long (`exec_command`); a longer one belongs in a terminal.
pub const EXEC_TIMEOUT: Duration = Duration::from_secs(60);

/// A word for `sh`: as is when it is plain, else in single quotes.
pub fn shell_quote(word: &str) -> String {
    if !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:,@%+".contains(c))
    {
        return word.to_string();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// `metadata.managedFields` out of kubectl's YAML (a block of lines indented deeper than its key).
pub fn strip_managed_fields(yaml: &str) -> String {
    let mut out = Vec::new();
    let mut skip: Option<usize> = None;
    for line in yaml.lines() {
        let indent = line.len() - line.trim_start().len();
        if let Some(depth) = skip {
            if line.trim().is_empty()
                || indent > depth
                || (indent == depth && line.trim_start().starts_with("- "))
            {
                continue;
            }
            skip = None;
        }
        if line.trim_start().starts_with("managedFields:") {
            skip = Some(indent);
            continue;
        }
        out.push(line);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// How long a sign-in may take: the browser page of an exec plugin waits for the person (ia-S62).
pub const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(180);

// ---- logs ----------------------------------------------------------------------------------------------------------------------

/// Pod logs over kubectl. Container logs of a Docker target are not its job.
#[derive(Clone)]
pub struct KubeLogs {
    inner: Arc<Inner>,
}

#[async_trait]
impl Logs for KubeLogs {
    async fn container(
        &self,
        target: &TargetId,
        _id: &str,
        _options: LogOptions,
    ) -> DeskResult<EventStream<desk_model::LogLine>> {
        Err(DeskError::unsupported("Container logs", target.as_str()))
    }

    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        tail: Option<u32>,
        previous: bool,
    ) -> DeskResult<EventStream<desk_model::LogLine>> {
        let kube = KubeTarget::from_id(target)?;
        // A previous container has ended: nothing to follow.
        let mut args: Vec<String> = vec![
            "logs".into(),
            if previous { "--previous" } else { "-f" }.into(),
            "--timestamps".into(),
            "-n".into(),
            namespace.into(),
        ];
        if let Some(tail) = tail {
            args.push(format!("--tail={tail}"));
        }
        args.push(pod.into());
        if let Some(container) = container {
            args.push("-c".into());
            args.push(container.into());
        }
        let mut spec = self.inner.prepare(&kube, args).await?;
        let (tx, rx) = bounded(1024);
        {
            // Dropping the receiver cancels the work: the watcher notices and kills kubectl.
            let closed = tx.clone();
            spec.cancel = Some(Box::new(move || closed.is_closed()));
        }
        let running = proc::spawn(spec).map_err(Inner::spawn_error)?;
        let (namespace, pod) = (namespace.to_string(), pod.to_string());
        std::thread::spawn(move || {
            let mut errors: Vec<String> = Vec::new();
            while let Ok(line) = running.lines.recv_blocking() {
                // kubectl's stderr is its own talk (errors, `Defaulted container ...`), not a line of the pod's log.
                if line.stderr {
                    errors.push(line.text);
                    continue;
                }
                if tx
                    .send_blocking(Ok(parse::log_line(&line.text, LogStream::Stdout)))
                    .is_err()
                {
                    running.kill();
                    return;
                }
            }
            let exit = running.wait_blocking();
            if !exit.success() && !exit.killed {
                let text = errors
                    .iter()
                    .filter(|l| !l.starts_with("Defaulted container"))
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n");
                let error = if text.contains("(NotFound)") {
                    errors::not_found("pod", &pod, &namespace)
                } else {
                    classify(&text, &kube)
                };
                let _ = tx.send_blocking(Err(error));
            }
        });
        Ok(rx)
    }
}

// ---- exec ----------------------------------------------------------------------------------------------------------------------

/// The shell of a pod: `kubectl exec -it`, in a pseudo terminal.
#[derive(Clone)]
pub struct KubeExec {
    inner: Arc<Inner>,
}

/// The shell command of a pod terminal: bash when the image has it, else sh.
pub const SHELL_COMMAND: &str = "command -v bash >/dev/null 2>&1 && exec bash || exec sh";

#[async_trait]
impl Exec for KubeExec {
    async fn container(
        &self,
        target: &TargetId,
        _id: &str,
        _command: &[String],
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        Err(DeskError::unsupported(
            "Container terminals",
            target.as_str(),
        ))
    }

    async fn machine(
        &self,
        target: &TargetId,
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        Err(DeskError::unsupported("Machine terminals", target.as_str()))
    }

    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        let kube = KubeTarget::from_id(target)?;
        let mut args: Vec<String> = vec![
            "exec".into(),
            "-it".into(),
            pod.into(),
            "-n".into(),
            namespace.into(),
        ];
        if let Some(container) = container {
            args.push("-c".into());
            args.push(container.into());
        }
        args.extend(["--".into(), "sh".into(), "-c".into(), SHELL_COMMAND.into()]);
        let spec = self.inner.prepare(&kube, args).await?;
        PtySession::start(&spec.program, &spec.args, &spec.env, size)
    }
}
