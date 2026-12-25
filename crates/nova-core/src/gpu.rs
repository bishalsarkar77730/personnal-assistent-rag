use std::sync::LazyLock;

use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};

const ENOUGH_MEMORY: usize = 3 << 30;

static CARD: LazyLock<Option<String>> = LazyLock::new(find);

pub fn card() -> Option<&'static str> {
    CARD.as_deref()
}

fn find() -> Option<String> {
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.ok()?;
    (0..16).map_while(|n| unsafe { factory.EnumAdapters1(n) }.ok()).find_map(|adapter| {
        let about = unsafe { adapter.GetDesc1() }.ok()?;
        let software = about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
        if software || about.DedicatedVideoMemory < ENOUGH_MEMORY {
            return None;
        }
        let end = about.Description.iter().position(|c| *c == 0).unwrap_or(about.Description.len());
        Some(String::from_utf16_lossy(&about.Description[..end]).trim().to_string())
    })
}
