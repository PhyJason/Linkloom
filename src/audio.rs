//! Authorized, in-memory WASAPI system playback loopback. No microphone or files.
//! The peer must negotiate and authorize audio separately; this module has no
//! network access and must be owned by a single live remote-desktop session.
use anyhow::{ensure, Context, Result};
use std::{
    collections::VecDeque,
    ptr::{copy_nonoverlapping, null_mut},
    slice,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IAudioRenderClient,
        IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT,
        AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_LOOPBACK,
        AUDCLNT_STREAMFLAGS_NOPERSIST, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
        WAVE_FORMAT_PCM,
    },
    System::{
        Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED},
        Threading::{CreateEventW, WaitForSingleObject},
    },
};
use zeroize::Zeroizing;

pub const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const FRAME_BYTES: usize = CHANNELS as usize * size_of::<i16>();
const PACKET_FRAMES: usize = RATE as usize / 100;
use crate::audio_queue::PACKET_BYTES;
const _: () = assert!(PACKET_BYTES == PACKET_FRAMES * FRAME_BYTES);
const MAX_QUEUE_PACKETS: usize = 3; // older unsent audio is discarded at 30 ms
const RENDER_FRAMES: usize = 2 * PACKET_FRAMES; // target device padding / jitter budget
const PERIOD_MS: u32 = 10;

#[derive(Default)]
struct State {
    stopped: AtomicBool,
    ready: AtomicBool,
    failure: Mutex<Option<String>>,
}

impl State {
    fn running(&self) -> bool {
        !self.stopped.load(Ordering::Acquire)
    }

    fn ready(&self) -> bool {
        self.ready.load(Ordering::Acquire) && self.running()
    }

    fn failure(&self) -> Option<String> {
        self.failure.lock().unwrap().clone()
    }
}

fn spawn(
    name: &str,
    run: impl FnOnce(&State) -> Result<()> + Send + 'static,
) -> Result<Arc<State>> {
    let state = Arc::new(State::default());
    let worker = state.clone();
    thread::Builder::new().name(name.into()).spawn(move || {
        let result = run(&worker);
        if let Err(error) = result {
            // Stop requested by the UI is neither an audio nor a session failure.
            if worker.running() {
                *worker.failure.lock().unwrap() = Some(format!("{error:#}"));
            }
        }
        worker.stopped.store(true, Ordering::Release);
    })?;
    Ok(state)
}

/// Launch the capture thread asynchronously. Call only while local consent is
/// active, and stop forwarding packets as soon as consent is revoked.
pub struct Capture {
    state: Arc<State>,
}

impl Capture {
    pub fn start(emit: impl FnMut(Vec<u8>) + Send + 'static) -> Result<Self> {
        Ok(Self {
            state: spawn("linkloom-audio-capture", |state| capture(state, emit))?,
        })
    }

    #[cfg(test)]
    pub(crate) fn synthetic(mut emit: impl FnMut(Vec<u8>) + Send + 'static) -> Result<Self> {
        let state = spawn("linkloom-audio-test-source", move |state| {
            state.ready.store(true, Ordering::Release);
            while state.running() {
                emit(vec![0; PACKET_BYTES]);
                thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(())
        })?;
        Ok(Self { state })
    }

    pub fn ready(&self) -> bool {
        self.state.ready()
    }

    pub fn failure(&self) -> Option<String> {
        self.state.failure()
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.state.stopped.store(true, Ordering::Release);
    }
}

/// Non-blocking playback on the local default output device. The session must
/// explicitly start this; received packets alone cannot enable playback.
pub struct Playback {
    state: Arc<State>,
    queue: Arc<Mutex<PacketQueue>>,
}

impl Playback {
    pub fn start() -> Result<Self> {
        let queue = Arc::new(Mutex::new(PacketQueue::default()));
        let received = queue.clone();
        let state = spawn("linkloom-audio-playback", move |state| {
            render(state, &received)
        })?;
        Ok(Self { state, queue })
    }

    pub fn push(&self, data: Zeroizing<Vec<u8>>) -> Result<()> {
        ensure!(data.len() == PACKET_BYTES, "音频分片长度无效");
        if self.state.running() {
            self.queue.lock().unwrap().push(data);
        }
        Ok(())
    }

    pub fn ready(&self) -> bool {
        self.state.ready()
    }

    pub fn failure(&self) -> Option<String> {
        self.state.failure()
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.state.stopped.store(true, Ordering::Release);
        self.queue.lock().unwrap().reset();
    }
}

#[derive(Default)]
struct PacketQueue {
    // Preserve the remainder of the currently playing packet unless an overflow
    // means latency has already exceeded our budget; then skip old data.
    packet_offset: usize,
    packets: VecDeque<Zeroizing<Vec<u8>>>,
}

impl PacketQueue {
    fn push(&mut self, packet: Zeroizing<Vec<u8>>) {
        if self.packets.len() == MAX_QUEUE_PACKETS {
            self.packets.pop_front();
            self.packet_offset = 0;
        }
        self.packets.push_back(packet);
    }

