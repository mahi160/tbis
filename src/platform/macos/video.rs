//! macOS surface (ADR-0001): an NSView with a CAMetalLayer below gpui's view. mpv renders with
//! OpenGL into an IOSurface-backed FBO; the same IOSurface is a Metal texture blitted onto the layer.
//! For an HDR file on an EDR display all three hold half floats (ADR-0008).

// NSOpenGL: only GL context route for mpv on macOS
#![allow(deprecated)]

use std::ffi::c_void;
use std::os::raw::{c_char, c_int, c_uint};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use libmpv_sys::mpv_render_context;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSOpenGLContext, NSOpenGLPFAAccelerated, NSOpenGLPFAColorSize,
    NSOpenGLPFADoubleBuffer, NSOpenGLPFAOpenGLProfile, NSOpenGLPixelFormat,
    NSOpenGLPixelFormatAttribute, NSOpenGLProfileVersion3_2Core, NSView, NSWindowOcclusionState,
    NSWindowOrderingMode,
};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_core_graphics::{CGColorSpace, kCGColorSpaceExtendedLinearDisplayP3};
use objc2_foundation::{NSRect, NSSize};
use objc2_io_surface::IOSurfaceRef;
use objc2_metal::{
    MTLBlitCommandEncoder, MTLCommandBuffer, MTLCommandBufferStatus, MTLCommandEncoder,
    MTLCommandQueue, MTLCreateSystemDefaultDevice, MTLDevice, MTLPixelFormat, MTLStorageMode,
    MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer, CATransaction};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};

use crate::mpv::{Extent, Handle, Phases, create_gl_render_context, render_gl};

/// mpv's `hwdec` option for this platform.
pub const HWDEC: &str = "auto-safe";

/// Whether the surface can move to another window (Picture-in-Picture).
pub const SUPPORTS_PIP: bool = true;

/// SDR reference white (BT.2408), which mpv's linear output calls 1.0.
const SDR_WHITE_NITS: f64 = 203.;

/// What the main thread asks of the render thread, and whether it could.
#[derive(Default)]
struct Hdr {
    wanted: AtomicBool,
    failed: AtomicBool,
}

/// Main-thread side: the view holding the video layer.
pub struct Surface {
    view: Retained<NSView>,
    hdr: Arc<Hdr>,
}

impl Surface {
    pub fn attach(
        window: &(impl HasWindowHandle + HasDisplayHandle),
    ) -> Result<(Self, Renderer), String> {
        let mtm = MainThreadMarker::new().ok_or("mpv surface must attach on the main thread")?;
        let view = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
        view.setWantsLayer(true);
        view.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        let layer = CAMetalLayer::new();
        set_output(&layer, false);
        layer.setFramebufferOnly(false); // blit target, not render target
        view.setLayer(Some(&layer));
        let hdr = Arc::<Hdr>::default();
        let mut this = Self {
            view,
            hdr: hdr.clone(),
        };
        this.move_to(window)?;
        Ok((
            this,
            Renderer {
                layer,
                gpu: None,
                timed_copy: None,
                hdr,
            },
        ))
    }

    /// Re-hosts the video under `window`'s gpui view; mpv and its layer carry on as is.
    pub fn move_to(
        &mut self,
        window: &(impl HasWindowHandle + HasDisplayHandle),
    ) -> Result<(), String> {
        let RawWindowHandle::AppKit(appkit) =
            window.window_handle().map_err(|e| e.to_string())?.as_raw()
        else {
            return Err("expected an AppKit window".into());
        };
        // SAFETY: gpui keeps its view alive as long as the window; non-owning borrow
        let gpui_view: &NSView = unsafe { &*(appkit.ns_view.as_ptr() as *const NSView) };
        let content_view = unsafe { gpui_view.superview() }.ok_or("gpui view has no superview")?;
        self.view.removeFromSuperview();
        self.view.setFrame(content_view.bounds());
        content_view.addSubview_positioned_relativeTo(
            &self.view,
            NSWindowOrderingMode::Below,
            Some(gpui_view),
        );
        Ok(())
    }

    /// The refresh rate mpv can time frames to: the screen's, if it is fixed and the
    /// window is on show. Otherwise 0, which leaves mpv on audio timing.
    pub fn refresh_rate(&self) -> f64 {
        let Some(window) = self.view.window() else {
            return 0.;
        };
        // nothing paces the frames of a hidden window
        if !window
            .occlusionState()
            .contains(NSWindowOcclusionState::Visible)
        {
            return 0.;
        }
        let Some(screen) = window.screen() else {
            return 0.;
        };
        let interval = screen.maximumRefreshInterval();
        // ProMotion and other variable screens follow the content by themselves
        if interval <= 0. || screen.minimumRefreshInterval() != interval {
            return 0.;
        }
        1. / interval
    }

