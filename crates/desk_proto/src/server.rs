//! The agent's side: the [`Agent`] trait (what a host can do) and [`serve`] (the loop that speaks protocol 1 for one agent on one stream).

use crate::api::*;
use crate::frame::{write_frame, write_preamble, Frame, FrameDecoder, FrameReader};
use crate::rpc::*;
use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use desk_model::*;
use futures_lite::future::{block_on, or};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

/// The most a `files.read` may return, whatever `max_bytes` says.
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
/// Terminal output and file bytes are cut into data frames of this size.
const CHUNK: usize = 64 * 1024;
/// Frames waiting for the writer; a full queue slows every channel of the session (there is no other flow control).
const OUTGOING_QUEUE: usize = 256;

/// What an agent can do for the app. `desk_proto::fake::FakeAgent` answers from canned data; `deskd` answers from the host.
#[async_trait]
pub trait Agent: Send + Sync {
    /// The capabilities this agent can serve (see [`capability`]).
    fn capabilities(&self) -> Vec<String>;
    /// The host, as hello shows it.
    fn host(&self) -> HostInfo;
    async fn snapshot(&self, params: SnapshotParams) -> DeskResult<Snapshot>;
    /// Docker events and operation queue changes. Dropping the receiver stops the source.
    async fn events(&self) -> DeskResult<EventStream<AgentEvent>>;
    async fn logs(
        &self,
        source: Source,
        options: LogOptions,
        previous: bool,
    ) -> DeskResult<EventStream<LogLine>>;
    async fn exec(
        &self,
        source: Source,
        command: Vec<String>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>>;
    async fn list_files(&self, id: &str, path: &str) -> DeskResult<FileListing>;
    async fn read_file(&self, id: &str, path: &str, max_bytes: usize) -> DeskResult<Vec<u8>>;
    async fn operations(&self) -> DeskResult<Vec<DeskOperation>> {
        Ok(Vec::new())
    }
    async fn cancel_operation(&self, id: &str) -> DeskResult<()> {
        Err(DeskError::new(
            ErrorCode::Unsupported,
            format!("No operation {id} on this host"),
        ))
    }
    /// Starts an operation on the host (a pull, a prune, a machine action) and returns its id at once; it goes on in the queue.
    async fn start_operation(&self, request: OpRequest) -> DeskResult<String> {
        let _ = request;
        Err(unsupported("Starting operations"))
    }
    async fn machine_details(&self, target: &TargetId) -> DeskResult<Machine> {
        let _ = target;
        Err(unsupported("Colima"))
    }
    async fn machine_config(&self, target: &TargetId) -> DeskResult<MachineConfig> {
        let _ = target;
        Err(unsupported("Colima"))
    }
    async fn machine_usage(&self, target: &TargetId) -> DeskResult<VmUsage> {
        let _ = target;
        Err(unsupported("Colima"))
    }
    async fn machine_version(&self) -> DeskResult<String> {
        Err(unsupported("Colima"))
    }
    async fn machine_logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>> {
        let _ = target;
        Err(unsupported("Colima"))
    }
    async fn machine_process(&self, target: &TargetId) -> DeskResult<MachineProcessSample> {
        let _ = target;
        Err(unsupported("Colima"))
    }
}

fn unsupported(what: &str) -> DeskError {
    DeskError::new(
        ErrorCode::Unsupported,
        format!("{what} is not available on this host"),
    )
}

/// Who the server says it is in hello.
#[derive(Debug, Clone)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
}

enum Channel {
    Stream {
        cancel: Sender<()>,
    },
    Terminal {
        cancel: Sender<()>,
        input: Sender<Vec<u8>>,
        session: Arc<dyn TerminalSession>,
    },
}

impl Channel {
    fn cancel(&self) {
        match self {
            Channel::Stream { cancel } => {
                cancel.close();
            }
            Channel::Terminal {
                cancel,
                input,
                session,
            } => {
                cancel.close();
                input.close();
                let session = session.clone();
                thread::spawn(move || block_on(session.close()));
            }
        }
    }
}

struct Session {
    agent: Arc<dyn Agent>,
    info: ServerInfo,
    out: Sender<Frame>,
    greeted: AtomicBool,
    channels: Mutex<HashMap<u32, Channel>>,
}