    fn reset(&mut self) {
        self.packets.clear();
        self.packet_offset = 0;
    }

    /// Bounded copy; zero any underrun to avoid replaying stale or uninitialized audio.
    fn render(&mut self, output: &mut [u8]) -> bool {
        let mut filled = 0;
        while filled < output.len() {
            let Some(packet) = self.packets.front() else {
                break;
            };
            let copy = (PACKET_BYTES - self.packet_offset).min(output.len() - filled);
            output[filled..filled + copy]
                .copy_from_slice(&packet[self.packet_offset..self.packet_offset + copy]);
            self.packet_offset += copy;
            filled += copy;
            if self.packet_offset == PACKET_BYTES {
                self.packets.pop_front();
                self.packet_offset = 0;
            }
        }
        output[filled..].fill(0);
        filled != 0
    }
}

#[derive(Default)]
struct Packetizer {
    partial: Zeroizing<Vec<u8>>,
}

impl Packetizer {
    fn add(&mut self, mut sound: &[u8], mut emit: impl FnMut(Vec<u8>)) {
        debug_assert!(sound.len().is_multiple_of(FRAME_BYTES));
        while !sound.is_empty() {
            let take = (PACKET_BYTES - self.partial.len()).min(sound.len());
            self.partial.extend_from_slice(&sound[..take]);
            sound = &sound[take..];
            if self.partial.len() == PACKET_BYTES {
                let mut full = Vec::with_capacity(PACKET_BYTES);
                std::mem::swap(&mut *self.partial, &mut full);
                emit(full);
            }
        }
    }
}

struct Com;
impl Com {
    fn new() -> Result<Self> {
        // The dedicated thread creates and releases its own interfaces within one
        // apartment; no raw COM pointers cross the thread boundary.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Event(HANDLE);
impl Event {
    fn new() -> Result<Self> {
        Ok(Self(unsafe { CreateEventW(None, false, false, None)? }))
    }

    fn wait(&self) -> Result<()> {
        let event = unsafe { WaitForSingleObject(self.0, PERIOD_MS) };
        ensure!(
            event == WAIT_OBJECT_0 || event == WAIT_TIMEOUT,
            "音频事件等待失败"
        );
        Ok(())
    }
}
impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Device(IAudioClient);
impl Device {
    fn new(event: &Event, loopback: bool) -> Result<Self> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: CHANNELS,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * FRAME_BYTES as u32,
            nBlockAlign: FRAME_BYTES as u16,
            wBitsPerSample: i16::BITS as u16,
            cbSize: 0,
        };
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            // eRender, including capture: default system output, never eCapture (mic).
            let output = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .context("找不到默认音频输出设备")?;
            let client: IAudioClient = output.Activate(CLSCTX_ALL, None)?;
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
                | if loopback {
                    AUDCLNT_STREAMFLAGS_LOOPBACK
                } else {
                    AUDCLNT_STREAMFLAGS_NOPERSIST
                };
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, &format, None)?;
            client.SetEventHandle(event.0)?;
            Ok(Self(client))
        }
    }

    fn frames(&self) -> Result<usize> {
        let frames = unsafe { self.0.GetBufferSize()? } as usize;
        ensure!(
            (1..=RATE as usize).contains(&frames),
            "音频设备缓冲区大小无效"
        );
        Ok(frames)
    }

    fn start(&self) -> Result<()> {
        unsafe { self.0.Start()? };
        Ok(())
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        let _ = unsafe { self.0.Stop() };
    }
}

fn capture(state: &State, mut emit: impl FnMut(Vec<u8>)) -> Result<()> {
    let _com = Com::new()?;
    let event = Event::new()?;
    let device = Device::new(&event, true).context("无法启用系统音频共享")?;
    let rx: IAudioCaptureClient = unsafe { device.0.GetService()? };
    let max_frames = device.frames()?;
    let mut scratch = Zeroizing::new(vec![0; max_frames * FRAME_BYTES]);
    let mut packets = Packetizer::default();
    if !state.running() {
        return Ok(());
    }
    device.start()?;
    state.ready.store(true, Ordering::Release);
    while state.running() {
        event.wait()?;
        while state.running() && unsafe { rx.GetNextPacketSize()? } != 0 {
            let (mut data, mut frames, mut flags) = (null_mut(), 0, 0);
            unsafe { rx.GetBuffer(&mut data, &mut frames, &mut flags, None, None)? };
            let size = frames as usize * FRAME_BYTES;
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            let valid = size <= scratch.len() && (silent || !data.is_null());
            if valid {
                if silent {
                    scratch[..size].fill(0);
                } else {
                    // WASAPI lends an interleaved buffer of the negotiated format
                    // until ReleaseBuffer. No retained pointer after the copy.
                    unsafe { copy_nonoverlapping(data, scratch.as_mut_ptr(), size) };
                }
            }
            unsafe { rx.ReleaseBuffer(frames)? };
            ensure!(valid, "系统音频缓冲区无效");
            packets.add(&scratch[..size], |packet| {
                if state.running() {
                    emit(packet);
                } else {
                    let _ = Zeroizing::new(packet);
                }
            });
        }
    }
    Ok(())
}

