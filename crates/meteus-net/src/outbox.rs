//! The outgoing side of a session between the game and the socket writer.
//!
//! Everything sent to one player goes through one ordered queue. Sending appends to the queue
//! under a short lock; the writer task takes the whole queue at once and turns it into one
//! socket write. While a thread holds a [`cork`] (an instance's drain or tick) the writers of
//! the sessions it sends to are woken once, when the cork is released, instead of once per
//! packet. Without a cork a send wakes the writer immediately.

use mc_proto::ProtocolVersion;
use mc_proto::frame::{Compression, encode_plain};
use mc_proto::packets::{Packet, encode};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::task::{Poll, Waker};
use tokio::sync::{Notify, mpsc};

/// Messages of the in-memory channel transport ([`SessionTx::channel`]).
pub enum OutMsg {
    /// A packet body (id + payload) in the session's protocol. Shared so cached chunk
    /// packets are forwarded by reference count instead of being copied per player.
    Body(Arc<Vec<u8>>),
    /// Write everything queued so far.
    Flush,
    /// Send this body, flush and close.
    Close(Vec<u8>),
}

/// How a connection frames packet bodies: plain, or compressed at `(threshold, level)`.
/// Frames built for one format can be sent to every session with the same format.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameFormat {
    pub compression: Option<(usize, i32)>,
}

/// Consecutive packets encoded once and framed for one [`FrameFormat`]. Recipients are sent
/// byte ranges of it ([`OutItem::Frames`]), which the writer copies as they are.
pub struct FrameRun {
    format: FrameFormat,
    compression: Option<Compression>,
    /// Reused between ticks once every writer is done with it.
    buf: Arc<Vec<u8>>,
}

impl FrameRun {
    pub fn new(format: FrameFormat) -> Self {
        Self {
            format,
            compression: format.compression.map(|(t, l)| Compression::new(t, l)),
            buf: Arc::default(),
        }
    }

    pub fn format(&self) -> FrameFormat {
        self.format
    }

    /// Starts a new run; bytes already handed out stay valid.
    pub fn restart(&mut self) {
        match Arc::get_mut(&mut self.buf) {
            Some(b) => b.clear(),
            None => self.buf = Arc::new(Vec::with_capacity(self.buf.len())),
        }
    }

    /// Appends a packet body.
    pub fn push(&mut self, body: &[u8]) {
        // Shared only if a caller keeps pushing after handing out bytes; copies then.
        let buf = Arc::make_mut(&mut self.buf);
        match &mut self.compression {
            Some(c) => c.encode(body, buf),
            None => encode_plain(body, buf),
        }
    }

    /// Bytes written since [`FrameRun::restart`].
    pub fn position(&self) -> usize {
        self.buf.len()
    }

    pub fn bytes(&self) -> &Arc<Vec<u8>> {
        &self.buf
    }
}

/// A large packet body many players receive (a cached chunk). The first writer that sends it
/// compresses it; the others copy that frame.
pub struct CachedBody {
    body: Arc<Vec<u8>>,
    frame: OnceLock<(FrameFormat, Vec<u8>)>,
}

impl CachedBody {
    pub fn new(body: Vec<u8>) -> Self {
        Self {
            body: Arc::new(body),
            frame: OnceLock::new(),
        }
    }

    /// The packet body (id + payload).
    pub fn body(&self) -> &Arc<Vec<u8>> {
        &self.body
    }

    /// The compressed frame for `format`, if that is the format it is kept for.
    pub(crate) fn frame(&self, format: FrameFormat) -> Option<&[u8]> {
        let (threshold, level) = format.compression?;
        let (kept, frame) = self.frame.get_or_init(|| {
            let mut out = Vec::new();
            Compression::new(threshold, level).encode(&self.body, &mut out);
            out.shrink_to_fit();
            (format, out)
        });
        (*kept == format).then_some(frame.as_slice())
    }
}

/// One queued piece of output.
pub enum OutItem {
    /// One packet body, framed by the writer.
    Body(Arc<Vec<u8>>),
    /// One packet body that others get, too.
    Cached(Arc<CachedBody>),
    /// Whole frames in the session's [`FrameFormat`].
    Frames(Arc<Vec<u8>>, Range<usize>),
}

