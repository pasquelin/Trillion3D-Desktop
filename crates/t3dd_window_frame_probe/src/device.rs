//! The graphics card and the swap chain: Direct3D 12, a flip swap chain of the window or of a
//! visual, and the reading of when each image was shown.

use crate::window::{Window, failed, signed, size_of_u32};
use crate::{Area, Buttons, Facts, Mode, ProbeError, Request, Surface};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_CPU_DESCRIPTOR_HANDLE,
    D3D12_DESCRIPTOR_HEAP_DESC, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, D3D12_FENCE_FLAG_NONE,
    D3D12_RESOURCE_BARRIER, D3D12_RESOURCE_BARRIER_0, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
    D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_STATE_PRESENT,
    D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATES, D3D12_RESOURCE_TRANSITION_BARRIER,
    D3D12CreateDevice, ID3D12CommandAllocator, ID3D12CommandList, ID3D12CommandQueue,
    ID3D12DescriptorHeap, ID3D12Device, ID3D12Fence, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDesktopDevice, IDCompositionTarget,
    IDCompositionVisual2,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_CREATE_FACTORY_FLAGS,
    DXGI_FEATURE_PRESENT_ALLOW_TEARING, DXGI_FRAME_PRESENTATION_MODE_COMPOSED,
    DXGI_FRAME_PRESENTATION_MODE_COMPOSITION_FAILURE, DXGI_FRAME_PRESENTATION_MODE_OVERLAY,
    DXGI_FRAME_STATISTICS, DXGI_FRAME_STATISTICS_MEDIA, DXGI_MWA_NO_ALT_ENTER, DXGI_PRESENT,
    DXGI_PRESENT_ALLOW_TEARING, DXGI_SCALING_NONE, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter1, IDXGIFactory5, IDXGIOutput, IDXGIOutput3,
    IDXGIOutput6, IDXGISwapChain1, IDXGISwapChain3, IDXGISwapChainMedia,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObjectEx};
use windows::core::{BOOL, Interface};

/// Fixed (format): the format of the images presented, one of those every flip swap chain takes.
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
/// Fixed (format): the parts of a colour: red, green, blue, alpha.
const CHANNELS: usize = 4;
/// Fixed (format): the vendor and the device of the program of Windows that draws where no card
/// does. The system leaves its flag of a program unset when it is the first adapter.
const BASIC_RENDER_DRIVER: (u32, u32) = (0x1414, 0x8c);
/// Fixed (structure): the steps of grey the content goes through, so that no image is that of
/// before.
const CONTENT_STEPS: u16 = 64;
/// Fixed (structure): the share of the full light the steps of the content stay under.
const CONTENT_LIGHT: f32 = 0.5;
/// Fixed (structure): the colour of the header, opaque.
const HEADER_COLOR: [f32; CHANNELS] = [0.1, 0.2, 0.6, 1.0];
/// Fixed (structure): the colours of the three drawn buttons, opaque.
const BUTTON_COLORS: [[f32; CHANNELS]; 3] = [
    [0.2, 0.8, 0.2, 1.0],
    [0.8, 0.8, 0.2, 1.0],
    [0.8, 0.2, 0.2, 1.0],
];
/// Fixed (structure): no colour and no alpha: what lies under the image shows.
const HOLE_COLOR: [f32; CHANNELS] = [0.0; CHANNELS];

/// A handle of the system, closed when it goes.
struct Handle(HANDLE);

