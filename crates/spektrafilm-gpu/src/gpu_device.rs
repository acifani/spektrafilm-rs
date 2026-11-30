//! Runs GPU work, checks it for errors, and reads its results back.
//!
//! Nothing here blocks, except for the functions that are left out of
//! WebAssembly builds. A browser must never wait for the GPU on a thread.

use std::collections::HashMap;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll, Waker};

/// Why the GPU could not start, or why its result is missing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GpuError {
    #[error("no GPU adapter is available")]
    NoAdapter,
    #[error("the GPU adapter refused to create a device: {0}")]
    DeviceRequest(String),
    #[error("the GPU's {name} is too low: this needs {needed}, and the GPU allows {available}")]
    Limit {
        /// The name of the field in `wgpu::Limits`.
        name: &'static str,
        needed: u64,
        available: u64,
    },
    #[error("the GPU cannot do this: {0}")]
    Unsupported(String),
    #[error("the GPU rejected the work: {0}")]
    Validation(String),
    #[error("the GPU is out of memory: {0}")]
    OutOfMemory(String),
    #[error("the GPU failed: {0}")]
    Internal(String),
    #[error("the GPU result could not be read")]
    Map,
    #[error("the GPU device was lost: {0}")]
    DeviceLost(String),
    /// Only blocking calls return this error.
    #[error("the GPU did not finish in time")]
    Timeout,
}

impl From<wgpu::Error> for GpuError {
    fn from(error: wgpu::Error) -> Self {
        match error {
            wgpu::Error::OutOfMemory { source } => Self::OutOfMemory(source.to_string()),
            wgpu::Error::Validation { description, .. } => Self::Validation(description),
            wgpu::Error::Internal { description, .. } => Self::Internal(description),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) type ErrorScope = Pin<Box<dyn Future<Output = Option<wgpu::Error>> + Send>>;
#[cfg(target_arch = "wasm32")]
pub(crate) type ErrorScope = Pin<Box<dyn Future<Output = Option<wgpu::Error>>>>;

/// The error scopes to open, from outer to inner.
///
/// In a browser, wgpu 24 panics when a scope catches an internal error. There,
/// an internal error leaves a pipeline invalid, and using it is a validation
/// error.
const SCOPES: &[wgpu::ErrorFilter] = &[
    wgpu::ErrorFilter::Validation,
    #[cfg(not(target_arch = "wasm32"))]
    wgpu::ErrorFilter::Internal,
    wgpu::ErrorFilter::OutOfMemory,
];

/// Closes the open error scopes if the work inside them panics.
struct OpenScopes<'a>(&'a wgpu::Device);

impl<'a> OpenScopes<'a> {
    fn open(device: &'a wgpu::Device) -> Self {
        for &filter in SCOPES {
            device.push_error_scope(filter);
        }
        Self(device)
    }

