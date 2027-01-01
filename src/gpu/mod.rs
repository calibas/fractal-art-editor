/// The app's window and its surface; WASI (wasm/python) has no window.
#[cfg(not(target_os = "wasi"))]
pub mod device;
/// WASI's stand-in: what code shared with the app asks of the app's
/// device, which pyfae does not have. Its absence broke the WASI build
/// once the lost-device and resumable-window code began asking
/// (c8c6e865, ce0644ca).
#[cfg(target_os = "wasi")]
pub mod device {
    /// No app device, so none lost.
    pub fn lost_pending() -> bool {
        false
    }
    /// Asked only in a browser.
    pub fn apple_gpu() -> bool {
        false
    }
}
pub mod activity;
/// Previews and the like, drawn off the window's thread.
pub mod background;
pub mod buffers;
/// Firefox's late GPU callbacks, hurried by empty submits.
pub mod kick;
pub mod pipelines;
pub mod recovery;
/// What the renderer asks of a GPU: every device's limits and features.
pub mod requirements;
pub mod timer;

/// Whether the next device opened says what it is ([`announce_device`]).
#[cfg(not(target_arch = "wasm32"))]
static ANNOUNCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Print the device the renders run on once it is open: what the
/// command-line exports do, where nothing else says whether it is the
/// graphics card or a software renderer.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn announce_device() {
    ANNOUNCE.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A device of `adapter` was opened for a render.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn opened(adapter: &wgpu::Adapter) {
    if ANNOUNCE.swap(false, std::sync::atomic::Ordering::Relaxed) {
        let info = adapter.get_info();
        let software = if info.device_type == wgpu::DeviceType::Cpu { " -- a software renderer, on the processor: slow" } else { "" };
        println!("Rendering on: {} ({:?}){software}", info.name, info.backend);
    }
}

/// A device of the adapter's own, for an export off the window's: what
/// the CLI renders on, the app's background export of a terrain, which on
/// the window's device would hold the window for minutes, and what draws
/// its previews ([`background`]).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn headless_device() -> Result<(wgpu::Device, wgpu::Queue), String> {
    // Create headless GPU instance
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });

    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        })
        .await
        .map_err(|e| format!("Failed to find adapter: {:?}", e))?;

    // The renderer's limits and features (`gpu::requirements`): the
    // adapter's own buffer and texture sizes, which 4K+ histograms and 8K+
    // pictures need past WebGPU's floors.
    let limits = requirements::limits(&adapter.limits());
    let required_features = requirements::features(adapter.features(), requirements::APP_OPTIONAL);

    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("Headless Device"),
            required_features,
            required_limits: limits,
            memory_hints: wgpu::MemoryHints::Performance,
            experimental_features: Default::default(),
            trace: Default::default(),
        })
        .await
        .map_err(|e| format!("Failed to create a device: {e}"))?;
    opened(&adapter);
    Ok((device, queue))
}

/// Until the GPU has done the work submitted so far: a blocking poll on
/// the desktop; in a browser, which cannot block, a future the queue's
/// done callback completes, so the page's event loop runs meanwhile --
/// the readbacks and timings a progressive renderer waits on land then.
pub async fn settled(device: &wgpu::Device, queue: &wgpu::Queue) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = queue;
        let _ = device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = device;
        // Firefox answers on its 100 ms timer unless kicked (`kick`).
        let _kick = kick::hold(queue);
        let (tx, rx) = futures::channel::oneshot::channel();
        queue.on_submitted_work_done(move || {
            let _ = tx.send(());
        });
        let _ = rx.await;
    }
}
