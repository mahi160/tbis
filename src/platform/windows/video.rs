//! Windows surface (ADR-0007): a D3D11 swap chain on a DirectComposition visual beneath
//! gpui's. mpv renders through its D3D11 render API straight into the backbuffer and
//! decodes on the same device.

use libmpv_sys::{mpv_render_context, mpv_render_context_free};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::{Common::*, *};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::IsIconic;
use windows::core::Interface;

use crate::mpv::{self, Extent, Handle};

pub const HWDEC: &str = "d3d11va,d3d11va-copy,no";

/// Whether the surface can move to another window (Picture-in-Picture).
pub const SUPPORTS_PIP: bool = false;

pub struct Surface;

impl Surface {
    pub fn attach(
        window: &(impl HasWindowHandle + HasDisplayHandle),
    ) -> Result<(Self, Renderer), String> {
        let hwnd = super::hwnd(window)?;
        Ok((
            Self,
            Renderer {
                hwnd,
                runtime: None,
            },
        ))
    }

    pub fn move_to(&mut self, _: &(impl HasWindowHandle + HasDisplayHandle)) -> Result<(), String> {
        Err("Picture-in-Picture is not implemented on Windows".into())
    }

    /// Unknown here; mpv stays on audio timing.
    pub fn refresh_rate(&self) -> f64 {
        0.
    }

    /// No HDR output here; mpv tone-maps to SDR.
    pub fn set_hdr(&mut self, _: bool) -> Option<f64> {
        None
    }
}

/// The window's target beneath gpui's, which is the topmost one. A window holds only one
/// of each, so this fails if gpui ever takes this one.
fn target_beneath_gpui(
    device: &IDCompositionDevice,
    hwnd: HWND,
) -> Result<IDCompositionTarget, String> {
    unsafe { device.CreateTargetForHwnd(hwnd, false) }.map_err(|e| e.to_string())
}

/// Self-test: a gpui window leaves the video its target. Needs no GPU.
pub fn check_target(window: &impl HasWindowHandle) -> Result<(), String> {
    let device: IDCompositionDevice =
        unsafe { DCompositionCreateDevice(None::<&IDXGIDevice>) }.map_err(|e| e.to_string())?;
    target_beneath_gpui(&device, super::hwnd(window)?).map(drop)
}

/// Self-test: libmpv renders a frame through D3D11. WARP, so a runner without a GPU can.
pub fn check_renderer(mpv: Handle) -> Result<(), String> {
    let _apartment = Apartment::new()?;
    let device = create_device(D3D_DRIVER_TYPE_WARP)?;
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 16,
        Height: 16,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    };
    let mut texture = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(|e| e.to_string())?;
    let texture = texture.ok_or("CreateTexture2D returned no texture")?;
    let ctx = mpv::create_d3d11_render_context(mpv, device.as_raw())?;
    let drawn = mpv::render_d3d11(ctx, texture.as_raw());
    unsafe { mpv_render_context_free(ctx) };
    if drawn {
        Ok(())
    } else {
        Err("mpv D3D11 rendering failed".into())
    }
}

fn create_device(driver: D3D_DRIVER_TYPE) -> Result<ID3D11Device, String> {
    let mut device = None;
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    }
    .map_err(|e| e.to_string())?;
    device.ok_or_else(|| "D3D11CreateDevice returned no device".into())
}

pub struct Renderer {
    hwnd: HWND,
    runtime: Option<Runtime>,
}

// Only moved into the render thread before init; all GPU objects are created and dropped
// there. HWND is borrowed, not owned: Mpv joins rendering before Surface drops; the caller
// must keep the gpui window alive through Mpv teardown.
unsafe impl Send for Renderer {}

impl Renderer {
    pub fn init(&mut self, mpv: Handle) -> Result<*mut mpv_render_context, String> {
        let runtime = Runtime::new(self.hwnd)?;
        let ctx = mpv::create_d3d11_render_context(mpv, runtime.device.as_raw())?;
        self.runtime = Some(runtime);
        Ok(ctx)
    }

