// The pixels of a glass put back over a target by the real passes, read back from an offscreen target: its colours
// against the ones of macOS's own glass, and what its shadow does to the target's alpha.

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

/// What a test paints: glasses over a picture.
struct Scene<'a> {
  /// The target's size in pixels, and how many of them a logical pixel has.
  size: [u32; 2],
  scale: f32,
  /// The pixels under the glasses, premultiplied.
  under: Vec<[u8; 4]>,
  /// The glasses, painted one after the other: x, y, width, height and corner radius, in logical pixels.
  boxes: &'a [[f32; 5]],
  glass: Glass,
  opacity: f32,
}

/// `glass` in the pill, at `opacity`, over a target that holds `clear` alone: tight RGBA8 pixels, premultiplied.
fn render(clear: Color, glass: &Glass, opacity: f32) -> Vec<[u8; 4]> {
  let [x, y, width, height] = PILL;
  let part = |channel: u8| (f32::from(channel) * f32::from(clear.a()) / 255.0).round() as u8;
  let under = [part(clear.r()), part(clear.g()), part(clear.b()), clear.a()];
  paint(&Scene {
    size: [WIDTH, HEIGHT],
    scale: 1.0,
    under: vec![under; (WIDTH * HEIGHT) as usize],
    boxes: &[[x, y, width, height, height * 0.5]],
    glass: *glass,
    opacity,
  })
}