/// Serves `agent` on one stream until the reader ends or fails, then stops every channel. Blocking: run it on the thread that owns the
/// stream (deskd runs it on the main thread over stdin and stdout). Returns an error when the stream breaks (a bad frame, a read error);
/// a clean end of stream is `Ok`.
pub fn serve<R, W>(
    agent: Arc<dyn Agent>,
    info: ServerInfo,
    reader: R,
    writer: W,
) -> std::io::Result<()>
where
    R: Read,
    W: Write + Send + 'static,
{
    let (out, queue) = async_channel::bounded::<Frame>(OUTGOING_QUEUE);
    let writer_thread = thread::spawn(move || {
        let mut writer = writer;
        if write_preamble(&mut writer).is_err() {
            return;
        }
        while let Ok(frame) = queue.recv_blocking() {
            if write_frame(&mut writer, &frame).is_err() {
                break;
            }
        }
    });
    let session = Arc::new(Session {
        agent,
        info,
        out,
        greeted: AtomicBool::new(false),
        channels: Mutex::new(HashMap::new()),
    });
    let result = read_loop(&session, reader);
    for (_, channel) in session.channels.lock().unwrap().drain() {
        channel.cancel();
    }
    drop(session);
    // Handler threads still holding the queue end the writer when they finish; do not wait for them.
    drop(writer_thread);
    result
}

fn read_loop<R: Read>(session: &Arc<Session>, reader: R) -> std::io::Result<()> {
    let mut frames = FrameReader::new(reader, FrameDecoder::new());
    while let Some(frame) = frames.read()? {
        match frame {
            Frame::Json(bytes) => match serde_json::from_slice::<Message>(&bytes) {
                Ok(message) => handle_message(session, message),
                Err(e) => session.send(Message::failure(
                    None,
                    RpcError::new(PARSE_ERROR, format!("Not a JSON-RPC message: {e}")),
                )),
            },
            Frame::Data { channel, bytes } => {
                if let Some(Channel::Terminal { input, .. }) =
                    session.channels.lock().unwrap().get(&channel)
                {
                    let _ = input.try_send(bytes);
                }
            }
        }
    }
    Ok(())
}

fn handle_message(session: &Arc<Session>, message: Message) {
    let Some(method) = message.method.clone() else {
        return; // an answer: this agent sends no requests
    };
    let Some(id) = message.id else {
        if method == method::CHANNEL_CLOSE {
            if let Ok(params) =
                serde_json::from_value::<ChannelParams>(message.params.unwrap_or(Value::Null))
            {
                if let Some(channel) = session.channels.lock().unwrap().remove(&params.channel) {
                    channel.cancel();
                }
            }
        }
        return;
    };
    if method == method::HELLO {
        let answer = session.hello(message.params.unwrap_or(Value::Null));
        session.reply(id, answer);
        return;
    }
    if !session.greeted.load(Ordering::SeqCst) {
        session.send(Message::failure(
            Some(id),
            RpcError::new(HELLO_FIRST, "Say hello first"),
        ));
        return;
    }
    let session = session.clone();
    thread::spawn(move || {
        let answer = block_on(session.dispatch(&method, message.params.unwrap_or(Value::Null)));
        session.reply(id, answer);
    });
}

type RpcResult = Result<Value, RpcError>;

fn parse<T: DeserializeOwned>(method: &str, params: Value) -> Result<T, RpcError> {
    serde_json::from_value(params).map_err(|e| {
        RpcError::new(
            INVALID_PARAMS,
            format!("Invalid parameters for {method}: {e}"),
        )
    })
}

fn value<T: Serialize>(result: DeskResult<T>) -> RpcResult {
    result
        .map(|v| serde_json::to_value(v).expect("a result is always JSON"))
        .map_err(|e| RpcError::from_desk(&e))
}

impl Session {
    fn send(&self, message: Message) {
        let _ = self.out.send_blocking(Frame::Json(message.to_bytes()));
    }

    fn reply(&self, id: i64, answer: RpcResult) {
        self.send(match answer {
            Ok(result) => Message::answer(id, result),
            Err(error) => Message::failure(Some(id), error),
        });
    }

    fn data(&self, channel: u32, bytes: Vec<u8>) -> bool {
        self.out
            .send_blocking(Frame::Data { channel, bytes })
            .is_ok()
    }

    fn hello(&self, params: Value) -> RpcResult {
        let params: HelloParams = parse(method::HELLO, params)?;
        let version = negotiate(&params.versions).map_err(|e| RpcError::from_desk(&e))?;
        self.greeted.store(true, Ordering::SeqCst);
        let result = HelloResult {
            version,
            agent: PeerInfo {
                name: self.info.name.clone(),
                version: self.info.version.clone(),
            },
            capabilities: self.agent.capabilities(),
            host: self.agent.host(),
        };
        Ok(serde_json::to_value(result).expect("hello is always JSON"))
    }