    /// Close the scopes. Returns their results, from inner to outer.
    fn close(self) -> Vec<ErrorScope> {
        let device = self.0;
        std::mem::forget(self);
        SCOPES
            .iter()
            .map(|_| Box::pin(device.pop_error_scope()) as ErrorScope)
            .collect()
    }
}

impl Drop for OpenScopes<'_> {
    fn drop(&mut self) {
        for _ in SCOPES {
            drop(self.0.pop_error_scope());
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone)]
pub(crate) struct CachedPipeline {
    pub(crate) pipeline: wgpu::ComputePipeline,
    pub(crate) layout: wgpu::BindGroupLayout,
    /// The size of its workgroups, if they have one dimension and the shader
    /// asks for `LARGE_WORKGROUP`.
    pub(crate) workgroup_size: u32,
}

#[derive(Default)]
struct LostDevice {
    reason: Option<String>,
    reads: Vec<Weak<MapProgress>>,
}

/// Keep the first reason for a loss, and wake every read that is waiting.
fn report_lost(lost: &Mutex<LostDevice>, reason: &str) {
    let reads = {
        let mut lost = lock(lost);
        lost.reason.get_or_insert_with(|| reason.to_owned());
        std::mem::take(&mut lost.reads)
    };
    for read in reads.iter().filter_map(Weak::upgrade) {
        read.wake();
    }
}

/// A wgpu device and its queue, with error reporting.
pub(crate) struct GpuDevice {
    device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    /// Compiled pipelines, by the address of their shader source. The sources
    /// come from `include_str!`, so the addresses never change.
    pipelines: Mutex<HashMap<usize, CachedPipeline>>,
    /// All threads share the device's error scopes. This lock keeps the scopes
    /// of one thread from collecting another thread's errors. It is never held
    /// across an `await`.
    scopes: Mutex<()>,
    lost: Arc<Mutex<LostDevice>>,
    /// The size of one-dimensional workgroups on this device.
    pub(crate) workgroup_size: u32,
    /// Buffers created since the last submission.
    new_buffers: Mutex<Vec<wgpu::Buffer>>,
    #[cfg(test)]
    pub(crate) counts: Counts,
}

/// What the engine has done on its device. Every buffer, texture, and mapping
/// goes through `GpuDevice`, so these counts leave nothing out.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct Counts {
    /// Created, but not destroyed yet.
    pub(crate) live_buffers: std::sync::atomic::AtomicIsize,
    pub(crate) live_textures: std::sync::atomic::AtomicIsize,
    /// Buffers created with `MAP_READ`.
    pub(crate) readable_buffers: std::sync::atomic::AtomicIsize,
    /// Calls to `map_async`.
    pub(crate) mappings: std::sync::atomic::AtomicIsize,
    /// Buffers copied to the CPU.
    pub(crate) cpu_copies: std::sync::atomic::AtomicIsize,
}

/// Add to one of the counts, in tests only.
macro_rules! count {
    ($gpu:expr, $name:ident, $change:expr) => {
        #[cfg(test)]
        $gpu.counts
            .$name
            .fetch_add($change, std::sync::atomic::Ordering::SeqCst);
    };
}

impl Deref for GpuDevice {
    type Target = wgpu::Device;

    fn deref(&self) -> &wgpu::Device {
        &self.device
    }
}

