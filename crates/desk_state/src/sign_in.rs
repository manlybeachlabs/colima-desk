// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Signing in to a cluster whose sign-in expired (docs/spec-connections-ia.md ia-S61 to S64; cases CASE-IA-33, CASE-IA-34).
//!
//! A cluster whose test answered `kube-auth-expired` reads "Sign in needed". "Sign in" runs the kubeconfig's own sign-in
//! (`Kube::sign_in`: the live client runs `kubectl version` for the context and gives the plugin's browser page three minutes), then tests
//! the cluster again. While it runs the card says "Waiting for sign-in in your browser…" with Cancel. Overview holds one of these; the
//! Connection Manager keeps its own list of the rows that are signing in and uses [`sign_in_then_test`].

use crate::{Effect, Reduce, Reducer};
use desk_model::{Connection, DeskError, ErrorCode, Reachability, TargetId, TestReport};

pub const TITLE_PREFIX: &str = "Sign in to";
pub const LINE: &str = "Your sign-in to this cluster expired. Signing in again runs the sign-in of your kubeconfig, which may open your browser.";
pub const WAITING: &str = "Waiting for sign-in in your browser…";
pub const SIGN_IN: &str = "Sign in";
pub const SIGN_IN_AGAIN: &str = "Sign In Again";
pub const CANCEL: &str = "Cancel";

/// Where the sign-in stands.
#[derive(Debug, Clone, PartialEq)]
pub enum SignInPhase {
    /// The cluster says its sign-in expired: the card offers Sign in.
    Needed,
    /// The sign-in runs (the browser page is open, or kubectl waits for it).
    Waiting,
    /// It did not finish: the words of why, and Sign In Again.
    Failed(String),
    /// Signed in: the cluster answered.
    Done,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignInState {
    pub connection: Connection,
    pub phase: SignInPhase,
}

impl SignInState {
    pub fn new(connection: Connection) -> Self {
        Self {
            connection,
            phase: SignInPhase::Needed,
        }
    }

    pub fn target(&self) -> TargetId {
        self.connection.id()
    }

    /// "Sign in to gke-prod".
    pub fn title(&self) -> String {
        format!("{TITLE_PREFIX} {}", self.connection.name)
    }

    /// The line under the title: what to do, or what happened.
    pub fn line(&self) -> String {
        match &self.phase {
            SignInPhase::Needed | SignInPhase::Done => LINE.to_string(),
            SignInPhase::Waiting => WAITING.to_string(),
            SignInPhase::Failed(why) => format!("Sign-in did not finish: {why}"),
        }
    }

