//! The app's side of protocol 1: [`Client`] makes the calls and owns the channels of one agent session.
//!
//! `Client::start` takes the two ends of the byte stream (an ssh child's stdout and stdin, or a [`crate::pipe`]) and runs a reader thread and
//! a writer thread; every call is an async fn that waits on an `async_channel`, so any executor runs them. When the stream ends, every pending
//! call fails with "The connection to the agent closed" and every channel closes.

use crate::api::*;
use crate::frame::{write_frame, Frame, FrameDecoder, FrameReader};
use crate::rpc::*;
use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use desk_model::*;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

type Answer = DeskResult<Value>;

struct Sink {
    data: Box<dyn FnMut(Vec<u8>) + Send>,
    closed: Box<dyn FnOnce(ChannelClosed) + Send>,
}

#[derive(Default)]
struct State {
    closed: bool,
    pending: HashMap<i64, Sender<Answer>>,
    channels: HashMap<u32, Sink>,
}

struct Inner {
    out: Sender<Frame>,
    next_id: AtomicI64,
    next_channel: AtomicU32,
    state: Mutex<State>,
}

/// The error of every call on a session that ended.
pub fn connection_closed() -> DeskError {
    DeskError::new(
        ErrorCode::HostUnreachable,
        "The connection to the agent closed",
    )
    .with_recovery("Check the host, then try again")
}

/// One session with an agent.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
    /// The last clone to go ends the session: the writer thread ends and drops the stream's write end (the agent sees the end of its input).
    _session: Arc<EndSession>,
}

struct EndSession(Arc<Inner>);

impl Drop for EndSession {
    fn drop(&mut self) {
        self.0.out.close();
    }
}

impl Client {
    /// Starts the reader and writer threads. Call [`Client::hello`] next.
    pub fn start<R, W>(reader: R, writer: W) -> Client
    where
        R: Read + Send + 'static,
        W: Write + Send + 'static,
    {
        let (out, queue) = async_channel::unbounded::<Frame>();
        let inner = Arc::new(Inner {
            out,
            next_id: AtomicI64::new(1),
            next_channel: AtomicU32::new(1),
            state: Mutex::new(State::default()),
        });
        thread::spawn(move || {
            let mut writer = writer;
            while let Ok(frame) = queue.recv_blocking() {
                if write_frame(&mut writer, &frame).is_err() {
                    break;
                }
            }
        });
        let reading = inner.clone();
        thread::spawn(move || {
            let mut frames = FrameReader::new(reader, FrameDecoder::expecting_preamble());
            while let Ok(Some(frame)) = frames.read() {
                reading.receive(frame);
            }
            reading.fail_all();
        });
        Client {
            _session: Arc::new(EndSession(inner.clone())),
            inner,
        }
    }

    /// The first call: agrees a version and the capabilities.
    pub async fn hello(&self, client: PeerInfo) -> DeskResult<HelloResult> {
        self.hello_versions(client, vec![PROTOCOL_VERSION]).await
    }

    /// Hello for an app that speaks other versions (tests of a mismatch).
    pub async fn hello_versions(
        &self,
        client: PeerInfo,
        versions: Vec<u32>,
    ) -> DeskResult<HelloResult> {
        let params = HelloParams {
            client,
            versions,
            capabilities: Vec::new(),
        };
        self.call(method::HELLO, &params).await
    }

    pub async fn ping(&self) -> DeskResult<()> {
        let _: Value = self.call(method::PING, &json!({})).await?;
        Ok(())
    }

    /// Any request, with the raw result (for a method this crate has no wrapper for).
    pub async fn request(&self, method: &str, params: Value) -> DeskResult<Value> {
        self.call(method, &params).await
    }

    pub async fn snapshot(&self, params: SnapshotParams) -> DeskResult<Snapshot> {
        self.call(method::SNAPSHOT, &params).await
    }