    /// For an HDR file on a screen with extended range: asks for HDR output and returns
    /// the peak in nits the screen can show right now (macOS moves it with brightness).
    /// Otherwise `None`, and the output stays SDR.
    pub fn set_hdr(&mut self, hdr_file: bool) -> Option<f64> {
        let peak = (hdr_file && !self.hdr.failed.load(Ordering::Relaxed))
            .then(|| self.view.window()?.screen())
            .flatten()
            .filter(|screen| screen.maximumPotentialExtendedDynamicRangeColorComponentValue() > 1.)
            // the current value stays at 1 until HDR content is on screen
            .map(|screen| screen.maximumExtendedDynamicRangeColorComponentValue())
            .map(|headroom| headroom.max(1.) * SDR_WHITE_NITS);
        self.hdr.wanted.store(peak.is_some(), Ordering::Relaxed);
        peak
    }
}

/// Pixel format and colorspace of the video layer.
fn set_output(layer: &CAMetalLayer, hdr: bool) {
    layer.setWantsExtendedDynamicRangeContent(hdr);
    if hdr {
        layer.setPixelFormat(MTLPixelFormat::RGBA16Float);
        let linear = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceExtendedLinearDisplayP3 }));
        layer.setColorspace(linear.as_deref());
    } else {
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        // Match the UI's sRGB tagging instead of sending raw values to P3 displays.
        super::window::tag_srgb(layer);
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.view.removeFromSuperview();
    }
}

/// Render-thread side: GL context, Metal queue, current frame target.
pub struct Renderer {
    layer: Retained<CAMetalLayer>,
    gpu: Option<Gpu>,
    /// The last timed frame's copy, whose GPU time is read once it completes.
    timed_copy: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    hdr: Arc<Hdr>,
}

// only touched on render thread; CAMetalLayer drawable/size calls are thread-safe
unsafe impl Send for Renderer {}

struct Gpu {
    gl: Retained<NSOpenGLContext>,
    device: Retained<ProtocolObject<dyn MTLDevice>>,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
    target: Option<Target>,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        self.gl.makeCurrentContext(); // glDelete* in Target::drop need this context
        self.target = None;
    }
}

impl Renderer {
    pub fn init(&mut self, mpv: Handle) -> Result<*mut mpv_render_context, String> {
        let device = MTLCreateSystemDefaultDevice().ok_or("no Metal device")?;
        let queue = device.newCommandQueue().ok_or("no Metal command queue")?;
        self.layer.setDevice(Some(&device));

        let attrs: [NSOpenGLPixelFormatAttribute; 7] = [
            NSOpenGLPFAAccelerated,
            NSOpenGLPFAOpenGLProfile,
            NSOpenGLProfileVersion3_2Core,
            NSOpenGLPFAColorSize,
            32,
            NSOpenGLPFADoubleBuffer,
            0,
        ];
        let attrs_ptr =
            std::ptr::NonNull::new(attrs.as_ptr() as *mut NSOpenGLPixelFormatAttribute).unwrap();
        let pixel_format = unsafe {
            NSOpenGLPixelFormat::initWithAttributes(NSOpenGLPixelFormat::alloc(), attrs_ptr)
        }
        .ok_or("no accelerated OpenGL pixel format")?;
        let gl = NSOpenGLContext::initWithFormat_shareContext(
            NSOpenGLContext::alloc(),
            &pixel_format,
            None,
        )
        .ok_or("NSOpenGLContext creation failed")?;
        gl.makeCurrentContext();

        let ctx = create_gl_render_context(mpv, gl_get_proc_address, None)?;
        self.gpu = Some(Gpu {
            gl,
            device,
            queue,
            target: None,
        });
        Ok(ctx)
    }

