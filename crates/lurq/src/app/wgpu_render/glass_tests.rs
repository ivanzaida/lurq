// The pixels of a glass put back over a target by the real passes, read back from an offscreen target: what its shadow
// does to the target's alpha.

use wgpu::util::DeviceExt;

use super::{layers::LayerCompositor, vertex::QuadVertex};
use crate::{
  layout::{
    backdrop::{BackdropCmd, BackdropRegion},
    backdrop_reuse::BackdropInputs,
    glass::{DEFAULT_GLASS_LIGHT, Glass, GlassCmd},
    opacity_layer::{RoundedBox, TargetSpace},
    quad::ClipRect,
  },
  node::color::Color,
};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;
/// The pill: x, y, width, height.
const PILL: [f32; 4] = [40.0, 30.0, 80.0, 40.0];
/// The first row under the pill's bottom edge, and a column through its middle.
const UNDER: u32 = 70;
const MIDDLE: u32 = 80;

/// One device for every test in this module: creating and dropping devices on
/// parallel test threads crashes some drivers.
fn device() -> &'static (wgpu::Device, wgpu::Queue) {
  static DEVICE: std::sync::OnceLock<(wgpu::Device, wgpu::Queue)> = std::sync::OnceLock::new();
  DEVICE.get_or_init(|| {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
      .expect("GPU adapter required for glass tests");
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
      label: Some("glass tests"),
      ..Default::default()
    }))
    .unwrap()
  })
}

/// `glass` in the pill, at `opacity`, over a target that holds `clear` alone: tight RGBA8 pixels, premultiplied.
fn render(clear: Color, glass: &Glass, opacity: f32) -> Vec<[u8; 4]> {
  let (device, queue) = device();
  let format = super::render_target_format(wgpu::TextureFormat::Rgba8UnormSrgb);
  let [x, y, width, height] = PILL;
  let shape = RoundedBox::rect(x, y, width, height, [height * 0.5; 4]);
  let glass_cmd = GlassCmd::new(glass, &[shape], 0.0, 1.0, DEFAULT_GLASS_LIGHT, [0.0; 2]);
  let region = BackdropRegion::new(
    &BackdropCmd {
      order: 1,
      x,
      y,
      width,
      height,
      radii: [0.0; 4],
      transform: [1.0, 0.0, 0.0, 1.0],
      transform_origin: [0.0; 2],
      clip: ClipRect::default(),
      sigma: glass.blur,
      opacity,
      glass: Some(0),
      reach: glass_cmd.reach(),
      spread: glass_cmd.spread(),
      group: None,
    },
    [0, 0],
    [WIDTH, HEIGHT],
  )
  .expect("the glass is in the target");

  let mut compositor = LayerCompositor::new(device, format);
  compositor.begin_frame();
  let mut slots = Vec::new();
  compositor.acquire_backdrops(
    device,
    &[Some(region)],
    &BackdropInputs::default(),
    [WIDTH, HEIGHT],
    &mut slots,
  );
  let slots = slots[0].expect("the glass has its textures");

  let buffer = |contents: &[u8], usage| {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
      label: None,
      contents,
      usage,
    })
  };
  let corners = buffer(bytemuck::cast_slice(&QuadVertex::CORNERS), wgpu::BufferUsages::VERTEX);
  let indices = buffer(bytemuck::cast_slice(&QuadVertex::INDICES), wgpu::BufferUsages::INDEX);
  let size = wgpu::Extent3d {
    width: WIDTH,
    height: HEIGHT,
    depth_or_array_layers: 1,
  };
  let target = device.create_texture(&wgpu::TextureDescriptor {
    label: None,
    size,
    mip_level_count: 1,
    sample_count: 1,
    dimension: wgpu::TextureDimension::D2,
    format,
    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    view_formats: &[],
    texture_binding_view_dimension: None,
  });
  let view = target.create_view(&Default::default());
  let padded_row = (WIDTH * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
  let readback = device.create_buffer(&wgpu::BufferDescriptor {
    label: None,
    size: u64::from(padded_row * HEIGHT),
    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    mapped_at_creation: false,
  });

  let mut encoder = device.create_command_encoder(&Default::default());
  let clear = super::wgpu_clear_color(clear);
  for (index, load) in [wgpu::LoadOp::Clear(clear), wgpu::LoadOp::Load].into_iter().enumerate() {
    if index == 1 {
      compositor.prepare_backdrop(queue, &mut encoder, &corners, &indices, &target, [0, 0], &slots);
    }
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
      label: None,
      color_attachments: &[Some(wgpu::RenderPassColorAttachment {
        view: &view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
          load,
          store: wgpu::StoreOp::Store,
        },
      })],
      depth_stencil_attachment: None,
      timestamp_writes: None,
      occlusion_query_set: None,
      multiview_mask: None,
    });
    if index == 1 {
      pass.set_vertex_buffer(0, corners.slice(..));
      pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
      let space = TargetSpace::window(WIDTH as f32, HEIGHT as f32);
      compositor.composite_backdrop(device, queue, &mut pass, &slots, &space, Some(&glass_cmd), 1.42);
    }
  }
  encoder.copy_texture_to_buffer(
    target.as_image_copy(),
    wgpu::TexelCopyBufferInfo {
      buffer: &readback,
      layout: wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(padded_row),
        rows_per_image: Some(HEIGHT),
      },
    },
    size,
  );
  queue.submit([encoder.finish()]);
  readback
    .slice(..)
    .map_async(wgpu::MapMode::Read, |result| result.unwrap());
  device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
  let data = readback
    .slice(..)
    .get_mapped_range()
    .expect("the buffer is mapped")
    .to_vec();
  data
    .chunks_exact(padded_row as usize)
    .flat_map(|row| row[..(WIDTH * 4) as usize].chunks_exact(4))
    .map(|pixel| [pixel[0], pixel[1], pixel[2], pixel[3]])
    .collect()
}

