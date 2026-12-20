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
pub mod buffers;
/// Firefox's late GPU callbacks, hurried by empty submits.
pub mod kick;
pub mod pipelines;
pub mod recovery;
/// What the renderer asks of a GPU: every device's limits and features.
pub mod requirements;
pub mod timer;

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