    /// No per-phase timings here: `Phases` stays empty.
    pub fn draw(
        &mut self,
        ctx: *mut mpv_render_context,
        extent: Extent,
        _: Option<&mut mpv::Phases>,
    ) -> Result<bool, String> {
        if unsafe { IsIconic(self.hwnd) }.as_bool() {
            mpv::skip_frame(ctx);
            return Ok(false);
        }
        match &mut self.runtime {
            Some(runtime) => runtime.draw(ctx, extent),
            None => Err("Windows renderer is not initialized".into()),
        }
        .map_err(|error| {
            format!("Windows video failed; close and reopen the player to retry: {error}")
        })
    }
}

struct Apartment;

impl Apartment {
    fn new() -> Result<Self, String> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(|e| e.to_string())?;
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

// field order is drop order: the COM apartment goes last
struct Runtime {
    composition: Composition,
    context: ID3D11DeviceContext,
    device: ID3D11Device,
    _apartment: Apartment,
    extent: Extent,
}

struct Composition {
    target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    device: IDCompositionDevice,
    swapchain: IDXGISwapChain1,
}

impl Drop for Composition {
    fn drop(&mut self) {
        unsafe {
            let _ = self.target.SetRoot(None);
            let _ = self.device.Commit();
        }
    }
}

impl Runtime {
    fn new(hwnd: HWND) -> Result<Self, String> {
        let apartment = Apartment::new()?;
        let device = create_device(D3D_DRIVER_TYPE_HARDWARE)?;
        let context = unsafe { device.GetImmediateContext() }.map_err(|e| e.to_string())?;
        let dxgi: IDXGIDevice = device.cast().map_err(|e| e.to_string())?;
        let adapter = unsafe { dxgi.GetAdapter() }.map_err(|e| e.to_string())?;
        // logged first: the first thing any playback report needs
        let name = unsafe { adapter.GetDesc() }.map_or_else(
            |_| "unknown".into(),
            |desc| {
                let text = &desc.Description;
                let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
                String::from_utf16_lossy(&text[..end])
            },
        );
        crate::log::write(&format!("windows video: D3D adapter {name}"));
        let factory: IDXGIFactory2 = unsafe { adapter.GetParent() }.map_err(|e| e.to_string())?;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: 1,
            Height: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        let swapchain = unsafe { factory.CreateSwapChainForComposition(&device, &desc, None) }
            .map_err(|e| e.to_string())?;
        let composition_device: IDCompositionDevice =
            unsafe { DCompositionCreateDevice(&dxgi) }.map_err(|e| e.to_string())?;
        let target = target_beneath_gpui(&composition_device, hwnd)?;
        let visual = unsafe { composition_device.CreateVisual() }.map_err(|e| e.to_string())?;
        let composition = Composition {
            target,
            _visual: visual,
            device: composition_device,
            swapchain,
        };
        unsafe {
            composition
                ._visual
                .SetContent(&composition.swapchain)
                .map_err(|e| e.to_string())?;
            composition
                .target
                .SetRoot(&composition._visual)
                .map_err(|e| e.to_string())?;
            composition.device.Commit().map_err(|e| e.to_string())?;
        }
        Ok(Self {
            composition,
            context,
            device,
            _apartment: apartment,
            extent: Extent::default(),
        })
    }

    fn draw(&mut self, ctx: *mut mpv_render_context, extent: Extent) -> Result<bool, String> {
        unsafe { self.device.GetDeviceRemovedReason() }.map_err(|e| e.to_string())?;
        if self.extent.width != extent.width || self.extent.height != extent.height {
            unsafe {
                // ResizeBuffers fails while anything still refers to a backbuffer
                self.context.ClearState();
                self.context.Flush();
                self.composition.swapchain.ResizeBuffers(
                    2,
                    extent.width as u32,
                    extent.height as u32,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG::default(),
                )
            }
            .map_err(|e| e.to_string())?;
            self.extent = extent;
        }
        let backbuffer: ID3D11Texture2D =
            unsafe { self.composition.swapchain.GetBuffer(0) }.map_err(|e| e.to_string())?;
        if !mpv::render_d3d11(ctx, backbuffer.as_raw()) {
            return Err("mpv D3D11 rendering failed".into());
        }
        unsafe {
            self.composition
                .swapchain
                .Present(1, DXGI_PRESENT::default())
        }
        .ok()
        .map_err(|e| e.to_string())?;
        Ok(true)
    }
}