impl Handle {
    /// Waits until the handle is signalled, `limit_ms` at most.
    fn wait(&self, step: &'static str, limit_ms: u32) -> Result<(), ProbeError> {
        // SAFETY: the handle is open while `self` lives.
        let state = unsafe { WaitForSingleObjectEx(self.0, limit_ms, false) };
        if state == WAIT_OBJECT_0 {
            Ok(())
        } else {
            Err(ProbeError {
                step,
                message: format!("not signalled after {limit_ms} ms ({})", state.0),
            })
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle is open and nothing uses it after.
        let _closed = unsafe { CloseHandle(self.0) };
    }
}

/// One image of the swap chain, and what draws into it.
struct Buffer {
    resource: ID3D12Resource,
    view: D3D12_CPU_DESCRIPTOR_HANDLE,
    allocator: ID3D12CommandAllocator,
    /// The value of the fence at the end of its last drawing.
    drawn_at: u64,
}

/// What the system said of the last image shown.
pub struct Shown {
    /// The number of that image, that of `GetLastPresentCount` after its present.
    pub image: u32,
    /// The refreshes between the one that showed it and the one the clock was read at; none when
    /// the system says them in the other order.
    pub refreshes_since: Option<u32>,
    /// The clock at the refresh it was read at, in ticks.
    pub clock: i64,
    /// How it was shown, when the swap chain says it.
    pub mode: Option<Mode>,
}

/// The card and the swap chain of one window. The fields go in their order: the swap chain
/// before what it hangs from.
pub struct Device {
    opened: Handle,
    buffers: Vec<Buffer>,
    /// The reading that also says how an image was shown, where the swap chain gives it.
    media: Option<IDXGISwapChainMedia>,
    swap_chain: IDXGISwapChain3,
    _tree: Option<Tree>,
    _views: ID3D12DescriptorHeap,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    fence_reached: Handle,
    fence_value: u64,
    queue: ID3D12CommandQueue,
    _device: ID3D12Device,
    window: (i32, i32),
    header_height: i32,
    /// The drawn buttons, or the hole of those of the system, with their colours.
    patches: Vec<(RECT, [f32; CHANNELS])>,
    sync_interval: u32,
    present_flags: DXGI_PRESENT,
    wait_limit_ms: u32,
}

/// The visual that holds the swap chain, and what ties it to the window.
struct Tree {
    _visual: IDCompositionVisual2,
    _target: IDCompositionTarget,
    _device: IDCompositionDesktopDevice,
}

impl Device {
    /// The card, its swap chain in `window`, and what the machine offers.
    pub fn new(request: &Request, window: &Window) -> Result<(Self, Facts), ProbeError> {
        // SAFETY: the call takes no memory of ours.
        let factory: IDXGIFactory5 =
            unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS::default()) }
                .map_err(failed("CreateDXGIFactory2"))?;
        // SAFETY: the factory is held; the first adapter is the one of the main screen.
        let adapter = unsafe { factory.EnumAdapters1(0) }.map_err(failed("EnumAdapters1"))?;
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: the adapter is held and `device` lives through the call.
        unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &raw mut device) }
            .map_err(failed("D3D12CreateDevice"))?;
        let device = device.ok_or_else(|| ProbeError {
            step: "D3D12CreateDevice",
            message: "no device".to_owned(),
        })?;
        let queue_kind = D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            ..Default::default()
        };
        // SAFETY: the description lives through the call.
        let queue: ID3D12CommandQueue = unsafe { device.CreateCommandQueue(&raw const queue_kind) }
            .map_err(failed("CreateCommandQueue"))?;
        let tearing_offered = tearing_offered(&factory);
        if request.tearing && !tearing_offered {
            return Err(ProbeError {
                step: "tearing",
                message: "the system does not offer it".to_owned(),
            });
        }
        let facts = facts(&adapter, &device, tearing_offered, window)?;
        let (swap_chain, tree) = swap_chain(request, window, &factory, &queue)?;
        // SAFETY: the swap chain is held and was made with the flag of the wait.
        unsafe { swap_chain.SetMaximumFrameLatency(request.frame_latency) }
            .map_err(failed("SetMaximumFrameLatency"))?;
        // SAFETY: as above; the handle is ours to close.
        let opened = Handle(unsafe { swap_chain.GetFrameLatencyWaitableObject() });
        let (views, buffers) = buffers(request, &device, &swap_chain)?;
        let first = buffers.first().ok_or_else(|| ProbeError {
            step: "buffers",
            message: "none asked".to_owned(),
        })?;
        // SAFETY: the allocator is held and records nothing else.
        let list: ID3D12GraphicsCommandList = unsafe {
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &first.allocator, None)
        }
        .map_err(failed("CreateCommandList"))?;
        // SAFETY: the list was made just above, open.
        unsafe { list.Close() }.map_err(failed("Close"))?;
        // SAFETY: the call takes no memory of ours.
        let fence: ID3D12Fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }
            .map_err(failed("CreateFence"))?;
        // SAFETY: no attribute and no name: the event is of this process alone.
        let event =
            unsafe { CreateEventW(None, false, false, None) }.map_err(failed("CreateEventW"))?;
        let media = swap_chain.cast::<IDXGISwapChainMedia>().ok();
        let (width, height) = window.size();
        let made = Self {
            opened,
            buffers,
            media,
            swap_chain,
            _tree: tree,
            _views: views,
            list,
            fence,
            fence_reached: Handle(event),
            fence_value: 0,
            queue,
            _device: device,
            window: (signed(width)?, signed(height)?),
            header_height: signed(request.header_height)?,
            patches: Vec::new(),
            sync_interval: u32::from(!request.tearing),
            present_flags: if request.tearing {
                DXGI_PRESENT_ALLOW_TEARING
            } else {
                DXGI_PRESENT::default()
            },
            wait_limit_ms: request.wait_limit_ms,
        };
        Ok((made, facts))
    }

    /// Draws the three buttons, each `width` pixels wide, at the right of the header.
    pub fn draw_buttons(&mut self, width: i32) {
        let (mut right, height) = (self.window.0, self.header_height);
        self.patches = BUTTON_COLORS
            .iter()
            .rev()
            .map(|color| {
                let place = RECT {
                    left: right - width,
                    top: 0,
                    right,
                    bottom: height,
                };
                right -= width;
                (place, *color)
            })
            .collect();
    }

    /// Leaves the image transparent over `area`, where the system draws its buttons.
    pub fn open_hole(&mut self, area: Area) {
        let place = RECT {
            left: area.left,
            top: area.top,
            right: area.right,
            bottom: area.bottom,
        };
        self.patches = vec![(place, HOLE_COLOR)];
    }

    /// Waits until the system takes a new image.
    pub fn wait(&self) -> Result<(), ProbeError> {
        self.opened
            .wait("the wait of the swap chain", self.wait_limit_ms)
    }

    /// Draws image `number` into the next buffer.
    pub fn draw(&mut self, number: u32) -> Result<usize, ProbeError> {
        // SAFETY: the swap chain is held.
        let index = unsafe { self.swap_chain.GetCurrentBackBufferIndex() } as usize;
        let (drawn_at, allocator, view, resource) = match self.buffers.get(index) {
            Some(buffer) => (
                buffer.drawn_at,
                buffer.allocator.clone(),
                buffer.view,
                buffer.resource.clone(),
            ),
            None => {
                return Err(ProbeError {
                    step: "GetCurrentBackBufferIndex",
                    message: format!("no buffer {index}"),
                });
            }
        };
        self.wait_drawn(drawn_at)?;
        // SAFETY: the card is past the last list of this allocator: the wait above.
        unsafe { allocator.Reset() }.map_err(failed("Reset of the allocator"))?;
        // SAFETY: the list is closed, and the allocator free.
        unsafe { self.list.Reset(&allocator, None) }.map_err(failed("Reset of the list"))?;
        self.turn(
            &resource,
            D3D12_RESOURCE_STATE_PRESENT,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );
        let step = u16::try_from(number % u32::from(CONTENT_STEPS)).unwrap_or_default();
        let light = CONTENT_LIGHT * f32::from(step) / f32::from(CONTENT_STEPS);
        self.clear(view, [light, light, light, 1.0], None);
        let header = RECT {
            left: 0,
            top: 0,
            right: self.window.0,
            bottom: self.header_height,
        };
        self.clear(view, HEADER_COLOR, Some(header));
        for (place, color) in &self.patches {
            self.clear(view, *color, Some(*place));
        }
        self.turn(
            &resource,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PRESENT,
        );
        // SAFETY: the list is open and every resource it names is held.
        unsafe { self.list.Close() }.map_err(failed("Close"))?;
        let list: ID3D12CommandList = self.list.cast().map_err(failed("ID3D12CommandList"))?;
        // SAFETY: the list is closed; its resources and its allocator outlive the card's reading,
        // which the fence below marks.
        unsafe { self.queue.ExecuteCommandLists(&[Some(list)]) };
        Ok(index)
    }

    /// Presents the image drawn, buffer `index`.
    pub fn present(&mut self, index: usize) -> Result<u32, ProbeError> {
        // SAFETY: the swap chain is held, its buffer back in the state of a present.
        let presented = unsafe {
            self.swap_chain
                .Present(self.sync_interval, self.present_flags)
        };
        // Before the answer is read: the list is on the card even when the present is refused, and
        // `drop` waits for the fence before it frees what the list names.
        self.fence_value += 1;
        // SAFETY: the queue and the fence are held, of the same device.
        unsafe { self.queue.Signal(&self.fence, self.fence_value) }.map_err(failed("Signal"))?;
        if let Some(buffer) = self.buffers.get_mut(index) {
            buffer.drawn_at = self.fence_value;
        }
        presented.ok().map_err(failed("Present"))?;
        // SAFETY: the swap chain is held.
        unsafe { self.swap_chain.GetLastPresentCount() }.map_err(failed("GetLastPresentCount"))
    }

    /// What the system says of the last image shown; none while it says nothing.
    pub fn shown(&self) -> Option<Shown> {
        let mut read = DXGI_FRAME_STATISTICS::default();
        // SAFETY: the swap chain is held and `read` lives through the call.
        unsafe { self.swap_chain.GetFrameStatistics(&raw mut read) }.ok()?;
        (read.SyncQPCTime != 0).then(|| Shown {
            image: read.PresentCount,
            refreshes_since: read.SyncRefreshCount.checked_sub(read.PresentRefreshCount),
            clock: read.SyncQPCTime,
            mode: self.mode(),
        })
    }

    /// Why the system says of no image that it was shown.
    pub fn unread(&self) -> String {
        let mut read = DXGI_FRAME_STATISTICS::default();
        // SAFETY: the swap chain is held and `read` lives through the call.
        match unsafe { self.swap_chain.GetFrameStatistics(&raw mut read) } {
            Ok(()) => format!("GetFrameStatistics gives no known image: {read:?}"),
            Err(error) => format!("GetFrameStatistics: {error}"),
        }
    }

    /// How the system says it shows the images; none where the swap chain does not say it.
    fn mode(&self) -> Option<Mode> {
        let mut read = DXGI_FRAME_STATISTICS_MEDIA::default();
        // SAFETY: the swap chain is held and `read` lives through the call.
        unsafe { self.media.as_ref()?.GetFrameStatisticsMedia(&raw mut read) }.ok()?;
        Some(match read.CompositionMode {
            DXGI_FRAME_PRESENTATION_MODE_COMPOSED => Mode::Composed,
            DXGI_FRAME_PRESENTATION_MODE_OVERLAY => Mode::Overlay,
            DXGI_FRAME_PRESENTATION_MODE_COMPOSITION_FAILURE => Mode::Failed,
            _ => Mode::Unnamed,
        })
    }

    /// Waits until the card reached `value` of the fence.
    fn wait_drawn(&self, value: u64) -> Result<(), ProbeError> {
        // SAFETY: the fence is held.
        if unsafe { self.fence.GetCompletedValue() } >= value {
            return Ok(());
        }
        // SAFETY: the fence and the event are held.
        unsafe { self.fence.SetEventOnCompletion(value, self.fence_reached.0) }
            .map_err(failed("SetEventOnCompletion"))?;
        self.fence_reached
            .wait("the wait of the card", self.wait_limit_ms)
    }

    /// Records the passage of `resource` from one state to another.
    fn turn(
        &self,
        resource: &ID3D12Resource,
        before: D3D12_RESOURCE_STATES,
        after: D3D12_RESOURCE_STATES,
    ) {
        let barrier = D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: ManuallyDrop::new(Some(resource.clone())),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: before,
                    StateAfter: after,
                }),
            },
            ..Default::default()
        };
        let barriers = [barrier];
        // SAFETY: the list is open, the resource held, and the states those it goes through.
        unsafe { self.list.ResourceBarrier(&barriers) };
        let [barrier] = barriers;
        // SAFETY: the barrier was written above as a transition.
        let transition = unsafe { barrier.Anonymous.Transition };
        drop(ManuallyDrop::into_inner(
            ManuallyDrop::into_inner(transition).pResource,
        ));
    }

    /// Records a clear of `place`, or of the whole image.
    fn clear(
        &self,
        view: D3D12_CPU_DESCRIPTOR_HANDLE,
        color: [f32; CHANNELS],
        place: Option<RECT>,
    ) {
        let places = place.map(|place| [place]);
        // SAFETY: the list is open and `view` is that of the buffer in the state of a target; the
        // rectangles live through the call.
        unsafe {
            self.list.ClearRenderTargetView(
                view,
                &color,
                places.as_ref().map(<[RECT; 1]>::as_slice),
            )
        };
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // The card must be past every list before the buffers go, that of an image drawn and never
        // presented too: a new value of the fence comes after them all. An error leaves nothing to
        // wait for.
        self.fence_value += 1;
        // SAFETY: the queue and the fence are held, of the same device.
        if unsafe { self.queue.Signal(&self.fence, self.fence_value) }.is_ok() {
            let _finished = self.wait_drawn(self.fence_value);
        }
    }
}