    pub async fn events(&self) -> DeskResult<Subscription<AgentEvent>> {
        self.open_stream(method::EVENTS_SUBSCRIBE, |channel| {
            json!(EventsParams { channel })
        })
        .await
    }

    pub async fn logs(
        &self,
        source: Source,
        options: LogOptions,
        previous: bool,
    ) -> DeskResult<Subscription<LogLine>> {
        self.open_stream(method::LOGS_OPEN, |channel| {
            json!(LogsParams {
                channel,
                source,
                options,
                previous
            })
        })
        .await
    }

    pub async fn exec(
        &self,
        source: Source,
        command: Vec<String>,
        size: TerminalSize,
    ) -> DeskResult<ExecChannel> {
        let channel = self.inner.next_channel.fetch_add(1, Ordering::SeqCst);
        let (output_tx, output) = async_channel::unbounded::<Vec<u8>>();
        let exit = Arc::new(Mutex::new(None));
        let exit_set = exit.clone();
        let closing = output_tx.clone();
        self.inner.register(
            channel,
            Sink {
                data: Box::new(move |bytes| {
                    let _ = output_tx.try_send(bytes);
                }),
                closed: Box::new(move |closed| {
                    *exit_set.lock().unwrap() = closed.exit_code;
                    closing.close();
                }),
            },
        )?;
        let params = ExecParams {
            channel,
            source,
            command,
            size,
        };
        match self.call::<_, Value>(method::EXEC_OPEN, &params).await {
            Ok(_) => Ok(ExecChannel {
                client: self.clone(),
                channel,
                output,
                exit,
            }),
            Err(e) => {
                self.inner.unregister(channel);
                Err(e)
            }
        }
    }

    pub async fn list_files(&self, id: &str, path: &str) -> DeskResult<FileListing> {
        self.call(
            method::FILES_LIST,
            &ListFilesParams {
                id: id.into(),
                path: path.into(),
            },
        )
        .await
    }

    /// The first `max_bytes` of a file, assembled from the channel's data frames.
    pub async fn read_file(&self, id: &str, path: &str, max_bytes: usize) -> DeskResult<Vec<u8>> {
        let channel = self.inner.next_channel.fetch_add(1, Ordering::SeqCst);
        let collected = Arc::new(Mutex::new(Vec::new()));
        let (done_tx, done) = async_channel::bounded::<Option<DeskError>>(1);
        let sink = collected.clone();
        self.inner.register(
            channel,
            Sink {
                data: Box::new(move |bytes| sink.lock().unwrap().extend_from_slice(&bytes)),
                closed: Box::new(move |closed| {
                    let _ = done_tx.try_send(closed.error);
                }),
            },
        )?;
        let params = ReadFileParams {
            channel,
            id: id.into(),
            path: path.into(),
            max_bytes,
        };
        if let Err(e) = self.call::<_, Value>(method::FILES_READ, &params).await {
            self.inner.unregister(channel);
            return Err(e);
        }
        match done.recv().await {
            Ok(None) => Ok(std::mem::take(&mut *collected.lock().unwrap())),
            Ok(Some(e)) => Err(e),
            Err(_) => Err(connection_closed()),
        }
    }

    pub async fn operations(&self) -> DeskResult<Vec<DeskOperation>> {
        self.call(method::OPERATIONS_LIST, &json!({})).await
    }

    pub async fn cancel_operation(&self, id: &str) -> DeskResult<()> {
        let _: Value = self
            .call(method::OPERATIONS_CANCEL, &CancelParams { id: id.into() })
            .await?;
        Ok(())
    }

    /// Starts an operation on the host; returns its id at once. Follow it in [`Client::operations`] or the events channel.
    pub async fn start_operation(&self, request: OpRequest) -> DeskResult<String> {
        let started: StartedOperation = self
            .call(method::OPERATIONS_START, &StartOperationParams { request })
            .await?;
        Ok(started.id)
    }

    pub async fn machine_details(&self, target: &TargetId) -> DeskResult<Machine> {
        self.machine_call(method::MACHINES_DETAILS, target).await
    }

