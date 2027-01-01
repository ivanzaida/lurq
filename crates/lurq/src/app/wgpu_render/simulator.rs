//! wgpu's instance in the iOS simulator.
//!
//! As it opens a device, wgpu-hal 31.0.1 tries out an indirect command buffer, which the simulator's Metal answers by
//! ending the program ("not supported in the simulator"). It tries nothing where it is told
//! `STRICT_WEBGPU_COMPLIANCE`, so its Metal is told that here. wgpu itself is not: it would refuse the simulator's
//! card, which has no arrays of cube textures and no base vertex. What is left of the flag then is that the card says
//! some of its limits lower (9 storage and 12 uniform buffers in a stage, 8 vertex buffers), none below wgpu's
//! defaults, which lurq asks for.
//!
//! wgpu has it right since gfx-rs/wgpu#11209: this file goes with the first version lurq takes that has that.

use wgpu::hal::{self, Instance as _};

/// As `wgpu::Instance::new`, of Metal alone, which is all the simulator has.
pub(super) fn instance(descriptor: wgpu::InstanceDescriptor) -> wgpu::Instance {
  let mut builder = wgpu::wgc::instance::InstanceBuilder::new("wgpu", descriptor, None);
  builder.try_add_custom_hal(hal::api::Metal, |asked| {
    let told = hal::InstanceDescriptor {
      name: asked.name,
      flags: asked.flags | wgpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE,
      memory_budget_thresholds: asked.memory_budget_thresholds,
      backend_options: asked.backend_options.clone(),
      telemetry: asked.telemetry,
      // Metal reads none, and lurq gives none (`instance_descriptor`).
      display: None,
    };
    // SAFETY: nothing is asked of the caller; Metal's instance keeps the flags and no more.
    unsafe { hal::metal::Instance::init(&told) }
  });
  wgpu::Instance::from_core(builder.build())
}
