// What was drawn in the first pass. Added after view.wgsl.

@group(1) @binding(0) var colors: texture_2d<f32>;
@group(1) @binding(1) var normals: texture_2d<f32>;
@group(1) @binding(2) var depths: texture_depth_2d;
@group(1) @binding(3) var occlusion: texture_2d<f32>;
@group(1) @binding(4) var shadow_maps: texture_depth_2d_array;
@group(1) @binding(5) var shadow_sampler: sampler_comparison;