    pub async fn machine_config(&self, target: &TargetId) -> DeskResult<MachineConfig> {
        self.machine_call(method::MACHINES_CONFIG, target).await
    }

    pub async fn machine_usage(&self, target: &TargetId) -> DeskResult<VmUsage> {
        self.machine_call(method::MACHINES_USAGE, target).await
    }

    pub async fn machine_version(&self) -> DeskResult<String> {
        self.call(method::MACHINES_VERSION, &json!({})).await
    }

    pub async fn machine_logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>> {
        self.machine_call(method::MACHINES_LOGS, target).await
    }

    pub async fn machine_process(&self, target: &TargetId) -> DeskResult<MachineProcessSample> {
        self.machine_call(method::MACHINES_PROCESS, target).await
    }

    async fn machine_call<T: DeserializeOwned>(
        &self,
        method: &str,
        target: &TargetId,
    ) -> DeskResult<T> {
        self.call(
            method,
            &MachineParams {
                target: target.clone(),
            },
        )
        .await
    }

    async fn call<P: Serialize, T: DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
    ) -> DeskResult<T> {
        let params = serde_json::to_value(params).expect("params are always JSON");
        let value = self.inner.request(method, params).await?;
        serde_json::from_value(value).map_err(|e| {
            DeskError::new(
                ErrorCode::CommandFailed,
                format!("The agent sent an answer the app does not understand: {e}"),
            )
        })
    }

    async fn open_stream<T, F>(&self, method: &str, params: F) -> DeskResult<Subscription<T>>
    where
        T: DeserializeOwned + Send + 'static,
        F: FnOnce(u32) -> Value,
    {
        let channel = self.inner.next_channel.fetch_add(1, Ordering::SeqCst);
        let (tx, items) = async_channel::unbounded::<DeskResult<T>>();
        let closing = tx.clone();
        self.inner.register(
            channel,
            Sink {
                data: Box::new(move |bytes| match serde_json::from_slice::<T>(&bytes) {
                    Ok(item) => {
                        let _ = tx.try_send(Ok(item));
                    }
                    Err(e) => {
                        let _ = tx.try_send(Err(DeskError::new(
                            ErrorCode::CommandFailed,
                            format!("The agent sent an item the app does not understand: {e}"),
                        )));
                    }
                }),
                closed: Box::new(move |closed| {
                    if let Some(error) = closed.error {
                        let _ = closing.try_send(Err(error));
                    }
                    closing.close();
                }),
            },
        )?;
        match self.inner.request(method, params(channel)).await {
            Ok(_) => Ok(Subscription {
                items,
                channel,
                inner: self.inner.clone(),
            }),
            Err(e) => {
                self.inner.unregister(channel);
                Err(e)
            }
        }
    }
}

impl Inner {
    async fn request(&self, method: &str, params: Value) -> Answer {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = async_channel::bounded(1);
        {
            let mut state = self.state.lock().unwrap();
            if state.closed {
                return Err(connection_closed());
            }
            state.pending.insert(id, tx);
        }
        let message = Message::request(id, method, params);
        if self
            .out
            .send(Frame::Json(message.to_bytes()))
            .await
            .is_err()
        {
            self.state.lock().unwrap().pending.remove(&id);
            return Err(connection_closed());
        }
        rx.recv().await.unwrap_or_else(|_| Err(connection_closed()))
    }

    fn register(&self, channel: u32, sink: Sink) -> DeskResult<()> {
        let mut state = self.state.lock().unwrap();
        if state.closed {
            return Err(connection_closed());
        }
        state.channels.insert(channel, sink);
        Ok(())
    }

    fn unregister(&self, channel: u32) -> Option<Sink> {
        self.state.lock().unwrap().channels.remove(&channel)
    }