/// Whether the system presents without waiting for the refresh.
fn tearing_offered(factory: &IDXGIFactory5) -> bool {
    let mut offered = BOOL::default();
    // SAFETY: the answer of this feature is a `BOOL`; `offered` lives through the call and its own
    // size is given.
    unsafe {
        factory.CheckFeatureSupport(
            DXGI_FEATURE_PRESENT_ALLOW_TEARING,
            (&raw mut offered).cast::<c_void>(),
            size_of_u32::<BOOL>(),
        )
    }
    .is_ok()
        && offered.as_bool()
}

/// What the card and its first screen are and offer.
fn facts(
    adapter: &IDXGIAdapter1,
    device: &ID3D12Device,
    tearing_offered: bool,
    window: &Window,
) -> Result<Facts, ProbeError> {
    // SAFETY: the adapter is held.
    let card = unsafe { adapter.GetDesc1() }.map_err(failed("GetDesc1"))?;
    let name: Vec<u16> = card
        .Description
        .iter()
        .copied()
        .take_while(|unit| *unit != 0)
        .collect();
    // SAFETY: the adapter is held; a card with no screen answers with an error.
    let output: Option<IDXGIOutput> = unsafe { adapter.EnumOutputs(0) }.ok();
    let hardware_composition = output
        .as_ref()
        .and_then(|output| output.cast::<IDXGIOutput6>().ok())
        .and_then(|output| {
            // SAFETY: the output is held.
            unsafe { output.CheckHardwareCompositionSupport() }.ok()
        });
    let overlay = output
        .as_ref()
        .and_then(|output| output.cast::<IDXGIOutput3>().ok())
        .and_then(|output| {
            // SAFETY: the output and the device are held.
            unsafe { output.CheckOverlaySupport(FORMAT, device) }.ok()
        });
    Ok(Facts {
        adapter: String::from_utf16_lossy(&name),
        adapter_is_software: card.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0.cast_unsigned() != 0
            || (card.VendorId, card.DeviceId) == BASIC_RENDER_DRIVER,
        has_output: output.is_some(),
        hardware_composition,
        overlay,
        tearing_offered,
        window: window.size(),
        caption_buttons: None,
    })
}

