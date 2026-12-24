//! Texture nodes as GPU images. Patterns are generated here; the compute
//! field is the GPU's own storage texture; images, video and camera frames
//! arrive from the host as RGBA pixels keyed by texture node ID.

use std::{collections::HashMap, sync::Arc};

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use graph_core::{TextureDesc, TextureSource};
use graphics_gpu::ComputeFieldImage;

use crate::{commands::GraphTextures, noise::value_noise};

/// Largest side accepted from the host.
pub const MAX_UPLOAD_SIDE: u32 = 4096;
const PATTERN_SIZE: u32 = 256;

/// RGBA8 sRGB pixels for one texture node.
#[derive(Clone, Debug)]
pub struct TextureUpload {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

impl TextureUpload {
    pub fn new(id: &str, width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, String> {
        if id.is_empty() || id.len() > 128 {
            return Err("texture ID must be 1 to 128 characters".into());
        }
        if width == 0 || height == 0 || width > MAX_UPLOAD_SIDE || height > MAX_UPLOAD_SIDE {
            return Err(format!(
                "texture must be 1 to {MAX_UPLOAD_SIDE} pixels on each side"
            ));
        }
        if rgba.len() != (width * height * 4) as usize {
            return Err("texture data must be width x height RGBA bytes".into());
        }
        Ok(Self {
            id: id.to_owned(),
            width,
            height,
            rgba: Arc::new(rgba),
        })
    }
}

/// Uploads waiting for the next frame; only the latest per node is kept.
#[derive(Resource, Default)]
pub struct PendingUploads(pub(crate) HashMap<String, TextureUpload>);

struct Entry {
    image: Handle<Image>,
    /// Bumped on every pixel change so materials using it rebind.
    revision: u64,
    /// Whether this module created the image (and must free it).
    owned: bool,
    pattern: Option<TextureSource>,
    size: (u32, u32),
}

/// Texture node ID -> image currently showing for it.
#[derive(Resource, Default)]
pub struct TextureRegistry {
    entries: HashMap<String, Entry>,
}

impl TextureRegistry {
    pub fn image(&self, id: &str) -> Option<Handle<Image>> {
        self.entries.get(id).map(|e| e.image.clone())
    }

    pub fn revision(&self, id: &str) -> u64 {
        self.entries.get(id).map_or(0, |e| e.revision)
    }
}

pub(crate) struct TexturesPlugin;

impl Plugin for TexturesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TextureRegistry>()
            .init_resource::<PendingUploads>()
            .add_systems(PostUpdate, sync_textures);
    }
}