    /// Tells the agent the app is done with a channel (when it is still open).
    fn close_channel(&self, channel: u32) {
        if self.unregister(channel).is_some() {
            let message =
                Message::notification(method::CHANNEL_CLOSE, json!(ChannelParams { channel }));
            let _ = self.out.try_send(Frame::Json(message.to_bytes()));
        }
    }

    fn receive(&self, frame: Frame) {
        match frame {
            Frame::Data { channel, bytes } => {
                // The callbacks only queue (try_send, extend), so they run under the lock: a close cannot slip in between.
                if let Some(sink) = self.state.lock().unwrap().channels.get_mut(&channel) {
                    (sink.data)(bytes);
                }
            }
            Frame::Json(bytes) => {
                let Ok(message) = serde_json::from_slice::<Message>(&bytes) else {
                    return;
                };
                match (message.id, message.method.as_deref()) {
                    (Some(id), None) => {
                        let answer = match message.error {
                            Some(error) => Err(error.to_desk()),
                            None => Ok(message.result.unwrap_or(Value::Null)),
                        };
                        if let Some(tx) = self.state.lock().unwrap().pending.remove(&id) {
                            let _ = tx.try_send(answer);
                        }
                    }
                    (None, Some(method::CHANNEL_CLOSED)) => {
                        if let Ok(closed) = serde_json::from_value::<ChannelClosed>(
                            message.params.unwrap_or(Value::Null),
                        ) {
                            if let Some(sink) = self.unregister(closed.channel) {
                                (sink.closed)(closed);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The stream ended: fail what waits, close what streams.
    fn fail_all(&self) {
        let (pending, channels) = {
            let mut state = self.state.lock().unwrap();
            state.closed = true;
            (
                std::mem::take(&mut state.pending),
                std::mem::take(&mut state.channels),
            )
        };
        for (_, tx) in pending {
            let _ = tx.try_send(Err(connection_closed()));
        }
        for (channel, sink) in channels {
            (sink.closed)(ChannelClosed {
                channel,
                error: Some(connection_closed()),
                exit_code: None,
            });
        }
    }
}

/// A stream the agent pushes (events, logs). Dropping it tells the agent to stop.
pub struct Subscription<T> {
    pub items: EventStream<T>,
    channel: u32,
    inner: Arc<Inner>,
}

impl<T> Subscription<T> {
    pub fn channel(&self) -> u32 {
        self.channel
    }
}

impl<T> Drop for Subscription<T> {
    fn drop(&mut self) {
        self.inner.close_channel(self.channel);
    }
}

/// A terminal on the agent's host. Implements [`TerminalSession`], so a page can hold it as `Arc<dyn TerminalSession>`.
pub struct ExecChannel {
    client: Client,
    channel: u32,
    output: Receiver<Vec<u8>>,
    exit: Arc<Mutex<Option<i32>>>,
}

#[async_trait]
impl TerminalSession for ExecChannel {
    fn output(&self) -> Receiver<Vec<u8>> {
        self.output.clone()
    }

    async fn write(&self, bytes: &[u8]) -> DeskResult<()> {
        if self.client.inner.state.lock().unwrap().closed {
            return Err(connection_closed());
        }
        for chunk in bytes.chunks(64 * 1024) {
            let frame = Frame::Data {
                channel: self.channel,
                bytes: chunk.to_vec(),
            };
            self.client
                .inner
                .out
                .send(frame)
                .await
                .map_err(|_| connection_closed())?;
        }
        Ok(())
    }

    async fn resize(&self, size: TerminalSize) -> DeskResult<()> {
        let _: Value = self
            .client
            .call(
                method::EXEC_RESIZE,
                &ResizeParams {
                    channel: self.channel,
                    size,
                },
            )
            .await?;
        Ok(())
    }

    async fn exit_code(&self) -> Option<i32> {
        *self.exit.lock().unwrap()
    }

    async fn close(&self) {
        self.client.inner.close_channel(self.channel);
    }
}

impl Drop for ExecChannel {
    fn drop(&mut self) {
        self.client.inner.close_channel(self.channel);
    }
}