impl OutItem {
    fn len(&self) -> usize {
        match self {
            OutItem::Body(b) => b.len(),
            OutItem::Cached(c) => c.body.len(),
            OutItem::Frames(_, r) => r.len(),
        }
    }
}

/// A peer that stops reading must not grow the server's memory without bound.
pub(crate) const MAX_QUEUED_BYTES: usize = 16 * 1024 * 1024;

#[derive(Default)]
struct State {
    items: Vec<OutItem>,
    /// Bytes handed over that the socket has not taken yet.
    queued: usize,
    epoch: u64,
    /// The peer fell too far behind; the session is being closed.
    overloaded: bool,
    /// Send this body, flush and close. Nothing is queued after it.
    close: Option<Vec<u8>>,
    /// The writer is gone.
    closed: bool,
    /// Every sender is gone.
    abandoned: bool,
    /// The cork (thread) that will wake the writer; 0 = none.
    corked_by: usize,
    waker: Option<Waker>,
}

struct Shared {
    state: Mutex<State>,
    /// In-memory transport: messages are forwarded here instead of being queued.
    channel: Option<mpsc::UnboundedSender<OutMsg>>,
    /// Signalled with a close: a writer stuck on a peer that stopped reading would not come
    /// back to the queue to see it.
    closing: Arc<Notify>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn append(&self, st: &mut State, item: OutItem) {
        let len = item.len();
        if st.overloaded || st.closed || st.close.is_some() {
            return;
        }
        if st.queued.saturating_add(len) > MAX_QUEUED_BYTES {
            // A peer that stopped reading cannot make the server buffer without bound:
            // ask the writer to flush and close after what is already queued.
            st.overloaded = true;
            self.append_close(st, Vec::new());
            return;
        }
        st.queued += len;
        match &self.channel {
            Some(ch) => match item {
                OutItem::Body(b) => {
                    let _ = ch.send(OutMsg::Body(b));
                }
                OutItem::Cached(c) => {
                    let _ = ch.send(OutMsg::Body(c.body.clone()));
                }
                OutItem::Frames(b, r) => {
                    for body in plain_frames(&b[r]) {
                        let _ = ch.send(OutMsg::Body(Arc::new(body.to_vec())));
                    }
                }
            },
            None => st.items.push(item),
        }
    }

    fn append_close(&self, st: &mut State, body: Vec<u8>) {
        match &self.channel {
            Some(ch) => {
                let _ = ch.send(OutMsg::Close(body));
            }
            None => {
                st.close.get_or_insert(body);
            }
        }
        self.closing.notify_one();
    }
}

/// Splits uncompressed frames (`VarInt length | body`).
fn plain_frames(mut bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        let (mut len, mut shift) = (0usize, 0);
        loop {
            let (&b, rest) = bytes.split_first()?;
            bytes = rest;
            len |= ((b & 0x7F) as usize) << shift;
            shift += 7;
            if b & 0x80 == 0 {
                break;
            }
        }
        let (body, rest) = bytes.split_at_checked(len)?;
        bytes = rest;
        Some(body)
    })
}

thread_local! {
    static CORK_DEPTH: Cell<u32> = const { Cell::new(0) };
    static CORKED: RefCell<Vec<Arc<Shared>>> = const { RefCell::new(Vec::new()) };
}

/// Identifies the current thread's cork (never 0).
fn cork_id() -> usize {
    CORK_DEPTH.with(|d| std::ptr::from_ref(d) as usize)
}

/// While this is held, sends of the current thread do not wake writers; dropping it does,
/// once per session. Released on unwind too, so a crashed tick's output still goes out.
#[must_use]
pub struct Cork(PhantomData<*const ()>);

/// Holds back writer wake-ups of this thread until the returned guard is dropped.
pub fn cork() -> Cork {
    CORK_DEPTH.with(|d| d.set(d.get() + 1));
    Cork(PhantomData)
}