    /// Opens a channel entry; the app chose the id.
    fn open(&self, channel: u32, entry: impl FnOnce() -> Channel) -> Result<(), RpcError> {
        let mut channels = self.channels.lock().unwrap();
        if channels.contains_key(&channel) {
            return Err(RpcError::new(
                INVALID_PARAMS,
                format!("Channel {channel} is already open"),
            ));
        }
        channels.insert(channel, entry());
        Ok(())
    }

    /// The agent ends a channel (unless the app already closed it): the notification, with the error or exit code.
    fn finish(&self, channel: u32, error: Option<DeskError>, exit_code: Option<i32>) {
        if self.channels.lock().unwrap().remove(&channel).is_some() {
            let closed = ChannelClosed {
                channel,
                error,
                exit_code,
            };
            self.send(Message::notification(
                method::CHANNEL_CLOSED,
                serde_json::to_value(closed).expect("a notification is always JSON"),
            ));
        }
    }

    fn drop_channel(&self, channel: u32) {
        self.channels.lock().unwrap().remove(&channel);
    }

    async fn dispatch(self: &Arc<Self>, name: &str, params: Value) -> RpcResult {
        match name {
            method::PING => Ok(json!("pong")),
            method::SNAPSHOT => value(self.agent.snapshot(parse(name, params)?).await),
            method::EVENTS_SUBSCRIBE => {
                let p: EventsParams = parse(name, params)?;
                let (cancel, cancelled) = async_channel::bounded(1);
                self.open(p.channel, || Channel::Stream { cancel })?;
                match self.agent.events().await {
                    Ok(events) => {
                        self.pump(p.channel, events, cancelled);
                        Ok(json!({}))
                    }
                    Err(e) => {
                        self.drop_channel(p.channel);
                        Err(RpcError::from_desk(&e))
                    }
                }
            }
            method::LOGS_OPEN => {
                let p: LogsParams = parse(name, params)?;
                let (cancel, cancelled) = async_channel::bounded(1);
                self.open(p.channel, || Channel::Stream { cancel })?;
                match self.agent.logs(p.source, p.options, p.previous).await {
                    Ok(lines) => {
                        self.pump(p.channel, lines, cancelled);
                        Ok(json!({}))
                    }
                    Err(e) => {
                        self.drop_channel(p.channel);
                        Err(RpcError::from_desk(&e))
                    }
                }
            }
            method::EXEC_OPEN => {
                let p: ExecParams = parse(name, params)?;
                let (cancel, cancelled) = async_channel::bounded(1);
                let (input, typed) = async_channel::unbounded();
                // Reserve the id before the (slow) open so a second open of the same id is refused; fill it in below.
                let placeholder: Arc<dyn TerminalSession> = Arc::new(NoSession);
                self.open(p.channel, || Channel::Terminal {
                    cancel: cancel.clone(),
                    input: input.clone(),
                    session: placeholder,
                })?;
                match self.agent.exec(p.source, p.command, p.size).await {
                    Ok(terminal) => {
                        if let Some(Channel::Terminal { session, .. }) =
                            self.channels.lock().unwrap().get_mut(&p.channel)
                        {
                            *session = terminal.clone();
                        }
                        self.terminal(p.channel, terminal, typed, cancelled);
                        Ok(json!({}))
                    }
                    Err(e) => {
                        self.drop_channel(p.channel);
                        Err(RpcError::from_desk(&e))
                    }
                }
            }
            method::EXEC_RESIZE => {
                let p: ResizeParams = parse(name, params)?;
                let session = match self.channels.lock().unwrap().get(&p.channel) {
                    Some(Channel::Terminal { session, .. }) => session.clone(),
                    _ => {
                        return Err(RpcError::from_desk(&DeskError::new(
                            ErrorCode::InvalidInput,
                            format!("No terminal on channel {}", p.channel),
                        )))
                    }
                };
                value(session.resize(p.size).await.map(|_| json!({})))
            }
            method::FILES_LIST => {
                let p: ListFilesParams = parse(name, params)?;
                value(self.agent.list_files(&p.id, &p.path).await)
            }
            method::FILES_READ => {
                let p: ReadFileParams = parse(name, params)?;
                let (cancel, _cancelled) = async_channel::bounded(1);
                self.open(p.channel, || Channel::Stream { cancel })?;
                match self
                    .agent
                    .read_file(&p.id, &p.path, p.max_bytes.min(MAX_FILE_BYTES))
                    .await
                {
                    Ok(bytes) => {
                        // The app registered the channel before it asked, so the bytes may overtake the answer.
                        let session = self.clone();
                        thread::spawn(move || {
                            for chunk in bytes.chunks(CHUNK) {
                                if !session.data(p.channel, chunk.to_vec()) {
                                    return;
                                }
                            }
                            session.finish(p.channel, None, None);
                        });
                        Ok(json!({}))
                    }
                    Err(e) => {
                        self.drop_channel(p.channel);
                        Err(RpcError::from_desk(&e))
                    }
                }
            }
            method::OPERATIONS_LIST => value(self.agent.operations().await),
            method::OPERATIONS_CANCEL => {
                let p: CancelParams = parse(name, params)?;
                value(self.agent.cancel_operation(&p.id).await.map(|_| json!({})))
            }
            method::OPERATIONS_START => {
                let p: StartOperationParams = parse(name, params)?;
                value(
                    self.agent
                        .start_operation(p.request)
                        .await
                        .map(|id| StartedOperation { id }),
                )
            }
            method::MACHINES_DETAILS => {
                let p: MachineParams = parse(name, params)?;
                value(self.agent.machine_details(&p.target).await)
            }
            method::MACHINES_CONFIG => {
                let p: MachineParams = parse(name, params)?;
                value(self.agent.machine_config(&p.target).await)
            }
            method::MACHINES_USAGE => {
                let p: MachineParams = parse(name, params)?;
                value(self.agent.machine_usage(&p.target).await)
            }
            method::MACHINES_VERSION => value(self.agent.machine_version().await),
            method::MACHINES_LOGS => {
                let p: MachineParams = parse(name, params)?;
                value(self.agent.machine_logs(&p.target).await)
            }
            method::MACHINES_PROCESS => {
                let p: MachineParams = parse(name, params)?;
                value(self.agent.machine_process(&p.target).await)
            }
            other => Err(RpcError::new(
                METHOD_NOT_FOUND,
                format!("This agent has no method {other}"),
            )),
        }
    }