/// The swap chain of `request`, in the window or in a visual of it.
fn swap_chain(
    request: &Request,
    window: &Window,
    factory: &IDXGIFactory5,
    queue: &ID3D12CommandQueue,
) -> Result<(IDXGISwapChain3, Option<Tree>), ProbeError> {
    let (width, height) = window.size();
    let mut flags = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0;
    if request.tearing {
        flags |= DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0;
    }
    let description = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: FORMAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: request.buffers,
        Scaling: if request.surface == Surface::Window {
            DXGI_SCALING_NONE
        } else {
            DXGI_SCALING_STRETCH
        },
        SwapEffect: if request.discard {
            DXGI_SWAP_EFFECT_FLIP_DISCARD
        } else {
            DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL
        },
        AlphaMode: if request.surface == Surface::TransparentVisual {
            DXGI_ALPHA_MODE_PREMULTIPLIED
        } else {
            DXGI_ALPHA_MODE_IGNORE
        },
        Flags: flags.cast_unsigned(),
        ..Default::default()
    };
    if request.surface == Surface::Window {
        // SAFETY: the queue is held, the window open, the description alive through the call.
        let made: IDXGISwapChain1 = unsafe {
            factory.CreateSwapChainForHwnd(
                queue,
                window.handle(),
                &raw const description,
                None,
                None,
            )
        }
        .map_err(failed("CreateSwapChainForHwnd"))?;
        // SAFETY: the window is open.
        unsafe { factory.MakeWindowAssociation(window.handle(), DXGI_MWA_NO_ALT_ENTER) }
            .map_err(failed("MakeWindowAssociation"))?;
        return Ok((made.cast().map_err(failed("IDXGISwapChain3"))?, None));
    }
    // SAFETY: the queue is held, the description alive through the call.
    let made: IDXGISwapChain1 =
        unsafe { factory.CreateSwapChainForComposition(queue, &raw const description, None) }
            .map_err(failed("CreateSwapChainForComposition"))?;
    // SAFETY: no device of drawing: the visual only holds the swap chain.
    let composition: IDCompositionDesktopDevice =
        unsafe { DCompositionCreateDevice2(None) }.map_err(failed("DCompositionCreateDevice2"))?;
    // SAFETY: the window is open and of this process.
    let target = unsafe { composition.CreateTargetForHwnd(window.handle(), true) }
        .map_err(failed("CreateTargetForHwnd"))?;
    // SAFETY: the device is held.
    let visual = unsafe { composition.CreateVisual() }.map_err(failed("CreateVisual"))?;
    // SAFETY: the visual and the swap chain are held.
    unsafe { visual.SetContent(&made) }.map_err(failed("SetContent"))?;
    // SAFETY: the target and the visual are held, of the same device.
    unsafe { target.SetRoot(&visual) }.map_err(failed("SetRoot"))?;
    // SAFETY: the device is held.
    unsafe { composition.Commit() }.map_err(failed("Commit"))?;
    let tree = Tree {
        _visual: visual,
        _target: target,
        _device: composition,
    };
    Ok((made.cast().map_err(failed("IDXGISwapChain3"))?, Some(tree)))
}

