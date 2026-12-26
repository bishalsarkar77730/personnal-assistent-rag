use std::time::Duration;

use anyhow::{Context, Result, anyhow, ensure};
use windows::Win32::Foundation::{E_ACCESSDENIED, HMODULE, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, IDXGIAdapter1, IDXGIFactory1, IDXGIOutput1,
    IDXGIOutputDuplication,
};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::UI::WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetCursorInfo};
use windows::core::{BOOL, Interface};

use crate::desk::Area;
use crate::system::Canvas;

const WIDEST: usize = 2560;

pub fn monitors() -> Vec<Area> {
    unsafe extern "system" fn add(_: HMONITOR, _: HDC, rect: *mut RECT, list: LPARAM) -> BOOL {
        let (list, rect) = unsafe { (&mut *(list.0 as *mut Vec<Area>), *rect) };
        list.push(Area { x: rect.left, y: rect.top, width: rect.right - rect.left, height: rect.bottom - rect.top });
        true.into()
    }
    let mut list: Vec<Area> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize)) };
    list.sort_by_key(|a| ((a.x, a.y) != (0, 0), a.x, a.y));
    list
}

pub fn cursor(area: Area, shrink: usize) -> Option<(i16, i16)> {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    unsafe { GetCursorInfo(&mut info) }.ok()?;
    let POINT { x, y } = info.ptScreenPos;
    let (x, y) = (x - area.x, y - area.y);
    let inside = (0..area.width).contains(&x) && (0..area.height).contains(&y);
    let scale = |v: i32| i16::try_from(v / shrink as i32).unwrap_or(i16::MAX);
    (inside && info.flags == CURSOR_SHOWING).then(|| (scale(x), scale(y)))
}

struct Fast {
    context: ID3D11DeviceContext,
    copies: IDXGIOutputDuplication,
    staging: ID3D11Texture2D,
}

pub struct Screen {
    pub area: Area,
    pub width: usize,
    pub height: usize,
    pub shrink: usize,
    pub pixels: Vec<u8>,
    fast: Option<Fast>,
}

impl Screen {
    pub fn open(area: Area) -> Result<Self> {
        ensure!(area.width > 0 && area.height > 0, "no screen is connected");
        let shrink = (area.width as usize).div_ceil(WIDEST).max(1);
        let (width, height) = (area.width as usize / shrink, area.height as usize / shrink);
        let fast = match Fast::open(area) {
            Ok(fast) => Some(fast),
            Err(e) if e.downcast_ref::<windows::core::Error>().is_some_and(|e| e.code() == E_ACCESSDENIED) => return Err(e),
            Err(e) => {
                tracing::info!(reason = %format!("{e:#}"), "using the plain screen reader");
                None
            }
        };
        let mut screen = Self { area, width, height, shrink, pixels: vec![0; width * height * 4], fast };
        let canvas = Canvas::of_screen(area.x, area.y, area.width, area.height)?;
        screen.keep(canvas.bytes(), area.width as usize * 4);
        Ok(screen)
    }

    pub fn refresh(&mut self, wait: Duration) -> Result<bool> {
        let area = self.area;
        let Some(fast) = self.fast.take() else {
            std::thread::sleep(wait);
            let canvas = Canvas::of_screen(area.x, area.y, area.width, area.height)?;
            self.keep(canvas.bytes(), area.width as usize * 4);
            return Ok(true);
        };
        let changed = fast.next(wait, |bytes, stride| self.keep(bytes, stride))?;
        self.fast = Some(fast);
        Ok(changed)
    }

    fn keep(&mut self, bytes: &[u8], stride: usize) {
        let row = self.width * 4;
        if self.shrink == 1 {
            for (mine, theirs) in self.pixels.chunks_exact_mut(row).zip(bytes.chunks(stride)) {
                mine.copy_from_slice(&theirs[..row]);
            }
            return;
        }
        let k = self.shrink;
        for (y, line) in self.pixels.chunks_exact_mut(row).enumerate() {
            for (x, out) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let mut sum = [0u32; 4];
                for dy in 0..k {
                    let from = (y * k + dy) * stride + x * k * 4;
                    for pixel in bytes[from..from + k * 4].as_chunks::<4>().0 {
                        for (s, v) in sum.iter_mut().zip(pixel) {
                            *s += u32::from(*v);
                        }
                    }
                }
                *out = sum.map(|s| (s / (k * k) as u32) as u8);
            }
        }
    }
}

impl Fast {
    fn open(area: Area) -> Result<Self> {
        let (adapter, output) = find(area)?;
        let (mut device, mut context) = (None::<ID3D11Device>, None::<ID3D11DeviceContext>);
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let (device, context) = (device.context("no graphics device")?, context.context("no graphics device")?);
        let copies = unsafe { output.DuplicateOutput(&device) }?;
        let mut details = D3D11_TEXTURE2D_DESC {
            Width: area.width as u32,
            Height: area.height as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        details.SampleDesc.Count = 1;
        let mut staging = None;
        unsafe { device.CreateTexture2D(&details, None, Some(&mut staging)) }?;
        Ok(Self { context, copies, staging: staging.context("not enough graphics memory")? })
    }

    fn next(&self, wait: Duration, keep: impl FnOnce(&[u8], usize)) -> Result<bool> {
        let mut about = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut picture = None;
        match unsafe { self.copies.AcquireNextFrame(wait.as_millis() as u32, &mut about, &mut picture) } {
            Ok(()) => {}
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
            Err(e) => return Err(e.into()),
        }
        let drawn = about.LastPresentTime != 0;
        let copied = if drawn {
            picture.context("no picture").and_then(|p| Ok(p.cast::<ID3D11Texture2D>()?)).map(|texture| unsafe {
                self.context.CopyResource(&self.staging, &texture);
            })
        } else {
            Ok(())
        };
        unsafe { self.copies.ReleaseFrame() }?;
        copied?;
        if !drawn {
            return Ok(false);
        }
        let mut details = D3D11_TEXTURE2D_DESC::default();
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.staging.GetDesc(&mut details);
            self.context.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let stride = mapped.RowPitch as usize;
            let length = stride * (details.Height as usize - 1) + details.Width as usize * 4;
            keep(std::slice::from_raw_parts(mapped.pData.cast::<u8>(), length), stride);
            self.context.Unmap(&self.staging, 0);
        }
        Ok(true)
    }
}

fn find(area: Area) -> Result<(IDXGIAdapter1, IDXGIOutput1)> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }?;
    for adapter in (0..).map_while(|i| unsafe { factory.EnumAdapters1(i) }.ok()) {
        for output in (0..).map_while(|i| unsafe { adapter.EnumOutputs(i) }.ok()) {
            let about = unsafe { output.GetDesc() }?;
            let at = about.DesktopCoordinates;
            let same = (at.left, at.top, at.right - at.left, at.bottom - at.top) == (area.x, area.y, area.width, area.height);
            if same && about.AttachedToDesktop.as_bool() {
                ensure!([DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED].contains(&about.Rotation), "the screen is turned");
                return Ok((adapter, output.cast()?));
            }
        }
    }
    Err(anyhow!("no graphics card shows this screen"))
}