fn repeating(mut image: Image) -> Image {
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

fn rgba_image(width: u32, height: u32, data: Vec<u8>) -> Image {
    repeating(Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ))
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A square sRGB image of a procedural pattern, `repeat` cells across.
pub(crate) fn pattern_pixels(
    pattern: &str,
    a: [f32; 3],
    b: [f32; 3],
    repeat: f32,
    size: u32,
) -> Vec<u8> {
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    let repeat = repeat.max(1.0);
    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / size as f32;
            let v = (y as f32 + 0.5) / size as f32;
            let (cu, cv) = (u * repeat, v * repeat);
            let mix = match pattern {
                "stripes" => (cu.floor() as i32 % 2) as f32,
                "dots" => {
                    let d = Vec2::new(cu.fract() - 0.5, cv.fract() - 0.5).length();
                    // Antialiased over about one pixel.
                    let edge = repeat / size as f32;
                    1.0 - smoothstep(0.3 - edge, 0.3 + edge, d)
                }
                "gradient" => v,
                "noise" => {
                    let p = Vec3::new(cu, cv, 0.0);
                    (value_noise(p, 1) * 0.6
                        + value_noise(p * 2.0, 2) * 0.3
                        + value_noise(p * 4.0, 3) * 0.1)
                        .clamp(0.0, 1.0)
                }
                _ => ((cu.floor() as i32 + cv.floor() as i32).rem_euclid(2)) as f32,
            };
            for channel in 0..3 {
                let value = b[channel] + (a[channel] - b[channel]) * mix;
                data.push((value.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            data.push(255);
        }
    }
    data
}

fn sync_textures(
    desired: Res<GraphTextures>,
    field: Res<ComputeFieldImage>,
    mut pending: ResMut<PendingUploads>,
    mut registry: ResMut<TextureRegistry>,
    mut images: ResMut<Assets<Image>>,
) {
    if !desired.is_changed() && pending.0.is_empty() {
        return;
    }
    let wanted: HashMap<&str, &TextureDesc> =
        desired.0.iter().map(|t| (t.id.as_str(), t)).collect();

    registry.entries.retain(|id, entry| {
        let keep = wanted.get(id.as_str()).is_some_and(|t| {
            // A node that changed kind starts again from nothing.
            let pattern = matches!(t.source, TextureSource::Pattern { .. });
            let field = t.source == TextureSource::Field;
            pattern == entry.pattern.is_some() && field == !entry.owned
        });
        if !keep && entry.owned {
            images.remove(&entry.image);
        }
        keep
    });

    for texture in &desired.0 {
        match &texture.source {
            TextureSource::Field => {
                registry
                    .entries
                    .entry(texture.id.clone())
                    .or_insert_with(|| Entry {
                        image: field.0.clone(),
                        revision: 1,
                        owned: false,
                        pattern: None,
                        size: (0, 0),
                    });
            }
            source @ TextureSource::Pattern {
                pattern,
                color_a,
                color_b,
                repeat,
            } => {
                let current = registry.entries.get(&texture.id);
                if current.is_some_and(|e| e.pattern.as_ref() == Some(source)) {
                    continue;
                }
                let pixels = pattern_pixels(pattern, *color_a, *color_b, *repeat, PATTERN_SIZE);
                let image = rgba_image(PATTERN_SIZE, PATTERN_SIZE, pixels);
                match registry.entries.get_mut(&texture.id) {
                    Some(entry) => {
                        let _ = images.insert(&entry.image, image);
                        entry.revision += 1;
                        entry.pattern = Some(source.clone());
                    }
                    None => {
                        registry.entries.insert(
                            texture.id.clone(),
                            Entry {
                                image: images.add(image),
                                revision: 1,
                                owned: true,
                                pattern: Some(source.clone()),
                                size: (PATTERN_SIZE, PATTERN_SIZE),
                            },
                        );
                    }
                }
            }
            // Pixels come from the host.
            TextureSource::Image { .. }
            | TextureSource::Video { .. }
            | TextureSource::Webcam { .. } => {}
        }
    }

    for (id, upload) in pending.0.drain() {
        let host_fed = wanted.get(id.as_str()).is_some_and(|t| {
            !matches!(
                t.source,
                TextureSource::Field | TextureSource::Pattern { .. }
            )
        });
        if !host_fed {
            continue;
        }
        let size = (upload.width, upload.height);
        let pixels = Arc::try_unwrap(upload.rgba).unwrap_or_else(|shared| (*shared).clone());
        match registry.entries.get_mut(&id) {
            Some(entry) if entry.size == size => {
                if let Some(mut image) = images.get_mut(&entry.image) {
                    image.data = Some(pixels);
                } else {
                    let _ = images.insert(&entry.image, rgba_image(size.0, size.1, pixels));
                }
                entry.revision += 1;
            }
            Some(entry) => {
                let _ = images.insert(&entry.image, rgba_image(size.0, size.1, pixels));
                entry.size = size;
                entry.revision += 1;
            }
            None => {
                registry.entries.insert(
                    id,
                    Entry {
                        image: images.add(rgba_image(size.0, size.1, pixels)),
                        revision: 1,
                        owned: true,
                        pattern: None,
                        size,
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(data: &[u8], size: u32, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * size + x) * 4) as usize;
        [data[i], data[i + 1], data[i + 2]]
    }

    #[test]
    fn checker_alternates_cells_and_uses_both_colours() {
        let white = [1.0; 3];
        let black = [0.0; 3];
        let data = pattern_pixels("checker", white, black, 4.0, 64);
        assert_eq!(data.len(), 64 * 64 * 4);
        // 4 cells across a 64 px image: 16 px per cell.
        assert_eq!(pixel(&data, 64, 2, 2), [0, 0, 0]);
        assert_eq!(pixel(&data, 64, 18, 2), [255, 255, 255]);
        assert_eq!(pixel(&data, 64, 18, 18), [0, 0, 0]);
    }

    #[test]
    fn gradient_runs_from_the_second_colour_to_the_first() {
        let data = pattern_pixels("gradient", [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 1.0, 32);
        let top = pixel(&data, 32, 0, 0);
        let bottom = pixel(&data, 32, 0, 31);
        assert!(top[2] > 240 && top[0] < 15);
        assert!(bottom[0] > 240 && bottom[2] < 15);
    }

    #[test]
    fn uploads_are_checked_before_they_reach_the_gpu() {
        assert!(TextureUpload::new("video", 2, 2, vec![0; 16]).is_ok());
        assert!(TextureUpload::new("video", 2, 2, vec![0; 15]).is_err());
        assert!(TextureUpload::new("video", 0, 2, vec![]).is_err());
        assert!(TextureUpload::new("", 1, 1, vec![0; 4]).is_err());
        assert!(TextureUpload::new("v", MAX_UPLOAD_SIDE + 1, 1, vec![0; 4]).is_err());
    }
}