fn render(state: &State, queue: &Mutex<PacketQueue>) -> Result<()> {
    let _com = Com::new()?;
    let event = Event::new()?;
    let device = Device::new(&event, false).context("无法启用远程音频播放")?;
    let tx: IAudioRenderClient = unsafe { device.0.GetService()? };
    let target = device.frames()?.min(RENDER_FRAMES);
    if !state.running() {
        return Ok(());
    }
    device.start()?;
    state.ready.store(true, Ordering::Release);
    while state.running() {
        event.wait()?;
        let available = target.saturating_sub(unsafe { device.0.GetCurrentPadding()? } as usize);
        if available == 0 || !state.running() {
            continue;
        }
        let data = unsafe { tx.GetBuffer(available as u32)? };
        if data.is_null() {
            unsafe { tx.ReleaseBuffer(0, 0)? };
            anyhow::bail!("远程音频播放缓冲区无效");
        }
        // WASAPI owns this writable output region until ReleaseBuffer.
        let output = unsafe { slice::from_raw_parts_mut(data, available * FRAME_BYTES) };
        let has_samples = queue.lock().unwrap().render(output);
        let flags = if has_samples && state.running() {
            0
        } else {
            AUDCLNT_BUFFERFLAGS_SILENT.0 as u32
        };
        unsafe { tx.ReleaseBuffer(available as u32, flags)? };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn packetizer_assembles_split_blocks_without_trailing_samples() {
        let mut result = Vec::new();
        let mut packetizer = Packetizer::default();
        packetizer.add(&[1; FRAME_BYTES], |packet| result.push(packet));
        assert!(result.is_empty());
        packetizer.add(&[2; 2 * PACKET_BYTES], |packet| result.push(packet));
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].len(), PACKET_BYTES);
        assert_eq!(&result[0][..FRAME_BYTES], &[1; FRAME_BYTES]);
        assert_eq!(result[0][FRAME_BYTES..], [2; PACKET_BYTES - FRAME_BYTES]);
        assert_eq!(result[1], [2; PACKET_BYTES]);
        assert_eq!(*packetizer.partial, [2; FRAME_BYTES]);
    }

    #[test]
    fn queue_preserves_complete_newest_packets_after_overflow_and_zeros_underrun() {
        let mut queue = PacketQueue::default();
        queue.push(Zeroizing::new(vec![1; PACKET_BYTES]));
        let mut prefix = [0; FRAME_BYTES];
        assert!(queue.render(&mut prefix));
        assert_eq!(prefix, [1; FRAME_BYTES]);
        for sample in 2..=4 {
            queue.push(Zeroizing::new(vec![sample; PACKET_BYTES]));
        }
        let mut output = vec![9; 4 * PACKET_BYTES];
        assert!(queue.render(&mut output));
        for (index, packet) in output.chunks_exact(PACKET_BYTES).enumerate() {
            assert!(packet
                .iter()
                .all(|&byte| byte == if index == 3 { 0 } else { 2 + index as u8 }));
        }
        assert!(!queue.render(&mut output));
        assert_eq!(output, vec![0; 4 * PACKET_BYTES]);
    }

    #[test]
    fn explicit_stop_and_worker_error_are_observable() -> Result<()> {
        let state = spawn("linkloom-audio-test", |_state| anyhow::bail!("probe"))?;
        let until = Instant::now() + Duration::from_secs(2);
        while state.running() && Instant::now() < until {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(!state.running());
        assert_eq!(state.failure().as_deref(), Some("probe"));
        Ok(())
    }

    #[test]
    #[ignore = "Windows real output-device smoke; uses only in-memory digital silence"]
    fn windows_endpoints_accept_and_stream_silence() -> Result<()> {
        let (send, recv) = crossbeam_channel::bounded(1);
        let capture = Capture::start(move |packet| {
            let _ = send.try_send(Zeroizing::new(packet));
        })?;
        let playback = Playback::start()?;
        let until = Instant::now() + Duration::from_secs(3);
        while !capture.ready() || !playback.ready() {
            assert!(
                Instant::now() < until,
                "capture={:?}; playback={:?}",
                capture.failure(),
                playback.failure()
            );
            thread::sleep(Duration::from_millis(10));
        }
        for _ in 0..15 {
            playback.push(Zeroizing::new(vec![0; PACKET_BYTES]))?;
            thread::sleep(Duration::from_millis(10));
        }
        let packet = recv.recv_timeout(Duration::from_secs(2))?;
        assert_eq!(packet.len(), PACKET_BYTES);
        Ok(())
    }
}