impl GpuDevice {
    pub(crate) fn new(device: wgpu::Device, queue: wgpu::Queue) -> Arc<Self> {
        let workgroup_size = crate::gpu_limits::workgroup_size(&device.limits());
        let lost = Arc::new(Mutex::new(LostDevice::default()));
        // In a browser, wgpu 24 drops this callback before it can run. There, a
        // lost device rejects the buffer mapping instead (see `map_error`), and
        // the page reports the loss.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let lost = Arc::clone(&lost);
            device.set_device_lost_callback(move |reason, message| {
                // wgpu may hold its own locks here, so this only wakes readers.
                report_lost(&lost, format!("{reason:?} {message}").trim_end());
            });
        }
        Arc::new(Self {
            device,
            queue,
            pipelines: Mutex::default(),
            scopes: Mutex::default(),
            lost,
            workgroup_size,
            new_buffers: Mutex::default(),
            #[cfg(test)]
            counts: Counts::default(),
        })
    }

    /// Create a buffer. The next submission destroys it, unless that
    /// submission's result is read from it. Dropping a buffer is not enough,
    /// because a browser keeps its memory until JavaScript collects garbage.
    pub(crate) fn create_buffer(&self, desc: &wgpu::BufferDescriptor<'_>) -> wgpu::Buffer {
        let buffer = self.device.create_buffer(desc);
        lock(&self.new_buffers).push(buffer.clone());
        count!(self, live_buffers, 1);
        if desc.usage.contains(wgpu::BufferUsages::MAP_READ) {
            count!(self, readable_buffers, 1);
        }
        buffer
    }

    fn destroy_buffer(&self, buffer: &wgpu::Buffer) {
        buffer.destroy();
        count!(self, live_buffers, -1);
    }

    /// Destroy every new buffer, except the ones in `keep`. Work that was
    /// already submitted can still use them, and they are freed when it ends.
    fn destroy_new_buffers(&self, keep: &[wgpu::Buffer]) {
        for buffer in std::mem::take(&mut *lock(&self.new_buffers)) {
            if !keep.contains(&buffer) {
                self.destroy_buffer(&buffer);
            }
        }
    }

    /// Create a texture. The caller must pass it to `destroy_texture`.
    pub(crate) fn create_texture(&self, desc: &wgpu::TextureDescriptor<'_>) -> wgpu::Texture {
        count!(self, live_textures, 1);
        self.device.create_texture(desc)
    }

    pub(crate) fn destroy_texture(&self, texture: &wgpu::Texture) {
        texture.destroy();
        count!(self, live_textures, -1);
    }

    /// Create a buffer that holds `contents`.
    ///
    /// Unlike wgpu's function with the same name, this one does not map the
    /// buffer. If the buffer cannot be created, mapping it panics, even inside
    /// an error scope.
    pub(crate) fn create_buffer_init(
        &self,
        desc: &wgpu::util::BufferInitDescriptor<'_>,
    ) -> wgpu::Buffer {
        let buffer = self.create_buffer(&wgpu::BufferDescriptor {
            label: desc.label,
            size: desc.contents.len() as u64,
            usage: desc.usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !desc.contents.is_empty() {
            self.queue.write_buffer(&buffer, 0, desc.contents);
        }
        buffer
    }

    /// True if the GPU can use a buffer for its work that the CPU can also map.
    /// Browsers cannot.
    pub(crate) fn can_map_storage(&self) -> bool {
        self.device
            .features()
            .contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS)
    }

    /// Create a buffer that is already mapped. Returns `None` if that fails, or
    /// if the result is not known yet, because mapping the buffer would panic.
    pub(crate) fn create_mapped_buffer(
        &self,
        desc: &wgpu::BufferDescriptor<'_>,
    ) -> Option<wgpu::Buffer> {
        let (buffer, scopes) = self.with_scopes(|| {
            self.create_buffer(&wgpu::BufferDescriptor {
                mapped_at_creation: true,
                ..desc.clone()
            })
        });
        // On native, the scopes already have their result.
        let mut cx = Context::from_waker(Waker::noop());
        scopes
            .into_iter()
            .all(|mut scope| matches!(scope.as_mut().poll(&mut cx), Poll::Ready(None)))
            .then_some(buffer)
    }

    /// Get a compiled pipeline, or compile it with `compile`.
    pub(crate) fn pipeline(
        &self,
        shader_source: &'static str,
        compile: impl FnOnce() -> CachedPipeline,
    ) -> CachedPipeline {
        lock(&self.pipelines)
            .entry(shader_source.as_ptr() as usize)
            .or_insert_with(compile)
            .clone()
    }

    /// Run `work` inside one error scope of each type in `SCOPES`. The scopes are closed
    /// before this returns, in order from the cause of an error to its effects.
    /// For example, using a buffer that did not fit in memory is also a
    /// validation error.
    pub(crate) fn with_scopes<T>(&self, work: impl FnOnce() -> T) -> (T, Vec<ErrorScope>) {
        let scopes = OpenScopes::open(&self.device);
        let result = work();
        (result, scopes.close())
    }

    /// Run `submit`, which submits work that is not read back. `check` returns
    /// its errors.
    pub(crate) fn submit<T>(&self, submit: impl FnOnce() -> T) -> (T, Vec<ErrorScope>) {
        let _guard = lock(&self.scopes);
        self.with_scopes(|| {
            let result = submit();
            self.destroy_new_buffers(&[]);
            result
        })
    }

    /// Wait for the results of `scopes` without blocking. Return the first
    /// error, or the loss of the device.
    pub(crate) async fn check(&self, scopes: Vec<ErrorScope>) -> Result<(), GpuError> {
        let mut error = None;
        for scope in scopes {
            let found = scope.await;
            error = error.or(found);
        }
        if let Some(error) = error {
            // A pipeline that failed to compile must not be used again.
            lock(&self.pipelines).clear();
            return Err(self.explain(error));
        }
        self.lost_error().map_or(Ok(()), Err)
    }

    /// Run `submit`, which submits work and returns the buffers to read. Start
    /// to map those buffers, and collect every error on the way.
    pub(crate) fn submit_and_read(
        self: &Arc<Self>,
        submit: impl FnOnce() -> Vec<wgpu::Buffer>,
    ) -> PendingRead {
        let progress = Arc::new(MapProgress::default());
        {
            let mut lost = lock(&self.lost);
            lost.reads.retain(|read| read.strong_count() > 0);
            lost.reads.push(Arc::downgrade(&progress));
        }
        let _guard = lock(&self.scopes);
        let (buffers, scopes) = self.with_scopes(|| {
            let buffers = submit();
            self.destroy_new_buffers(&buffers);
            lock(&progress.state).remaining = buffers.len();
            for buffer in &buffers {
                let progress = Arc::clone(&progress);
                count!(self, mappings, 1);
                buffer
                    .slice(..)
                    .map_async(wgpu::MapMode::Read, move |result| {
                        progress.finish_one(result.is_ok());
                    });
            }
            buffers
        });
        PendingRead {
            gpu: Arc::clone(self),
            buffers,
            progress,
            scopes,
        }
    }

    pub(crate) fn report_lost(&self, reason: &str) {
        report_lost(&self.lost, reason);
    }

    pub(crate) fn lost_error(&self) -> Option<GpuError> {
        lock(&self.lost).reason.clone().map(GpuError::DeviceLost)
    }

    /// Turn an error from a scope into a `GpuError`.
    ///
    /// On native, wgpu reports work on a lost device as a validation error,
    /// often before it runs the lost-device callback. So after a validation
    /// error, this creates a small, valid buffer. Only a lost device rejects it.
    fn explain(&self, error: wgpu::Error) -> GpuError {
        if let Some(lost) = self.lost_error() {
            return lost;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let wgpu::Error::Validation { description, .. } = &error {
            let _guard = lock(&self.scopes);
            let (_, mut scopes) = self.with_scopes(|| {
                self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("lost device check"),
                    size: 4,
                    usage: wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
            // On native, the scope already has its result.
            let mut cx = Context::from_waker(Waker::noop());
            let validation = scopes.last_mut().map(|scope| scope.as_mut().poll(&mut cx));
            if let Some(Poll::Ready(Some(_))) = validation {
                return GpuError::DeviceLost(description.clone());
            }
        }
        error.into()
    }

    /// Run `call`, a wgpu call that panics if the device was lost. A panic
    /// becomes a lost-device error, or `error` if wgpu has not reported a loss.
    /// wgpu's browser backend does not panic here.
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    fn catch_panic<T>(
        &self,
        error: fn(String) -> GpuError,
        call: impl FnOnce() -> T,
    ) -> Result<T, GpuError> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(call)).map_err(|panic| {
                self.lost_error().unwrap_or_else(|| {
                    let message = panic
                        .downcast_ref::<String>()
                        .map(String::as_str)
                        .or_else(|| panic.downcast_ref::<&str>().copied());
                    error(message.unwrap_or("unknown error").to_owned())
                })
            })
        }
        #[cfg(target_arch = "wasm32")]
        Ok(call())
    }
}