    /// Draws current frame at `w`×`h` device pixels. Returns true if a frame was presented.
    /// `phases` gets mpv's GL render, waiting for a drawable, and the GPU time of the
    /// IOSurface -> drawable copy (of an earlier frame: its command buffer completes later).
    pub fn draw(
        &mut self,
        ctx: *mut mpv_render_context,
        extent: Extent,
        phases: Option<&mut Phases>,
    ) -> Result<bool, String> {
        let Extent {
            width: w,
            height: h,
            ..
        } = extent;
        let Some(gpu) = &mut self.gpu else {
            return Err("macOS renderer is not initialized".into());
        };
        gpu.gl.makeCurrentContext();
        let hdr = self.hdr.wanted.load(Ordering::Relaxed);
        let t = match &mut gpu.target {
            Some(t) if t.w == w && t.h == h && t.hdr == hdr => t,
            target => {
                *target = None; // free old GL objects first
                let mut made = make_target(&gpu.device, w, h, hdr);
                if hdr && let Err(err) = &made {
                    crate::log::write(&format!("video: no HDR target, staying SDR: {err}"));
                    self.hdr.failed.store(true, Ordering::Relaxed);
                    self.hdr.wanted.store(false, Ordering::Relaxed);
                    made = make_target(&gpu.device, w, h, false);
                }
                let made = made.map_err(|err| format!("mpv render target: {err}"))?;
                set_output(&self.layer, made.hdr);
                // this thread has no run loop to commit the layer's new settings
                CATransaction::flush();
                self.layer.setDrawableSize(NSSize::new(w as f64, h as f64));
                target.insert(made)
            }
        };

        let clock = || phases.is_some().then(Instant::now);
        let start = clock();
        unsafe {
            glBindFramebuffer(GL_FRAMEBUFFER, t.fbo);
            glViewport(0, 0, w, h);
        }
        if !render_gl(ctx, t.fbo as c_int, w, h, false) {
            return Ok(false);
        }
        unsafe { glFlush() }; // GL writes land before Metal reads same IOSurface
        let rendered = clock();

        let Some(drawable) = self.layer.nextDrawable() else {
            return Ok(false);
        };
        let got_drawable = clock();
        let Some(cmd) = gpu.queue.commandBuffer() else {
            return Ok(false);
        };
        let Some(blit) = cmd.blitCommandEncoder() else {
            return Ok(false);
        };
        unsafe { blit.copyFromTexture_toTexture(&t.metal_texture, &drawable.texture()) };
        blit.endEncoding();
        cmd.presentDrawable(drawable.as_ref());
        cmd.commit();
        if let (Some(phases), Some(start), Some(rendered), Some(got_drawable)) =
            (phases, start, rendered, got_drawable)
        {
            let ms = |d: Duration| d.as_secs_f64() * 1000.;
            phases.push(("mpv GL render", ms(rendered - start)));
            phases.push(("wait for drawable", ms(got_drawable - rendered)));
            if let Some(done) = self.timed_copy.replace(cmd)
                && done.status() == MTLCommandBufferStatus::Completed
            {
                let gpu_ms = (done.GPUEndTime() - done.GPUStartTime()) * 1000.;
                phases.push(("copy GPU", gpu_ms));
            }
        }
        Ok(true)
    }
}

// ---- hand-declared GL/CGL FFI: tiny frozen surface, not worth a GL crate ----
type GLenum = c_uint;
type GLuint = c_uint;
type GLint = c_int;
type GLsizei = c_int;

const GL_TEXTURE_RECTANGLE: GLenum = 0x84F5;
const GL_RGBA: GLenum = 0x1908;
const GL_BGRA: GLenum = 0x80E1;
const GL_UNSIGNED_INT_8_8_8_8_REV: GLenum = 0x8367;
const GL_RGBA16F: GLenum = 0x881A;
const GL_HALF_FLOAT: GLenum = 0x140B;
const GL_FRAMEBUFFER: GLenum = 0x8D40;
const GL_COLOR_ATTACHMENT0: GLenum = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: GLenum = 0x8CD5;
const GL_TEXTURE_MIN_FILTER: GLenum = 0x2801;
const GL_TEXTURE_MAG_FILTER: GLenum = 0x2800;
const GL_LINEAR: GLenum = 0x2601;

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLGetCurrentContext() -> *mut c_void;
    fn CGLTexImageIOSurface2D(
        ctx: *mut c_void,
        target: GLenum,
        internal_format: GLenum,
        width: GLsizei,
        height: GLsizei,
        format: GLenum,
        type_: GLenum,
        io_surface: *mut c_void,
        plane: GLuint,
    ) -> c_int;
    fn glGenTextures(n: GLsizei, textures: *mut GLuint);
    fn glDeleteTextures(n: GLsizei, textures: *const GLuint);
    fn glBindTexture(target: GLenum, texture: GLuint);
    fn glTexParameteri(target: GLenum, pname: GLenum, param: GLint);
    fn glGenFramebuffers(n: GLsizei, framebuffers: *mut GLuint);
    fn glDeleteFramebuffers(n: GLsizei, framebuffers: *const GLuint);
    fn glBindFramebuffer(target: GLenum, framebuffer: GLuint);
    fn glFramebufferTexture2D(
        target: GLenum,
        attachment: GLenum,
        textarget: GLenum,
        texture: GLuint,
        level: GLint,
    );
    fn glCheckFramebufferStatus(target: GLenum) -> GLenum;
    fn glViewport(x: GLint, y: GLint, width: GLsizei, height: GLsizei);
    fn glFlush();
}