/// The pixels of `scene`, as tight RGBA8, premultiplied.
fn paint(scene: &Scene<'_>) -> Vec<[u8; 4]> {
  let (device, queue) = device();
  let format = super::render_target_format(wgpu::TextureFormat::Rgba8UnormSrgb);
  let (size, scale) = (scene.size, scene.scale);
  let glasses: Vec<(BackdropRegion, GlassCmd)> = scene
    .boxes
    .iter()
    .map(|boxed| {
      let [x, y, width, height, radius] = boxed.map(|side| side * scale);
      let shape = RoundedBox::rect(x, y, width, height, [radius; 4]);
      let glass = GlassCmd::new(&scene.glass, &[shape], 0.0, scale, DEFAULT_GLASS_LIGHT, [0.0; 2]);
      let backdrop = BackdropCmd {
        order: 1,
        x,
        y,
        width,
        height,
        radii: [0.0; 4],
        transform: [1.0, 0.0, 0.0, 1.0],
        transform_origin: [0.0; 2],
        clip: ClipRect::default(),
        sigma: glass.pictures.one_blur(),
        opacity: scene.opacity,
        glass: Some(0),
        pictures: Some(glass.pictures),
        reach: glass.reach(),
        spread: glass.spread(),
        group: None,
      };
      let region = BackdropRegion::new(&backdrop, [0, 0], size).expect("the glass is in the target");
      (region, glass)
    })
    .collect();

  let mut compositor = LayerCompositor::new(device, format);
  compositor.begin_frame();
  let mut slots = Vec::new();
  let regions: Vec<_> = glasses.iter().map(|(region, _)| Some(*region)).collect();
  compositor.acquire_backdrops(device, &regions, &BackdropInputs::default(), size, &mut slots);

  let buffer = |contents: &[u8], usage| {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
      label: None,
      contents,
      usage,
    })
  };
  let corners = buffer(bytemuck::cast_slice(&QuadVertex::CORNERS), wgpu::BufferUsages::VERTEX);
  let indices = buffer(bytemuck::cast_slice(&QuadVertex::INDICES), wgpu::BufferUsages::INDEX);
  let extent = wgpu::Extent3d {
    width: size[0],
    height: size[1],
    depth_or_array_layers: 1,
  };
  let target = device.create_texture_with_data(
    queue,
    &wgpu::TextureDescriptor {
      label: None,
      size: extent,
      mip_level_count: 1,
      sample_count: 1,
      dimension: wgpu::TextureDimension::D2,
      format,
      usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
      view_formats: &[],
      texture_binding_view_dimension: None,
    },
    wgpu::util::TextureDataOrder::LayerMajor,
    bytemuck::cast_slice(&scene.under),
  );
  let view = target.create_view(&Default::default());
  let padded_row = (size[0] * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
  let readback = device.create_buffer(&wgpu::BufferDescriptor {
    label: None,
    size: u64::from(padded_row * size[1]),
    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    mapped_at_creation: false,
  });

  let mut encoder = device.create_command_encoder(&Default::default());
  for ((_, glass), slots) in glasses.iter().zip(&slots) {
    let slots = slots.as_ref().expect("the glass has its textures");
    compositor.prepare_backdrop(device, queue, &mut encoder, &corners, &indices, &target, [0, 0], slots);
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
      label: None,
      color_attachments: &[Some(wgpu::RenderPassColorAttachment {
        view: &view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
          load: wgpu::LoadOp::Load,
          store: wgpu::StoreOp::Store,
        },
      })],
      depth_stencil_attachment: None,
      timestamp_writes: None,
      occlusion_query_set: None,
      multiview_mask: None,
    });
    pass.set_vertex_buffer(0, corners.slice(..));
    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint16);
    let space = TargetSpace::window(size[0] as f32, size[1] as f32);
    compositor.composite_backdrop(device, queue, &mut pass, slots, &space, Some(glass));
  }
  encoder.copy_texture_to_buffer(
    target.as_image_copy(),
    wgpu::TexelCopyBufferInfo {
      buffer: &readback,
      layout: wgpu::TexelCopyBufferLayout {
        offset: 0,
        bytes_per_row: Some(padded_row),
        rows_per_image: Some(size[1]),
      },
    },
    extent,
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
    .flat_map(|row| row[..(size[0] * 4) as usize].chunks_exact(4))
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
  // One with no shadow changes nothing past its edge and the line beside it.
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

/// The colours the system's glass was captured over: black, white, grey, red, blue, green, dark grey, light grey and
/// yellow.
const UNDERS: [[u8; 3]; 9] = [
  [0, 0, 0],
  [255, 255, 255],
  [128, 128, 128],
  [220, 40, 40],
  [30, 90, 220],
  [40, 180, 90],
  [64, 64, 64],
  [200, 200, 200],
  [240, 200, 40],
];

/// The middle of a `side` high glass over `under`, at a level of the person's setting, in its light or its dark look.
fn middle(glass: Glass, level: f32, dark: bool, side: f32, under: [u8; 3]) -> [u8; 3] {
  let size = [(side as u32 + 100) * 2; 2];
  let [red, green, blue] = under;
  let pixels = paint(&Scene {
    size,
    scale: 2.0,
    under: vec![[red, green, blue, 255]; (size[0] * size[1]) as usize],
    boxes: &[[50.0, 50.0, side, side, side * 0.5]],
    glass: glass.at_level(level).toned(f32::from(u8::from(dark))),
    opacity: 1.0,
  });
  let [red, green, blue, _] = pixels[((size[1] / 2) * size[0] + size[0] / 2) as usize];
  [red, green, blue]
}

/// The middle of a `NSGlassEffectView` 48 points high over each of [`UNDERS`], read from captures of macOS 27.2.1 at
/// the three steps of its Liquid Glass setting: the glass of the same look is to be that colour.
#[test]
#[ignore = "requires a GPU adapter; run explicitly"]
fn a_glass_has_the_colours_of_the_systems() {
  let (regular, clear) = (Glass::regular(), Glass::clear());
  #[rustfmt::skip]
  let measured = [
    ("regular", regular, false, 0.5, [[132, 132, 132], [253, 253, 253], [195, 195, 195], [255, 135, 135], [122, 178, 255], [105, 236, 152], [164, 164, 164], [229, 228, 228], [255, 230, 81]]),
    ("regular, clearest", regular, false, 0.0, [[102, 102, 102], [253, 253, 253], [180, 180, 180], [255, 105, 105], [88, 159, 255], [68, 232, 127], [142, 142, 142], [222, 222, 222], [255, 224, 38]]),
    ("regular, most tinted", regular, false, 1.0, [[178, 178, 178], [254, 254, 254], [218, 218, 218], [255, 180, 180], [172, 207, 255], [161, 243, 191], [198, 198, 198], [238, 238, 238], [255, 239, 147]]),
    ("dark", regular, true, 0.5, [[32, 32, 32], [185, 185, 185], [134, 134, 134], [255, 55, 55], [40, 111, 255], [32, 182, 85], [89, 89, 89], [169, 169, 169], [210, 171, 14]]),
    ("dark, most tinted", regular, true, 1.0, [[32, 32, 32], [108, 108, 108], [83, 83, 83], [150, 44, 44], [36, 71, 147], [32, 107, 59], [61, 61, 61], [100, 100, 100], [121, 101, 23]]),
    ("clear", clear, false, 0.5, [[32, 32, 32], [255, 255, 255], [154, 154, 154], [255, 66, 66], [55, 118, 255], [59, 208, 112], [93, 93, 93], [223, 223, 223], [255, 223, 54]]),
  ];
  let mut far = Vec::new();
  for (name, glass, dark, level, colors) in measured {
    for (under, wanted) in UNDERS.into_iter().zip(colors) {
      let found = middle(glass, level, dark, 48.0, under);
      if (0..3).any(|channel| found[channel].abs_diff(wanted[channel]) > 4) {
        far.push(format!("{name} over {under:?}: {found:?} and not {wanted:?}"));
      }
    }
  }
  assert!(far.is_empty(), "{}", far.join("\n"));
}

/// The same of one 160 points high and wide, which is as large a glass as there is, over the greys: black, a dark one,
/// the middle, a light one and white.
#[test]
#[ignore = "requires a GPU adapter; run explicitly"]
fn a_large_glass_is_as_light_as_the_systems() {
  let measured = [
    (false, 0.0, [104, 146, 188, 230, 253]),
    (false, 0.5, [136, 170, 203, 235, 253]),
    (false, 1.0, [185, 205, 224, 243, 254]),
    (true, 0.5, [34, 82, 115, 129, 121]),
  ];
  let mut far = Vec::new();
  for (dark, level, lightness) in measured {
    for (under, wanted) in [0, 64, 128, 200, 255].into_iter().zip(lightness) {
      let [found, _, _] = middle(Glass::regular(), level, dark, 160.0, [under; 3]);
      if found.abs_diff(wanted) > 4 {
        far.push(format!("dark {dark} at {level} over {under}: {found} and not {wanted}"));
      }
    }
  }
  assert!(far.is_empty(), "{}", far.join("\n"));
}
