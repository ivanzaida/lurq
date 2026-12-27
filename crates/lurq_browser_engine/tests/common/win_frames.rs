use std::{
  os::windows::io::AsRawHandle,
  sync::{Arc, Mutex},
};

use lurq_browser_engine::{Frame, Lease};
use windows::{
  Win32::{
    Foundation::{HANDLE, HMODULE},
    Graphics::{
      Direct3D::D3D_DRIVER_TYPE_HARDWARE,
      Direct3D11::*,
      Dxgi::{
        Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
        IDXGIDevice,
      },
    },
  },
  core::Interface,
};

pub struct Card {
  pub adapter: (u32, i32),
  device: ID3D11Device,
  context: ID3D11DeviceContext,
  opened: Mutex<Opened>,
}

#[derive(Default)]
struct Opened {
  textures: Vec<ID3D11Texture2D>,
  fence: Option<ID3D11Fence>,
}

#[derive(Clone)]
pub struct Shown {
  pub size: (u32, u32),
  texture: ID3D11Texture2D,
  fence: ID3D11Fence,
  ready: u64,
  _lease: Arc<Lease>,
}

impl Shown {
  pub fn is_ready(&self) -> bool {
    (unsafe { self.fence.GetCompletedValue() }) >= self.ready
  }
}

impl Card {
  pub fn new() -> Self {
    unsafe {
      let (mut device, mut context) = (None, None);
      D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        HMODULE::default(),
        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        Some(&mut context),
      )
      .unwrap();
      let device: ID3D11Device = device.unwrap();
      let luid = device
        .cast::<IDXGIDevice>()
        .unwrap()
        .GetAdapter()
        .unwrap()
        .GetDesc()
        .unwrap()
        .AdapterLuid;
      let context = context.unwrap();
      let _ = context
        .cast::<ID3D11Multithread>()
        .unwrap()
        .SetMultithreadProtected(true);
      Self {
        adapter: (luid.LowPart, luid.HighPart),
        device,
        context,
        opened: Mutex::default(),
      }
    }
  }

  pub fn colors(&self, frame: &Shown, points: &[(u32, u32)]) -> Vec<[u8; 3]> {
    unsafe {
      let mut staging = None;
      let like = D3D11_TEXTURE2D_DESC {
        Width: points.len() as u32,
        Height: 1,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
      };
      self.device.CreateTexture2D(&like, None, Some(&mut staging)).unwrap();
      let staging = staging.unwrap();
      for (index, (x, y)) in points.iter().enumerate() {
        let part = D3D11_BOX {
          left: *x,
          top: *y,
          front: 0,
          right: x + 1,
          bottom: y + 1,
          back: 1,
        };
        self
          .context
          .CopySubresourceRegion(&staging, 0, index as u32, 0, 0, &frame.texture, 0, Some(&part));
      }
      let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
      self
        .context
        .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
        .unwrap();
      let bytes = std::slice::from_raw_parts(mapped.pData.cast::<[u8; 4]>(), points.len()).to_vec();
      self.context.Unmap(&staging, 0);
      bytes
        .into_iter()
        .map(|[blue, green, red, _]| [red, green, blue])
        .collect()
    }
  }

  pub fn opens(&self, frame: Frame) -> Shown {
    let mut opened = self.opened.lock().unwrap();
    if let Some(given) = frame.textures {
      let (first, fifth) = (
        self.device.cast::<ID3D11Device1>().unwrap(),
        self.device.cast::<ID3D11Device5>().unwrap(),
      );
      let mut fence = None;
      unsafe {
        opened.textures = given
          .textures
          .iter()
          .map(|handle| first.OpenSharedResource1(HANDLE(handle.as_raw_handle())).unwrap())
          .collect();
        fifth
          .OpenSharedFence(HANDLE(given.fence.as_raw_handle()), &mut fence)
          .unwrap();
      }
      opened.fence = fence;
    }
    Shown {
      texture: opened.textures[frame.texture].clone(),
      fence: opened.fence.clone().unwrap(),
      ready: frame.ready,
      size: frame.size,
      _lease: Arc::new(frame.lease),
    }
  }
}
