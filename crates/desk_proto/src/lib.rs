//! `desk_proto`: the JSON-RPC protocol between the app and the deskd agent over SSH stdio, and a fake agent for tests.
//!
//! Spec: `docs/spec-agent.md`. The pieces:
//!
//! * [`frame`]: length-prefixed frames, the preamble, JSON and channel-data kinds;
//! * [`rpc`]: JSON-RPC 2.0 messages and the mapping of [`desk_model::DeskError`] to a JSON-RPC error;
//! * [`api`]: the methods' parameter and result types, the protocol version and the capabilities;
//! * [`server`]: the [`server::Agent`] trait (what an agent can do) and [`server::serve`] (the loop that speaks the protocol for one);
//! * [`client`]: [`client::Client`], the app's side: async calls and channels over any `Read` and `Write`;
//! * [`fake`]: [`fake::FakeAgent`], a canned agent for tests of the app and of the protocol;
//! * [`pipe`]: an in-memory byte pipe, so tests run a client against a server without a process or a socket.
//!
//! Executor-neutral: the calls are plain futures over `async_channel`; the byte streams are `std::io` read and write handles, each driven by
//! a thread of its own (an ssh child's pipes, a pair of [`pipe`]s).

pub mod api;
pub mod client;
pub mod fake;
pub mod frame;
pub mod pipe;
pub mod rpc;
pub mod server;

pub use api::*;
pub use client::{Client, ExecChannel};
pub use frame::{Frame, FrameDecoder};
pub use server::{serve, Agent, ServerInfo};