/// Blocking calls. Browsers run GPU callbacks on their own, and their main
/// thread must not block.
#[cfg(not(target_arch = "wasm32"))]
impl GpuDevice {
    /// How long a blocking call waits for the GPU. wgpu limits each of its own
    /// waits to one minute.
    pub(crate) const WAIT_LIMIT: std::time::Duration = std::time::Duration::from_secs(300);

    /// Run the callbacks of finished work. With `Maintain::Wait`, first wait
    /// for the submitted work to finish.
    pub(crate) fn poll(&self, maintain: wgpu::Maintain) -> Result<(), GpuError> {
        self.catch_panic(GpuError::Internal, || {
            self.device.poll(maintain);
        })
    }

    /// Wait for `future` on this thread while this thread polls the device.
    pub(crate) fn block_on<T>(
        &self,
        future: impl Future<Output = Result<T, GpuError>>,
        limit: std::time::Duration,
    ) -> Result<T, GpuError> {
        struct Unpark(std::thread::Thread);
        impl std::task::Wake for Unpark {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }

        let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
        let mut cx = Context::from_waker(&waker);
        let mut future = std::pin::pin!(future);
        let start = std::time::Instant::now();
        loop {
            if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
                return result;
            }
            if start.elapsed() >= limit {
                return Err(GpuError::Timeout);
            }
            self.poll(wgpu::Maintain::Wait)?;
            // Usually the poll above has already woken this thread, so this
            // returns at once. If not, another thread's poll took the callback
            // and is about to run it.
            std::thread::park_timeout(std::time::Duration::from_millis(1));
        }
    }
}