    pub fn waiting(&self) -> bool {
        self.phase == SignInPhase::Waiting
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SignInAction {
    StartTapped,
    CancelTapped,
    /// The sign-in and the test after it ended.
    Finished(Result<TestReport, DeskError>),
    Delegate(SignInDelegate),
}

#[derive(Debug, Clone, PartialEq)]
pub enum SignInDelegate {
    /// The cluster answers now: the owner shows it (and tells the window's head).
    SignedIn(TestReport),
}

#[derive(Hash, PartialEq, Eq, Debug)]
struct SignInRun;

/// Runs the sign-in of `connection`, then tests it: the answer is the test, or the error of the sign-in.
pub async fn sign_in_then_test(
    deps: &crate::Deps,
    connection: &Connection,
) -> Result<TestReport, DeskError> {
    deps.clients.kube.sign_in(&connection.id()).await?;
    deps.clients.connections.test(connection).await
}

/// Whether a test still says the sign-in expired.
pub fn still_expired(report: &TestReport) -> bool {
    matches!(&report.reachability, Reachability::Unreachable { error, .. } if error.code == ErrorCode::KubeAuthExpired)
}

pub fn reducer() -> impl Reducer<State = SignInState, Action = SignInAction> {
    Reduce::new(logic)
}

fn logic(state: &mut SignInState, action: SignInAction) -> Effect<SignInAction> {
    match action {
        SignInAction::StartTapped => {
            if state.waiting() {
                return Effect::none();
            }
            state.phase = SignInPhase::Waiting;
            let connection = state.connection.clone();
            Effect::run_with("sign in", move |deps, send| async move {
                send.send(SignInAction::Finished(
                    sign_in_then_test(&deps, &connection).await,
                ));
            })
            .cancellable(SignInRun, true)
        }
        SignInAction::CancelTapped => {
            if !state.waiting() {
                return Effect::none();
            }
            state.phase = SignInPhase::Needed;
            Effect::cancel(SignInRun)
        }
        SignInAction::Finished(result) => {
            if !state.waiting() {
                return Effect::none();
            }
            match result {
                Ok(report) if report.reachability.is_reachable() => {
                    state.phase = SignInPhase::Done;
                    Effect::send(SignInAction::Delegate(SignInDelegate::SignedIn(report)))
                }
                Ok(report) if still_expired(&report) => {
                    state.phase =
                        SignInPhase::Failed("the cluster still asks for a sign-in.".into());
                    Effect::none()
                }
                Ok(report) => {
                    let why = match &report.reachability {
                        Reachability::Unreachable { error, .. } => error.plain_text(),
                        _ => "the cluster did not answer yet.".into(),
                    };
                    state.phase = SignInPhase::Failed(why);
                    Effect::none()
                }
                Err(e) => {
                    state.phase = SignInPhase::Failed(e.plain_text());
                    Effect::none()
                }
            }
        }
        SignInAction::Delegate(_) => Effect::none(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deps, Exhaustivity, TcaStore};
    use std::time::Duration;

    fn world() -> desk_fakes::World {
        desk_fakes::World::load("remote-linux")
            .unwrap()
            .with_delay(Duration::ZERO)
    }

    fn gke(world: &desk_fakes::World) -> Connection {
        futures_lite::future::block_on(world.clients().connections.list())
            .unwrap()
            .into_iter()
            .find(|t| t.connection.name == "gke-prod")
            .unwrap()
            .connection
    }

    /// CASE-IA-33 (ia-S61 to S64): Sign in waits, then the cluster answers and the owner is told; the fake signs in with no browser.
    #[test]
    fn case_ia_33_sign_in_waits_then_the_cluster_answers() {
        let world = world();
        let conn = gke(&world);
        let mut store = TcaStore::with_reducer(
            SignInState::new(conn.clone()),
            reducer(),
            Deps::test().with_clients(world.clients()),
        );
        store.exhaustivity(Exhaustivity::Off);
        assert_eq!(store.state().title(), "Sign in to gke-prod");
        store.send(SignInAction::StartTapped, |s| {
            s.phase = SignInPhase::Waiting;
        });
        assert_eq!(store.state().line(), WAITING);
        store.receive_where(
            |a| matches!(a, SignInAction::Finished(Ok(_))),
            |s| s.phase = SignInPhase::Done,
        );
        store.receive_where(
            |a| matches!(a, SignInAction::Delegate(SignInDelegate::SignedIn(_))),
            |_| {},
        );
        // The cluster answers from now on.
        let report =
            futures_lite::future::block_on(world.clients().connections.test(&conn)).unwrap();
        assert!(report.reachability.is_reachable());
    }

    /// CASE-IA-34 (ia-S62, S63): Cancel goes back to "Sign in needed"; a sign-in that fails says why and offers it again; a press while
    /// waiting does nothing.
    #[test]
    fn case_ia_34_cancel_and_failure_of_the_sign_in() {
        let conn = gke(&world());
        let mut s = SignInState::new(conn.clone());
        let r = reducer();
        let _ = r.reduce(&mut s, SignInAction::StartTapped);
        assert!(s.waiting());
        let _ = r.reduce(&mut s, SignInAction::StartTapped);
        assert!(s.waiting());
        let _ = r.reduce(&mut s, SignInAction::CancelTapped);
        assert_eq!(s.phase, SignInPhase::Needed);
        // A late answer after Cancel changes nothing.
        let _ = r.reduce(
            &mut s,
            SignInAction::Finished(Err(DeskError::kube_auth_expired("gke-prod"))),
        );
        assert_eq!(s.phase, SignInPhase::Needed);
        let _ = r.reduce(&mut s, SignInAction::StartTapped);
        let _ = r.reduce(
            &mut s,
            SignInAction::Finished(Err(DeskError::new(
                ErrorCode::Timeout,
                "The sign-in did not finish in three minutes",
            ))),
        );
        assert!(matches!(&s.phase, SignInPhase::Failed(w) if w.contains("three minutes")));
        assert!(s.line().starts_with("Sign-in did not finish: "));
        // Still expired after the plugin ran.
        let _ = r.reduce(&mut s, SignInAction::StartTapped);
        let _ = r.reduce(
            &mut s,
            SignInAction::Finished(Ok(TestReport {
                reachability: Reachability::Unreachable {
                    error: DeskError::kube_auth_expired("gke-prod"),
                    since: Default::default(),
                },
                engine: None,
                kube_version: None,
                namespaces: vec![],
            })),
        );
        assert!(matches!(&s.phase, SignInPhase::Failed(w) if w.contains("still asks")));
    }
}
