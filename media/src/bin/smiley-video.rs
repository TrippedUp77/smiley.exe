use anyhow::{Context, Result, bail, ensure};
use smiley::{
    library::*,
    properties::{CHANGED, PlaybackPrefs},
};
use smiley_media::*;
use windows::{
    Win32::{Media::MediaFoundation::*, System::Com::*},
    core::{BSTR, Interface, implement},
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
const MEDIA: u32 = WM_APP + 31;
#[implement(IMFMediaEngineNotify)]
struct Events(usize);
impl IMFMediaEngineNotify_Impl for Events_Impl {
    fn EventNotify(&self, event: u32, param1: usize, param2: u32) -> windows::core::Result<()> {
        unsafe {
            if event == MF_MEDIA_ENGINE_EVENT_NOTIFYSTABLESTATE.0 as u32 {
                windows_sys::Win32::System::Threading::SetEvent(param1 as _);
            } else {
                PostMessageW(self.0 as _, MEDIA, event as _, param2 as _);
            }
        }
        Ok(())
    }
}
use serde_json::json;
use windows::Win32::{
    Foundation::{HWND, RECT, S_OK},
    Graphics::{
        Direct3D::*,
        Direct3D11::*,
        Dxgi::{Common::*, *},
    },
};
#[path = "../filter.rs"]
mod filter;
struct Output {
    dev: ID3D11Device,
    context: ID3D11DeviceContext,
    filter: Option<filter::Filter>,
    chain: IDXGISwapChain,
    size: (u32, u32),
    src: MFVideoNormalizedRect,
    dst: RECT,
}
impl Output {
    fn new(h: HWND, attr: &IMFAttributes) -> Result<Self> {
        unsafe {
            let format = DXGI_FORMAT_B8G8R8A8_UNORM;
            let desc = DXGI_SWAP_CHAIN_DESC {
                BufferDesc: DXGI_MODE_DESC {
                    Width: 2,
                    Height: 2,
                    Format: format,
                    ..Default::default()
                },
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                OutputWindow: h,
                Windowed: true.into(),
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                ..Default::default()
            };
            let (mut device, mut swap) = (None, None);
            D3D11CreateDeviceAndSwapChain(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&desc),
                Some(&mut swap),
                Some(&mut device),
                None,
                None,
            )?;
            let dev = device.context("Missing Direct3D device")?;
            let _ = dev
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let mut token = 0;
            let mut manager = None;
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.context("No DXGI device manager")?;
            manager.ResetDevice(&dev, token)?;
            attr.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &manager)?;
            attr.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, format.0 as u32)?;
            Ok(Self {
                context: dev.GetImmediateContext()?,
                dev,
                filter: None,
                chain: swap.context("No video swap chain")?,
                size: (2, 2),
                src: Default::default(),
                dst: Default::default(),
            })
        }
    }
    fn layout(&mut self, p: &IMFMediaEngine, h: HWND, scale: i64) -> Result<()> {
        unsafe {
            let mut r = RECT::default();
            windows::Win32::UI::WindowsAndMessaging::GetClientRect(h, &mut r)?;
            let (w, h) = (r.right.max(2) as u32, r.bottom.max(2) as u32);
            if self.size != (w, h) {
                self.filter = None;
                self.chain
                    .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.size = (w, h);
            }
            let (mut x, mut y) = (0, 0);
            p.GetVideoAspectRatio(Some(&mut x), Some(&mut y))?;
            let ratio = (w as f32 * y.max(1) as f32) / (h as f32 * x.max(1) as f32);
            let mut src = MFVideoNormalizedRect {
                left: 0.,
                top: 0.,
                right: 1.,
                bottom: 1.,
            };
            if scale == 1 {
                src.left = (1. - ratio.min(1.)) / 2.;
                src.right = 1. - src.left;
                src.top = (1. - (1. / ratio).min(1.)) / 2.;
                src.bottom = 1. - src.top;
            } else if scale == 0 {
                r.top = (r.bottom as f32 * (1. - ratio.min(1.)) * 0.5).round() as i32;
                r.bottom -= r.top;
                r.left = (r.right as f32 * (1. - (1. / ratio).min(1.)) * 0.5).round() as i32;
                r.right -= r.left;
            }
            self.src = src;
            self.dst = r;
            Ok(())
        }
    }
    fn adjust(&mut self, values: &serde_json::Value) -> Result<()> {
        let levels = ["brightness", "saturation"]
            .map(|name| values[name].as_f64().unwrap_or(100.) as f32 / 100.);
        if levels == [1., 1.] {
            self.filter = None;
            return Ok(());
        }
        if self.filter.is_none() {
            self.filter = Some(filter::Filter::new(&self.dev, &self.chain, self.size)?);
        }
        if let Some(filter) = &self.filter {
            filter.update(&self.context, levels);
        }
        Ok(())
    }
    fn present(&self, p: &IMFMediaEngine) -> Result<bool> {
        unsafe {
            // The generated binding erases S_FALSE. Only S_OK means a new sample
            // is available. Leave the front buffer untouched while the decoder seeks.
            let mut pts = 0;
            let status = (p.vtable().OnVideoStreamTick)(p.as_raw(), &mut pts);
            if status != S_OK {
                if !p.IsSeeking().as_bool() {
                    status.ok()?;
                }
                return Ok(false);
            }
            let frame: ID3D11Texture2D = self.chain.GetBuffer(0)?;
            let black = MFARGB {
                rgbAlpha: 255,
                ..Default::default()
            };
            if let Err(err) = p.TransferVideoFrame(
                self.filter.as_ref().map_or(&frame, |f| &f.source),
                Some(&self.src),
                &self.dst,
                Some(&black),
            ) {
                if p.IsSeeking().as_bool() || p.IsEnded().as_bool() {
                    return Ok(false);
                }
                return Err(err.into());
            }
            if let Some(filter) = &self.filter {
                filter.draw(&self.context);
            }
            self.chain.Present(1, DXGI_PRESENT(0)).ok()?;
            Ok(true)
        }
    }
}
fn run() -> Result<()> {
    unsafe {
        let (h, item) = create("Video")?;
        MFStartup(MF_VERSION, 0)?;
        let cb: IMFMediaEngineNotify = Events(h as _).into();
        let fac: IMFMediaEngineClassFactory =
            CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        let mut attr = None;
        MFCreateAttributes(&mut attr, 3)?;
        let attr = attr.context("Missing media attributes")?;
        attr.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &cb)?;
        // Supplying a GPU manager and no playback HWND enables frame-server
        // mode. Only this swap chain can replace the wallpaper's pixels.
        let mut output = Output::new(HWND(h), &attr)?;
        let p = fac.CreateInstance(0, &attr)?;
        let ex: IMFMediaEngineEx = p.cast()?;
        p.SetMuted(true)?;
        p.SetSource(&BSTR::from(item.entry.to_string_lossy().as_ref()))?;
        let testing = std::env::var_os("SMILEY_TEST_WEB").is_some();
        let start = std::time::Instant::now();
        let mut events = vec![];
        let mut ready = false;
        let mut notified = false;
        let mut visible = false;
        let mut ended = false;
        let mut preferences = PlaybackPrefs::default();
        let result = pump(h, |msg| {
            match msg.message {
                MEDIA => {
                    let code = MF_MEDIA_ENGINE_EVENT(msg.wParam as i32);
                    if testing && events.len() < 100 {
                        let name = match code {
                            MF_MEDIA_ENGINE_EVENT_PLAYING => Some("play"),
                            MF_MEDIA_ENGINE_EVENT_ENDED => Some("end"),
                            MF_MEDIA_ENGINE_EVENT_SEEKING => Some("seek"),
                            MF_MEDIA_ENGINE_EVENT_PAUSE => Some("pause"),
                            MF_MEDIA_ENGINE_EVENT_RATECHANGE => Some("rate"),
                            _ => None,
                        };
                        if let Some(name) = name {
                            events.push(format!("{}:{name}", start.elapsed().as_millis()));
                            let _ = save("media-events.txt", events.join(",").as_bytes());
                        }
                    }
                    match code {
                        MF_MEDIA_ENGINE_EVENT_ERROR => bail!("Video error {:#x}", msg.lParam),
                        MF_MEDIA_ENGINE_EVENT_ENDED => {
                            KillTimer(h, 1);
                            ended = true;
                        }
                        MF_MEDIA_ENGINE_EVENT_CANPLAY if !ready => {
                            let mut low = 1.;
                            let mut high = 1.;
                            while low > 0.25 && ex.IsPlaybackRateSupported(low - 0.25).as_bool() {
                                low -= 0.25;
                            }
                            while high < 2. && ex.IsPlaybackRateSupported(high + 0.25).as_bool() {
                                high += 0.25;
                            }
                            save(
                                &format!("media-{}.json", item.id),
                                json!({"low":low,"high":high,"audio":p.HasAudio().as_bool()})
                                    .to_string()
                                    .as_bytes(),
                            )?;
                            ready = true;
                            PostMessageW(h, UPDATE, 0, 0);
                        }
                        _ => {}
                    }
                }
                UPDATE | CHANGED | WM_TIMER
                    if ready && (msg.message != WM_TIMER || msg.wParam == PREFERENCES_RETRY) =>
                {
                    let (sheet, retry) = preferences.refresh(&item)?;
                    preference_retry_timer(h, retry);
                    let values = &sheet.values;
                    let looping = values["loop"] == true;
                    p.SetLoop(looping)?;
                    let volume = values["volume"].as_f64().unwrap_or(0.) / 100.;
                    if p.HasAudio().as_bool() {
                        p.SetVolume(volume)?;
                        p.SetMuted(volume == 0.)?;
                    }
                    let speed = values["speed"].as_f64().unwrap_or(1.);
                    if (p.GetPlaybackRate() - speed).abs() > 0.001 {
                        p.SetDefaultPlaybackRate(speed)?;
                        p.SetPlaybackRate(speed)?;
                    }
                    let scale = values["scaling"].as_i64().unwrap_or(0);
                    output.layout(&p, HWND(h), scale)?;
                    output.adjust(values)?;
                    let show = IsWindowVisible(h) != 0;
                    if !show {
                        KillTimer(h, 1);
                        if visible && !ended {
                            p.Pause()?;
                        }
                    } else if !visible || ended && looping {
                        if ended && looping {
                            p.SetCurrentTime(0.)?;
                            ended = false;
                        }
                        if !ended {
                            p.Play()?;
                            ensure!(
                                SetTimer(h, 1, 15, None) != 0,
                                "Could not start video presentation"
                            );
                        }
                    }
                    visible = show;
                    if testing {
                        let s = output.src;
                        let _=save("video-test.txt",json!({"values":values,"aspect":i32::from(scale==0),"crop":[s.left,s.top,s.right,s.bottom],"rate":p.GetPlaybackRate(),"muted":p.GetMuted().as_bool()}).to_string().as_bytes());
                    }
                }
                WM_TIMER if visible && !ended && msg.wParam == 1 => {
                    let presented = output.present(&p)?;
                    if presented && !notified {
                        smiley::control::media_ready();
                        notified = true;
                    }
                }
                _ => {}
            }
            Ok(())
        });
        KillTimer(h, 1);
        let _ = p.Shutdown();
        drop(ex);
        drop(p);
        let _ = MFShutdown();
        result
    }
}
fn main() {
    finish(run(), "video-error.txt")
}