/// The buffers of the swap chain, each with its view and its allocator.
fn buffers(
    request: &Request,
    device: &ID3D12Device,
    swap_chain: &IDXGISwapChain3,
) -> Result<(ID3D12DescriptorHeap, Vec<Buffer>), ProbeError> {
    let kind = D3D12_DESCRIPTOR_HEAP_DESC {
        Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
        NumDescriptors: request.buffers,
        ..Default::default()
    };
    // SAFETY: the description lives through the call.
    let views: ID3D12DescriptorHeap = unsafe { device.CreateDescriptorHeap(&raw const kind) }
        .map_err(failed("CreateDescriptorHeap"))?;
    // SAFETY: the heap is held.
    let mut view = unsafe { views.GetCPUDescriptorHandleForHeapStart() };
    // SAFETY: the device is held.
    let step =
        unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) } as usize;
    let mut made = Vec::new();
    for index in 0..request.buffers {
        // SAFETY: the swap chain is held and has `buffers` buffers.
        let resource: ID3D12Resource =
            unsafe { swap_chain.GetBuffer(index) }.map_err(failed("GetBuffer"))?;
        // SAFETY: the view is one of the `buffers` places of the heap.
        unsafe { device.CreateRenderTargetView(&resource, None, view) };
        // SAFETY: the device is held.
        let allocator: ID3D12CommandAllocator =
            unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
                .map_err(failed("CreateCommandAllocator"))?;
        made.push(Buffer {
            resource,
            view,
            allocator,
            drawn_at: 0,
        });
        view.ptr += step;
    }
    Ok((views, made))
}

/// Prepares the buttons of `request` in the image of `device`.
pub fn place_buttons(
    request: &Request,
    device: &mut Device,
    caption_buttons: Option<Area>,
) -> Result<(), ProbeError> {
    match request.buttons {
        Buttons::Absent => {}
        Buttons::Drawn => device.draw_buttons(signed(request.button_width)?),
        Buttons::System => device.open_hole(caption_buttons.ok_or_else(|| ProbeError {
            step: "DWMWA_CAPTION_BUTTON_BOUNDS",
            message: "the system gives no area for its caption buttons".to_owned(),
        })?),
    }
    Ok(())
}
