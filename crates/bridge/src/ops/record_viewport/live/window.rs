//! Windows Graphics Capture for one Blender HWND. Only the camera
//! rectangle leaves GPU memory. Never open a monitor or desktop capture session.

use anyhow::{Context, Result, ensure};
use windows::{
    Graphics::{
        Capture::*,
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{BOOL, HMODULE, HWND, LPARAM, POINT, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
            Dxgi::{Common::*, IDXGIDevice},
            Gdi::ClientToScreen,
        },
        System::{
            Performance::*,
            WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop},
        },
        UI::WindowsAndMessaging::*,
    },
    core::{Interface, factory},
};
pub fn now() -> Result<i64> {
    let (mut t, mut hz) = (0, 0);
    // SAFETY: both pointers are writable and correctly aligned.
    unsafe {
        QueryPerformanceCounter(&mut t)?;
        QueryPerformanceFrequency(&mut hz)?;
    }
    Ok((t as i128 * 10_000_000 / hz as i128) as i64)
}
pub struct Camera {
    hwnd: HWND,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    ctx: ID3D11DeviceContext,
    stage: ID3D11Texture2D,
    size: (i32, i32),
    source: (usize, usize),
    pub adapter: String,
}
impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}
struct Selection {
    w: i32,
    h: i32,
    matches: Vec<HWND>,
}
unsafe extern "system" fn select(hwnd: HWND, param: LPARAM) -> BOOL {
    // SAFETY: EnumWindows runs synchronously with a pointer to our own stack selection.
    unsafe {
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) != 0
            && pid == std::process::id()
            && IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
        {
            let s = &mut *(param.0 as *mut Selection);
            let mut r = RECT::default();
            if GetClientRect(hwnd, &mut r).is_ok() && (r.right, r.bottom) == (s.w, s.h) {
                s.matches.push(hwnd);
            }
        }
    }
    BOOL(1)
}
impl Camera {
    pub fn open(w: i32, h: i32, source: (usize, usize)) -> Result<Self> {
        // SAFETY: match exactly one window in this Blender process, never another app.
        // D3D11 output objects are owned COM wrappers, allocated for the session.
        unsafe {
            let mut s = Selection {
                w,
                h,
                matches: vec![],
            };
            EnumWindows(Some(select), LPARAM((&mut s as *mut Selection) as isize))?;
            ensure!(
                s.matches.len() == 1,
                "Expected one visible Blender window {w}x{h}, found {}",
                s.matches.len()
            );
            let hwnd = s.matches[0];
            let interop: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>()?;
            let item: GraphicsCaptureItem = interop.CreateForWindow(hwnd)?;
            let size = item.Size()?;
            ensure!(
                size.Width >= source.0 as i32 && size.Height >= source.1 as i32,
                "Blender window too small"
            );
            let (mut d, mut c) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d),
                None,
                Some(&mut c),
            )?;
            let dev = d.context("No D3D device")?;
            let ctx = c.context("No D3D context")?;
            let dx: IDXGIDevice = dev.cast()?;
            let desc = dx.GetAdapter()?.GetDesc()?;
            let adapter = String::from_utf16_lossy(&desc.Description)
                .trim_end_matches('\0')
                .to_owned();
            let device: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dx)?.cast()?;
            let mut stage = None;
            dev.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: source.0 as u32,
                    Height: source.1 as u32,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut stage),
            )?;
            let stage = stage.context("No staging texture")?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &device,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                3,
                size,
            )?;
            let session = pool.CreateCaptureSession(&item)?;
            session.SetIsCursorCaptureEnabled(false)?;
            session.StartCapture()?;
            Ok(Self {
                hwnd,
                session,
                pool,
                ctx,
                stage,
                size: (size.Width, size.Height),
                source,
                adapter,
            })
        }
    }
    pub fn camera(&self, x: i32, y: i32, w: i32, h: i32, since: i64) -> Result<Option<Vec<u8>>> {
        // SAFETY: match window and texture sizes before cropping. Copy mapped rows
        // within RowPitch, unmap before releasing the texture and WGC frame.
        unsafe {
            ensure!(
                !IsIconic(self.hwnd).as_bool(),
                "Blender minimized during recording"
            );
            let source = self.source;
            let mut client = RECT::default();
            GetClientRect(self.hwnd, &mut client)?;
            ensure!(
                (client.right, client.bottom) == (w, h)
                    && x >= 0
                    && y >= 0
                    && x + source.0 as i32 <= w
                    && y + source.1 as i32 <= h,
                "Blender camera rectangle changed"
            );
            let mut origin = POINT::default();
            ClientToScreen(self.hwnd, &mut origin).ok()?;
            let mut bounds = RECT::default();
            DwmGetWindowAttribute(
                self.hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut bounds as *mut RECT).cast(),
                std::mem::size_of::<RECT>() as u32,
            )?;
            let (left, top) = (x + origin.x - bounds.left, y + origin.y - bounds.top);
            let (right, bottom) = (left + source.0 as i32, top + source.1 as i32);
            ensure!(
                left >= 0 && top >= 0 && right <= self.size.0 && bottom <= self.size.1,
                "Camera outside GPU surface"
            );
            let mut newest = None;
            for _ in 0..3 {
                let frame = match self.pool.TryGetNextFrame() {
                    Ok(f) => f,
                    Err(e) if e.code().0 == 0x80004003u32 as i32 || e.code().0 == 0 => break,
                    Err(e) => return Err(e.into()),
                };
                if frame.SystemRelativeTime()?.Duration >= since {
                    newest = Some(frame);
                }
            }
            let Some(frame) = newest else { return Ok(None) };
            let size = frame.ContentSize()?;
            ensure!(
                (size.Width, size.Height) == self.size,
                "Window resized during capture"
            );
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let texture: ID3D11Texture2D = access.GetInterface()?;
            let area = D3D11_BOX {
                left: left as u32,
                top: top as u32,
                right: right as u32,
                bottom: bottom as u32,
                front: 0,
                back: 1,
            };
            self.ctx
                .CopySubresourceRegion(&self.stage, 0, 0, 0, 0, &texture, 0, Some(&area));
            let mut bytes = vec![0u8; source.0 * source.1 * 4];
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx
                .Map(&self.stage, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for (i, dst) in bytes.chunks_exact_mut(source.0 * 4).rev().enumerate() {
                let src = std::slice::from_raw_parts(
                    mapped.pData.cast::<u8>().add(i * mapped.RowPitch as usize),
                    source.0 * 4,
                );
                dst.copy_from_slice(src);
                for px in dst.chunks_exact_mut(4) {
                    px.swap(0, 2);
                    px[3] = 255;
                }
            }
            self.ctx.Unmap(&self.stage, 0);
            frame.Close()?;
            Ok(Some(bytes))
        }
    }
}