unsafe extern "C" fn gl_get_proc_address(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    unsafe { libc::dlsym(libc::RTLD_DEFAULT, name) }
}

/// FBO + IOSurface + Metal texture for one frame size.
struct Target {
    w: i32,
    h: i32,
    hdr: bool,
    fbo: GLuint,
    gl_texture: GLuint,
    _io_surface: CFRetained<IOSurfaceRef>,
    metal_texture: Retained<ProtocolObject<dyn MTLTexture>>,
}

impl Drop for Target {
    fn drop(&mut self) {
        unsafe {
            glDeleteFramebuffers(1, &self.fbo);
            glDeleteTextures(1, &self.gl_texture);
        }
    }
}

fn make_target(
    device: &ProtocolObject<dyn MTLDevice>,
    w: i32,
    h: i32,
    hdr: bool,
) -> Result<Target, String> {
    let (bytes, surface_format, gl_internal, gl_format, gl_type, metal_format) = if hdr {
        (
            8,
            0x52476841, // 'RGhA'
            GL_RGBA16F,
            GL_RGBA,
            GL_HALF_FLOAT,
            MTLPixelFormat::RGBA16Float,
        )
    } else {
        (
            4,
            0x42475241, // 'BGRA'
            GL_RGBA,
            GL_BGRA,
            GL_UNSIGNED_INT_8_8_8_8_REV,
            MTLPixelFormat::BGRA8Unorm,
        )
    };
    // no IOSurfaceBytesPerRow: let IOSurface pick Metal's 16-byte-aligned stride
    let keys = [
        CFString::from_str("IOSurfaceWidth"),
        CFString::from_str("IOSurfaceHeight"),
        CFString::from_str("IOSurfaceBytesPerElement"),
        CFString::from_str("IOSurfacePixelFormat"),
    ];
    let values = [
        CFNumber::new_i32(w),
        CFNumber::new_i32(h),
        CFNumber::new_i32(bytes),
        CFNumber::new_i32(surface_format),
    ];
    let key_refs: Vec<&CFString> = keys.iter().map(|k| &**k).collect();
    let value_refs: Vec<&CFNumber> = values.iter().map(|v| &**v).collect();
    let dict: CFRetained<CFDictionary<CFString, CFNumber>> =
        CFDictionary::from_slices(&key_refs, &value_refs);
    let io_surface =
        unsafe { IOSurfaceRef::new(dict.as_ref()) }.ok_or("IOSurface creation failed")?;

    let mut gl_texture: GLuint = 0;
    let mut fbo: GLuint = 0;
    unsafe {
        glGenTextures(1, &mut gl_texture);
        glBindTexture(GL_TEXTURE_RECTANGLE, gl_texture);
        glTexParameteri(
            GL_TEXTURE_RECTANGLE,
            GL_TEXTURE_MIN_FILTER,
            GL_LINEAR as GLint,
        );
        glTexParameteri(
            GL_TEXTURE_RECTANGLE,
            GL_TEXTURE_MAG_FILTER,
            GL_LINEAR as GLint,
        );
        let rc = CGLTexImageIOSurface2D(
            CGLGetCurrentContext(),
            GL_TEXTURE_RECTANGLE,
            gl_internal,
            w,
            h,
            gl_format,
            gl_type,
            &*io_surface as *const IOSurfaceRef as *mut c_void,
            0,
        );
        if rc != 0 {
            glDeleteTextures(1, &gl_texture);
            return Err(format!("CGLTexImageIOSurface2D failed ({rc})"));
        }
        glGenFramebuffers(1, &mut fbo);
        glBindFramebuffer(GL_FRAMEBUFFER, fbo);
        glFramebufferTexture2D(
            GL_FRAMEBUFFER,
            GL_COLOR_ATTACHMENT0,
            GL_TEXTURE_RECTANGLE,
            gl_texture,
            0,
        );
        let status = glCheckFramebufferStatus(GL_FRAMEBUFFER);
        if status != GL_FRAMEBUFFER_COMPLETE {
            glDeleteFramebuffers(1, &fbo);
            glDeleteTextures(1, &gl_texture);
            return Err(format!("incomplete framebuffer (0x{status:x})"));
        }
    }

    let descriptor = MTLTextureDescriptor::new();
    descriptor.setPixelFormat(metal_format);
    unsafe {
        descriptor.setWidth(w as usize);
        descriptor.setHeight(h as usize);
    }
    descriptor.setStorageMode(MTLStorageMode::Shared); // required for IOSurface-backed texture
    descriptor.setUsage(MTLTextureUsage::ShaderRead);
    let Some(metal_texture) =
        device.newTextureWithDescriptor_iosurface_plane(&descriptor, &io_surface, 0)
    else {
        unsafe {
            glDeleteFramebuffers(1, &fbo);
            glDeleteTextures(1, &gl_texture);
        }
        return Err("Metal texture from IOSurface failed".into());
    };

    Ok(Target {
        w,
        h,
        hdr,
        fbo,
        gl_texture,
        _io_surface: io_surface,
        metal_texture,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mpv::bare;
    use libmpv_sys::{mpv_render_context_free, mpv_render_context_update};
    use objc2_io_surface::IOSurfaceLockOptions;

    /// Flat 400-nit PQ gray (10-bit luma 634).
    const PQ_400_NITS: &str = "av://lavfi:color=c=0xa6a6a6:s=64x64,format=yuv420p10le,\
        setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc";

    unsafe extern "C" {
        fn glFinish();
    }

    fn half(bits: u16) -> f32 {
        let (exponent, mantissa) = ((bits >> 10 & 0x1f) as i32, (bits & 0x3ff) as f32);
        let value = match exponent {
            0 => mantissa * 2f32.powi(-24),
            _ => (1. + mantissa / 1024.) * 2f32.powi(exponent - 15),
        };
        if bits & 0x8000 == 0 { value } else { -value }
    }

    /// Draws until the pixel read back settles on the current options.
    fn first_pixel(renderer: &mut Renderer, ctx: *mut mpv_render_context) -> [f32; 3] {
        let extent = Extent {
            width: 64,
            height: 64,
            scale: 1.,
        };
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(20));
            unsafe { mpv_render_context_update(ctx) };
            renderer.draw(ctx, extent, None).unwrap();
        }
        unsafe { glFinish() };
        let target = renderer.gpu.as_ref().unwrap().target.as_ref().unwrap();
        assert!(target.hdr, "fell back to the SDR target");
        let surface = &target._io_surface;
        unsafe { surface.lock(IOSurfaceLockOptions::ReadOnly, std::ptr::null_mut()) };
        let rgba = unsafe { surface.base_address().cast::<[u16; 4]>().read() };
        unsafe { surface.unlock(IOSurfaceLockOptions::ReadOnly, std::ptr::null_mut()) };
        [half(rgba[0]), half(rgba[1]), half(rgba[2])]
    }

    /// ADR-0008's two hardware questions: GL renders into the half-float IOSurface, and
    /// mpv's linear output calls SDR white (203 nits) 1.0.
    #[test]
    #[ignore = "needs a GPU: cargo test --release -- --ignored hdr_target"]
    fn hdr_target_holds_light_above_sdr_white() {
        let mpv = bare::create();
        let layer = CAMetalLayer::new();
        layer.setFramebufferOnly(false);
        let hdr = Arc::<Hdr>::default();
        hdr.wanted.store(true, Ordering::Relaxed);
        let mut renderer = Renderer {
            layer,
            gpu: None,
            timed_copy: None,
            hdr,
        };
        let ctx = renderer.init(mpv).unwrap();
        let before = bare::HDR_OPTION_NAMES.map(|name| bare::get(mpv, name));
        bare::set_hdr_options(mpv, 10_000.); // nothing to tone-map
        bare::load(mpv, PQ_400_NITS);

        let exact = first_pixel(&mut renderer, ctx);
        bare::set_hdr_options(mpv, 2. * SDR_WHITE_NITS);
        let mapped = first_pixel(&mut renderer, ctx);

        // what follow_display puts back for SDR must be accepted
        for (name, value) in bare::HDR_OPTION_NAMES.iter().zip(&before) {
            bare::set(mpv, name, value);
        }
        assert_eq!(
            bare::HDR_OPTION_NAMES.map(|name| bare::get(mpv, name)),
            before
        );

        unsafe { mpv_render_context_free(ctx) };
        drop(renderer);
        bare::destroy(mpv);

        println!("400 nits: {exact:?}; into 2x headroom: {mapped:?}; restored {before:?}");
        for channel in exact {
            assert!((channel - 400. / 203.).abs() < 0.1, "{exact:?}");
        }
        for channel in mapped {
            assert!(channel > 1. && channel <= 2.01, "{mapped:?}");
        }
    }
}