/// Tracks the buffers that are being mapped.
#[derive(Default)]
struct MapProgress {
    state: Mutex<MapState>,
}

#[derive(Default)]
struct MapState {
    remaining: usize,
    failed: bool,
    waker: Option<Waker>,
}

impl MapProgress {
    fn finish_one(&self, ok: bool) {
        {
            let mut state = lock(&self.state);
            state.remaining -= 1;
            state.failed |= !ok;
        }
        self.wake();
    }

    fn wake(&self) {
        let waker = lock(&self.state).waker.take();
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// GPU work that was submitted, and whose results can be read once it finishes.
pub(crate) struct PendingRead {
    gpu: Arc<GpuDevice>,
    buffers: Vec<wgpu::Buffer>,
    progress: Arc<MapProgress>,
    scopes: Vec<ErrorScope>,
}

impl PendingRead {
    /// Return the contents of each buffer, in order. If anything went wrong
    /// since the work began, return the error.
    pub(crate) async fn read(mut self) -> Result<Vec<Vec<f32>>, GpuError> {
        let scopes = std::mem::take(&mut self.scopes);
        self.gpu.check(scopes).await?;
        std::future::poll_fn(|cx| self.poll_mapped(cx)).await?;
        // Nothing else destroys these buffers, so only a lost device can panic.
        self.gpu.catch_panic(GpuError::DeviceLost, || {
            let read = |buffer: &wgpu::Buffer| -> Vec<f32> {
                count!(self.gpu, cpu_copies, 1);
                let view = buffer.slice(..).get_mapped_range();
                bytemuck::cast_slice(&view).to_vec()
            };
            self.buffers.iter().map(read).collect()
        })
    }

    fn poll_mapped(&self, cx: &mut Context<'_>) -> Poll<Result<(), GpuError>> {
        let (remaining, failed) = {
            let mut state = lock(&self.progress.state);
            state.waker = Some(cx.waker().clone());
            (state.remaining, state.failed)
        };
        // The waker is already set, so if the device is lost after this check,
        // the callback wakes this task.
        if let Some(error) = self.gpu.lost_error() {
            Poll::Ready(Err(error))
        } else if failed {
            Poll::Ready(Err(Self::map_error()))
        } else if remaining == 0 {
            Poll::Ready(Ok(()))
        } else {
            Poll::Pending
        }
    }

    /// The error for a mapping that failed without an error in any scope.
    fn map_error() -> GpuError {
        // Nothing else unmaps or destroys these buffers. In a browser, that
        // leaves only a lost device, which WebGPU reports by rejecting the
        // mapping and not through an error scope.
        if cfg!(target_arch = "wasm32") {
            GpuError::DeviceLost("the browser stopped reading the result".into())
        } else {
            GpuError::Map
        }
    }
}

impl Drop for PendingRead {
    fn drop(&mut self) {
        // Nothing can read these buffers now, so an error here does not
        // matter. The scopes keep wgpu from treating it as fatal.
        let _guard = lock(&self.gpu.scopes);
        let _ = self.gpu.with_scopes(|| {
            for buffer in &self.buffers {
                buffer.unmap();
                self.gpu.destroy_buffer(buffer);
            }
        });
    }
}