fn pixel(pixels: &[[u8; 4]], x: u32, y: u32) -> [u8; 4] {
  pixels[(y * WIDTH + x) as usize]
}

/// The glasses an app is given that have a shadow.
fn glasses() -> [(&'static str, Glass); 2] {
  [("regular", Glass::regular()), ("panel", Glass::panel())]
}

#[test]
#[ignore = "requires a GPU adapter; run explicitly"]
fn a_glass_leaves_an_opaque_target_opaque() {
  let white = Color::from_hex("#ffffff");
  for (name, glass) in glasses() {
    for opacity in [1.0, 0.5] {
      let pixels = render(white, &glass, opacity);
      for (index, [_, _, _, alpha]) in pixels.iter().enumerate() {
        let (x, y) = (index as u32 % WIDTH, index as u32 / WIDTH);
        assert!(*alpha >= 254, "{name} at {opacity}: alpha {alpha} at {x}, {y}");
      }
      // And its shadow is there: it takes from the colour.
      assert!(
        pixel(&pixels, MIDDLE, UNDER)[0] < 253,
        "{name} at {opacity} has a shadow"
      );
      assert_eq!(pixel(&pixels, 0, 0), [255; 4], "{name} at {opacity}: far from it");
    }
  }
  // One with no shadow changes nothing past its edge.
  let pixels = render(white, &Glass::clear(), 1.0);
  assert!(pixels.iter().all(|[_, _, _, alpha]| *alpha >= 254));
  assert_eq!(pixel(&pixels, MIDDLE, UNDER + 1), [255; 4]);
}

#[test]
#[ignore = "requires a GPU adapter; run explicitly"]
fn a_shadow_over_nothing_is_black_as_deep_as_over_white() {
  for (name, glass) in glasses() {
    let over_white = render(Color::from_hex("#ffffff"), &glass, 1.0);
    let over_nothing = render(Color::new(0, 0, 0, 0), &glass, 1.0);
    for y in UNDER + 1..HEIGHT {
      let shade = 255 - pixel(&over_white, MIDDLE, y)[0];
      let [red, green, blue, alpha] = pixel(&over_nothing, MIDDLE, y);
      assert_eq!([red, green, blue], [0; 3], "{name}: the shadow is black in row {y}");
      assert!(alpha.abs_diff(shade) <= 1, "{name}: {alpha} and not {shade} in row {y}");
    }
    assert!(pixel(&over_nothing, MIDDLE, UNDER + 1)[3] > 2, "{name} has a shadow");
    // What is glass is the glass's own colour, and no more opaque than it.
    let [red, _, _, alpha] = pixel(&over_nothing, MIDDLE, 50);
    assert!(
      alpha < 255 && red <= alpha + 1,
      "{name}: {red} of {alpha} in the middle"
    );
  }
}