    /// One data frame (JSON) per item until the stream ends, fails or the app closes the channel.
    fn pump<T: Serialize + Send + 'static>(
        self: &Arc<Self>,
        channel: u32,
        items: EventStream<T>,
        cancelled: Receiver<()>,
    ) {
        let session = self.clone();
        thread::spawn(move || {
            let error = loop {
                let next = block_on(or(async { Some(items.recv().await) }, async {
                    let _ = cancelled.recv().await;
                    None
                }));
                match next {
                    Some(Ok(Ok(item))) => {
                        let bytes = serde_json::to_vec(&item).expect("an item is always JSON");
                        if !session.data(channel, bytes) {
                            return;
                        }
                    }
                    Some(Ok(Err(e))) => break Some(e),
                    Some(Err(_)) | None => break None,
                }
            };
            drop(items); // dropping the receiver stops the source
            session.finish(channel, error, None);
        });
    }

    fn terminal(
        self: &Arc<Self>,
        channel: u32,
        terminal: Arc<dyn TerminalSession>,
        input: Receiver<Vec<u8>>,
        cancelled: Receiver<()>,
    ) {
        let writer = terminal.clone();
        thread::spawn(move || {
            while let Ok(bytes) = input.recv_blocking() {
                if block_on(writer.write(&bytes)).is_err() {
                    break;
                }
            }
        });
        let session = self.clone();
        thread::spawn(move || {
            let output = terminal.output();
            loop {
                let next = block_on(or(async { Some(output.recv().await) }, async {
                    let _ = cancelled.recv().await;
                    None
                }));
                match next {
                    Some(Ok(bytes)) => {
                        for chunk in bytes.chunks(CHUNK) {
                            if !session.data(channel, chunk.to_vec()) {
                                return;
                            }
                        }
                    }
                    Some(Err(_)) => break,
                    None => return, // the app closed the channel: Channel::cancel closes the terminal
                }
            }
            let code = block_on(terminal.exit_code());
            session.finish(channel, None, code);
        });
    }
}

/// Stands in a terminal's slot while the agent opens it.
struct NoSession;

#[async_trait]
impl TerminalSession for NoSession {
    fn output(&self) -> Receiver<Vec<u8>> {
        async_channel::bounded(1).1
    }
    async fn write(&self, _bytes: &[u8]) -> DeskResult<()> {
        Ok(())
    }
    async fn resize(&self, _size: TerminalSize) -> DeskResult<()> {
        Err(DeskError::new(
            ErrorCode::InvalidInput,
            "The terminal is still opening",
        ))
    }
    async fn exit_code(&self) -> Option<i32> {
        None
    }
    async fn close(&self) {}
}