impl Drop for Cork {
    fn drop(&mut self) {
        let depth = CORK_DEPTH.with(|d| {
            d.set(d.get() - 1);
            d.get()
        });
        if depth > 0 {
            return;
        }
        let me = cork_id();
        let mut dirty = CORKED.with(|c| c.take());
        for s in dirty.drain(..) {
            let waker = {
                let mut st = s.lock();
                if st.corked_by == me {
                    st.corked_by = 0;
                }
                st.waker.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        }
        // Keep the allocation for the next tick.
        CORKED.with(|c| {
            if c.borrow().is_empty() {
                c.replace(dirty);
            }
        });
    }
}

/// Dropped with the last [`SessionTx`] of a session: the writer flushes and closes.
struct Senders(Arc<Shared>);

impl Drop for Senders {
    fn drop(&mut self) {
        let waker = {
            let mut st = self.0.lock();
            st.abandoned = true;
            st.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

/// Sends packets to one player. Cloneable; cheap.
///
/// Every handle belongs to an epoch. [`SessionTx::renew`] starts a new one: handles of older
/// epochs (held by an instance that crashed or hung) silently drop what they send, so a
/// zombie instance can never write into the player's new state.
#[derive(Clone)]
pub struct SessionTx {
    shared: Arc<Shared>,
    _alive: Arc<Senders>,
    pub version: ProtocolVersion,
    /// The session server vouched for the player, over an encrypted connection.
    pub online_mode: bool,
    format: FrameFormat,
    mine: u64,
}

impl SessionTx {
    fn new(
        version: ProtocolVersion,
        format: FrameFormat,
        channel: Option<mpsc::UnboundedSender<OutMsg>>,
    ) -> Self {
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            channel,
            closing: Arc::default(),
        });
        Self {
            _alive: Arc::new(Senders(shared.clone())),
            shared,
            version,
            online_mode: false,
            format,
            mine: 0,
        }
    }

    /// A session without a socket for deterministic in-memory simulation drivers: every
    /// packet arrives on the returned channel as soon as it is sent.
    pub fn channel(version: ProtocolVersion) -> (Self, mpsc::UnboundedReceiver<OutMsg>) {
        let (tx, rx) = mpsc::unbounded_channel();
        (Self::new(version, FrameFormat::default(), Some(tx)), rx)
    }

    /// The queue of a socket writer that frames packets as `format`.
    pub fn queue(version: ProtocolVersion, format: FrameFormat) -> (Self, OutQueue) {
        let tx = Self::new(version, format, None);
        let rx = OutQueue(tx.shared.clone());
        (tx, rx)
    }

    /// How this session's packets are framed.
    pub fn format(&self) -> FrameFormat {
        self.format
    }

    fn live(&self, st: &State) -> bool {
        st.epoch == self.mine && !st.overloaded
    }

    /// Runs `f` on the queue if this handle is live, then wakes the writer (or leaves that
    /// to this thread's cork).
    fn with_live(&self, f: impl FnOnce(&mut State)) {
        let mut st = self.shared.lock();
        if !self.live(&st) {
            return;
        }
        f(&mut st);
        if self.shared.channel.is_some() {
            return;
        }
        if CORK_DEPTH.with(Cell::get) > 0 {
            let me = cork_id();
            if st.corked_by != me {
                st.corked_by = me;
                drop(st);
                CORKED.with(|c| c.borrow_mut().push(self.shared.clone()));
            }
            return;
        }
        let waker = st.waker.take();
        drop(st);
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// A handle of a new epoch; all existing handles go dead.
    pub fn renew(&self) -> SessionTx {
        let mut st = self.shared.lock();
        st.epoch += 1;
        SessionTx {
            mine: st.epoch,
            ..self.clone()
        }
    }

    pub fn is_live(&self) -> bool {
        self.live(&self.shared.lock())
    }

    /// True once more than [`MAX_QUEUED_BYTES`] are waiting for the writer.
    pub fn is_backlogged(&self) -> bool {
        self.shared.lock().queued > MAX_QUEUED_BYTES
    }

    pub fn send_body(&self, body: Vec<u8>) {
        self.send_body_shared(Arc::new(body));
    }

    /// Sends an already encoded body shared with other recipients (e.g. a cached chunk).
    pub fn send_body_shared(&self, body: Arc<Vec<u8>>) {
        self.with_live(|st| self.shared.append(st, OutItem::Body(body)));
    }

    /// Sends a cached body whose compressed form is shared with its other recipients.
    pub fn send_cached(&self, body: Arc<CachedBody>) {
        self.with_live(|st| self.shared.append(st, OutItem::Cached(body)));
    }

    /// Sends several pieces in order; [`OutItem::Frames`] must be in this session's
    /// [`SessionTx::format`]. Leaves `items` empty.
    pub fn send_items(&self, items: &mut Vec<OutItem>) {
        if !items.is_empty() {
            self.with_live(|st| {
                for item in items.drain(..) {
                    self.shared.append(st, item);
                }
            });
            items.clear();
        }
    }

    pub fn send<P: Packet>(&self, p: &P) {
        let mut body = Vec::with_capacity(64);
        match encode(p, self.version, &mut body) {
            Ok(()) => self.send_body(body),
            Err(e) => tracing::warn!("not sent {}: {e}", P::KIND.name()),
        }
    }

    /// Marks a point where everything sent should reach the client. Socket writers already
    /// write whenever the queue has something and no cork is held.
    pub fn flush(&self) {
        if let Some(ch) = &self.shared.channel
            && self.is_live()
        {
            let _ = ch.send(OutMsg::Flush);
        }
    }

    pub fn close_with<P: Packet>(&self, p: &P) {
        let mut body = Vec::new();
        if encode(p, self.version, &mut body).is_ok() {
            self.with_live(|st| self.shared.append_close(st, body));
        }
    }

    /// Closes the connection whatever epoch this handle belongs to: `body` (if not empty) goes
    /// out after what is already queued.
    pub(crate) fn push_close(&self, body: Vec<u8>) {
        let waker = {
            let mut st = self.shared.lock();
            self.shared.append_close(&mut st, body);
            st.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// Signalled once the session is to be closed.
    pub(crate) fn closing(&self) -> Arc<Notify> {
        self.shared.closing.clone()
    }

    /// The writer is gone: everything was sent, or the connection is dead.
    pub fn is_closed(&self) -> bool {
        match &self.shared.channel {
            Some(ch) => ch.is_closed(),
            None => self.shared.lock().closed,
        }
    }
}

/// The writer's end of a session queue.
pub struct OutQueue(Arc<Shared>);

/// What [`OutQueue::take`] says after filling the item list.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Write the items; more may follow.
    Open,
    /// Write the items and this body (if not empty), then close.
    Close(Vec<u8>),
}

impl OutQueue {
    /// Moves everything queued into `items` (which must be empty), if there is anything.
    pub fn try_take(&mut self, items: &mut Vec<OutItem>) -> Option<Next> {
        self.poll_take(items, None)
    }

    /// Waits until something is queued (or the session ends) and moves it into `items`.
    pub async fn take(&mut self, items: &mut Vec<OutItem>) -> Next {
        std::future::poll_fn(|cx| match self.poll_take(items, Some(cx.waker())) {
            Some(n) => Poll::Ready(n),
            None => Poll::Pending,
        })
        .await
    }

    fn poll_take(&self, items: &mut Vec<OutItem>, waker: Option<&Waker>) -> Option<Next> {
        debug_assert!(items.is_empty());
        let mut st = self.0.lock();
        let close = st.close.take();
        if close.is_none() && st.items.is_empty() && !st.abandoned {
            if let Some(w) = waker {
                match &mut st.waker {
                    Some(old) => old.clone_from(w),
                    none => *none = Some(w.clone()),
                }
            }
            return None;
        }
        std::mem::swap(&mut st.items, items);
        Some(match close {
            Some(body) => {
                st.closed = true;
                Next::Close(body)
            }
            None if st.abandoned => Next::Close(Vec::new()),
            None => Next::Open,
        })
    }

    /// `bytes` of taken items reached the socket: they stop counting against the limit.
    pub fn written(&self, bytes: usize) {
        let mut st = self.0.lock();
        st.queued = st.queued.saturating_sub(bytes);
    }
}

impl OutItem {
    /// What this item counts for in [`OutQueue::written`].
    pub fn queued_bytes(&self) -> usize {
        self.len()
    }
}

impl Drop for OutQueue {
    fn drop(&mut self) {
        let mut st = self.0.lock();
        st.closed = true;
        st.items = Vec::new();
        st.queued = 0;
    }
}
