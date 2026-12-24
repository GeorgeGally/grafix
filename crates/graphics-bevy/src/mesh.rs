//! Procedural meshes: primitives, extruded block text and the deformer
//! chain. Every graph object owns its mesh, so editing one never changes
//! another.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use graph_core::{DeformDesc, SceneKind, ShapeDesc, TextDesc, TwistDesc};

use crate::noise::value_noise;

/// The mesh for `shape` and the radius of a sphere around its origin that
/// contains it, for picking and framing.
pub(crate) fn shape_mesh(shape: &ShapeDesc) -> (Mesh, f32) {
    let g = shape.geometry;
    let (mut mesh, mut radius) = match shape.kind {
        SceneKind::Cube => (
            Mesh::from(Cuboid::new(g.width, g.height, g.depth)),
            Vec3::new(g.width, g.height, g.depth).length() * 0.5,
        ),
        SceneKind::Sphere => (
            Sphere::new(g.radius)
                .mesh()
                .uv(g.segments.max(3), g.rings.max(2)),
            g.radius,
        ),
        SceneKind::Cylinder => (
            Mesh::from(Cylinder::new(g.radius, g.height)),
            Vec2::new(g.radius, g.height * 0.5).length(),
        ),
        SceneKind::Cone => (
            Mesh::from(Cone::new(g.radius, g.height)),
            Vec2::new(g.radius, g.height * 0.5).length(),
        ),
        SceneKind::Plane => (
            Plane3d::default().mesh().size(g.width, g.depth).build(),
            Vec2::new(g.width, g.depth).length() * 0.5,
        ),
        SceneKind::Torus => (
            Mesh::from(Torus::new(g.inner_radius, g.outer_radius)),
            g.outer_radius,
        ),
        SceneKind::Text => {
            let text = shape.text.clone().unwrap_or_else(|| TextDesc {
                text: String::new(),
                size: 1.0,
                depth: 0.25,
                letter_spacing: 1.0,
                line_spacing: 1.0,
                pixel_gap: 0.0,
                align: 1,
            });
            text_mesh(&text)
        }
        // Models are glTF scenes, not procedural meshes.
        SceneKind::Model => (Mesh::from(Cuboid::default()), 1.0),
    };
    for deform in &shape.deforms {
        if let DeformDesc::Noise { amplitude, .. } = deform {
            radius += amplitude.abs();
        }
    }
    apply_deforms(&mut mesh, &shape.deforms);
    (mesh, radius.max(0.01))
}

/// Rows top to bottom; bit 4 is the leftmost of five columns.
fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 17, 25, 21, 19, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ',' => [0, 0, 0, 0, 12, 4, 8],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        '?' => [14, 17, 1, 2, 4, 0, 4],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        ':' => [0, 12, 12, 0, 12, 12, 0],
        ';' => [0, 12, 12, 0, 12, 4, 8],
        '\'' => [4, 4, 8, 0, 0, 0, 0],
        '"' => [10, 10, 0, 0, 0, 0, 0],
        '/' => [1, 2, 2, 4, 8, 8, 16],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '=' => [0, 0, 31, 0, 31, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        '*' => [0, 4, 21, 14, 21, 4, 0],
        '#' => [10, 10, 31, 10, 31, 10, 10],
        '%' => [24, 25, 2, 4, 8, 19, 3],
        '&' => [12, 18, 20, 8, 21, 18, 13],
        '@' => [14, 17, 23, 21, 23, 16, 14],
        '<' => [2, 4, 8, 16, 8, 4, 2],
        '>' => [8, 4, 2, 1, 2, 4, 8],
        _ => [0; 7],
    }
}

fn lit(rows: &[u8; 7], column: i32, row: i32) -> bool {
    (0..5).contains(&column) && (0..7).contains(&row) && rows[row as usize] & (16 >> column) != 0
}

#[derive(Default)]
struct MeshData {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl MeshData {
    /// Corners counter-clockwise as seen from outside.
    fn quad(&mut self, corners: [Vec3; 4], normal: Vec3, uv: [f32; 2]) {
        let base = self.positions.len() as u32;
        for corner in corners {
            self.positions.push(corner.to_array());
            self.normals.push(normal.to_array());
            self.uvs.push(uv);
        }
        self.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    fn into_mesh(mut self) -> Mesh {
        if self.positions.is_empty() {
            // A zero-area triangle keeps GPU buffers non-empty.
            self.positions = vec![[0.0; 3]; 3];
            self.normals = vec![[0.0, 0.0, 1.0]; 3];
            self.uvs = vec![[0.0; 2]; 3];
            self.indices = vec![0, 1, 2];
        }
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
            .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Block lettering on a 5x7 grid, extruded along Z and centred on the
/// origin. Faces between touching pixels are skipped unless a gap separates
/// them. Lower case is drawn as capitals.
pub(crate) fn text_mesh(text: &TextDesc) -> (Mesh, f32) {
    let px = text.size.max(0.001) / 7.0;
    let advance = (5.0 + text.letter_spacing) * px;
    let line_advance = 9.0 * px * text.line_spacing;
    let lines: Vec<Vec<char>> = text.text.lines().map(|l| l.chars().collect()).collect();
    let line_width = |line: &Vec<char>| {
        if line.is_empty() {
            0.0
        } else {
            line.len() as f32 * advance - text.letter_spacing * px
        }
    };
    let block_width = lines.iter().map(line_width).fold(0.0_f32, f32::max);
    let block_height = if lines.is_empty() {
        0.0
    } else {
        (lines.len() - 1) as f32 * line_advance + 7.0 * px
    };
    let inset = px * text.pixel_gap.clamp(0.0, 0.95) * 0.5;
    let solid = inset == 0.0;
    let (z0, z1) = (-text.depth * 0.5, text.depth * 0.5);
    let mut data = MeshData::default();
    for (line_index, line) in lines.iter().enumerate() {
        let left = match text.align {
            0 => -block_width * 0.5,
            2 => block_width * 0.5 - line_width(line),
            _ => -line_width(line) * 0.5,
        };
        let top = block_height * 0.5 - line_index as f32 * line_advance;
        for (char_index, &c) in line.iter().enumerate() {
            let rows = glyph(c);
            let origin_x = left + char_index as f32 * advance;
            for row in 0..7 {
                for column in 0..5 {
                    if !lit(&rows, column, row) {
                        continue;
                    }
                    let x0 = origin_x + column as f32 * px + inset;
                    let x1 = origin_x + (column + 1) as f32 * px - inset;
                    let y1 = top - row as f32 * px - inset;
                    let y0 = top - (row + 1) as f32 * px + inset;
                    let uv = [
                        ((x0 + x1) * 0.5 / block_width.max(0.001)) + 0.5,
                        0.5 - ((y0 + y1) * 0.5 / block_height.max(0.001)),
                    ];
                    let open = |dx: i32, dy: i32| !solid || !lit(&rows, column + dx, row + dy);
                    let v = Vec3::new;
                    data.quad(
                        [v(x0, y0, z1), v(x1, y0, z1), v(x1, y1, z1), v(x0, y1, z1)],
                        Vec3::Z,
                        uv,
                    );
                    data.quad(
                        [v(x1, y0, z0), v(x0, y0, z0), v(x0, y1, z0), v(x1, y1, z0)],
                        Vec3::NEG_Z,
                        uv,
                    );
                    if open(1, 0) {
                        data.quad(
                            [v(x1, y0, z1), v(x1, y0, z0), v(x1, y1, z0), v(x1, y1, z1)],
                            Vec3::X,
                            uv,
                        );
                    }
                    if open(-1, 0) {
                        data.quad(
                            [v(x0, y0, z0), v(x0, y0, z1), v(x0, y1, z1), v(x0, y1, z0)],
                            Vec3::NEG_X,
                            uv,
                        );
                    }
                    // Rows count downwards, so the pixel above is row - 1.
                    if open(0, -1) {
                        data.quad(
                            [v(x0, y1, z1), v(x1, y1, z1), v(x1, y1, z0), v(x0, y1, z0)],
                            Vec3::Y,
                            uv,
                        );
                    }
                    if open(0, 1) {
                        data.quad(
                            [v(x0, y0, z0), v(x1, y0, z0), v(x1, y0, z1), v(x0, y0, z1)],
                            Vec3::NEG_Y,
                            uv,
                        );
                    }
                }
            }
        }
    }
    let radius = Vec3::new(block_width, block_height, text.depth).length() * 0.5;
    (data.into_mesh(), radius)
}

/// Rotation of a point around the twist axis, growing from the middle out
/// to `half` (the mesh's extent along the axis).
pub(crate) fn twist_point(point: Vec3, twist: TwistDesc, half: f32) -> (Vec3, Quat) {
    let coord = (point[twist.axis as usize] / half.max(0.001)).clamp(-1.0, 1.0);
    let angle = coord.signum() * coord.abs().powf(twist.falloff) * twist.angle.to_radians();
    let axis = match twist.axis {
        0 => Vec3::X,
        2 => Vec3::Z,
        _ => Vec3::Y,
    };
    let rotation = Quat::from_axis_angle(axis, angle);
    (rotation * point, rotation)
}

/// Quantised so vertices that share a position (split at hard edges or UV
/// seams) are found together.
fn position_key(p: Vec3) -> [i32; 3] {
    [
        (p.x * 4096.0).round() as i32,
        (p.y * 4096.0).round() as i32,
        (p.z * 4096.0).round() as i32,
    ]
}

/// Applies the chain in order. Noise displaces along the normal averaged
/// over every vertex at the same position, so a cube's split corners move
/// together and the surface never tears.
pub(crate) fn apply_deforms(mesh: &mut Mesh, deforms: &[DeformDesc]) {
    if deforms.is_empty() {
        return;
    }
    let Some(VertexAttributeValues::Float32x3(source)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let mut positions: Vec<Vec3> = source.iter().map(|p| Vec3::from_array(*p)).collect();
    let mut normals: Vec<Vec3> = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(n)) => {
            n.iter().map(|n| Vec3::from_array(*n)).collect()
        }
        _ => vec![Vec3::Y; positions.len()],
    };
    let mut displaced = false;
    for deform in deforms {
        match *deform {
            DeformDesc::Twist(twist) => {
                let axis = twist.axis as usize;
                let half = positions.iter().map(|p| p[axis].abs()).fold(0.0, f32::max);
                for (p, n) in positions.iter_mut().zip(normals.iter_mut()) {
                    let (point, rotation) = twist_point(*p, twist, half);
                    *p = point;
                    *n = (rotation * *n).normalize_or_zero();
                }
            }
            DeformDesc::Noise {
                amplitude,
                scale,
                phase,
                seed,
            } => {
                let mut shared: HashMap<[i32; 3], Vec3> = HashMap::new();
                for (p, n) in positions.iter().zip(&normals) {
                    *shared.entry(position_key(*p)).or_default() += *n;
                }
                for p in positions.iter_mut() {
                    let direction = shared[&position_key(*p)].normalize_or_zero();
                    let n = value_noise(*p * scale + Vec3::splat(phase), seed) * 2.0 - 1.0;
                    *p += direction * n * amplitude;
                }
                normals = smooth_normals(mesh.indices(), &positions);
                displaced = true;
            }
        }
    }
    if displaced {
        // Tangents no longer match the surface.
        mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
    }
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        positions.iter().map(|p| p.to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        normals.iter().map(|n| n.to_array()).collect::<Vec<_>>(),
    );
}

/// Area-weighted normals per vertex index. Vertices split at hard edges
/// keep separate normals, so a deformed cube stays faceted.
fn smooth_normals(indices: Option<&Indices>, positions: &[Vec3]) -> Vec<Vec3> {
    let order: Vec<usize> = match indices {
        Some(indices) => indices.iter().collect(),
        None => (0..positions.len()).collect(),
    };
    let mut normals = vec![Vec3::ZERO; positions.len()];
    for triangle in order.chunks_exact(3) {
        let [a, b, c] = [triangle[0], triangle[1], triangle[2]];
        if a.max(b).max(c) >= positions.len() {
            continue;
        }
        let n = (positions[b] - positions[a]).cross(positions[c] - positions[a]);
        normals[a] += n;
        normals[b] += n;
        normals[c] += n;
    }
    normals
        .into_iter()
        .map(|n| {
            let n = n.normalize_or_zero();
            if n == Vec3::ZERO { Vec3::Y } else { n }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use graph_core::GeometryDesc;

    fn positions(mesh: &Mesh) -> Vec<Vec3> {
        match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
            Some(VertexAttributeValues::Float32x3(p)) => {
                p.iter().map(|p| Vec3::from_array(*p)).collect()
            }
            _ => panic!("mesh has positions"),
        }
    }

    fn text(value: &str) -> TextDesc {
        TextDesc {
            text: value.into(),
            size: 7.0,
            depth: 1.0,
            letter_spacing: 1.0,
            line_spacing: 1.0,
            pixel_gap: 0.0,
            align: 1,
        }
    }

    #[test]
    fn twist_rotates_ends_oppositely_and_leaves_the_middle() {
        let twist = TwistDesc {
            angle: 90.0,
            axis: 1,
            falloff: 1.0,
        };
        let (top, _) = twist_point(Vec3::new(1.0, 1.0, 0.0), twist, 1.0);
        let (bottom, _) = twist_point(Vec3::new(1.0, -1.0, 0.0), twist, 1.0);
        assert!(top.z.abs() > 0.99 && bottom.z.abs() > 0.99);
        assert!(top.z * bottom.z < 0.0);
        let (middle, _) = twist_point(Vec3::new(1.0, 0.0, 0.0), twist, 1.0);
        assert!((middle - Vec3::X).length() < 1e-5);
    }

    #[test]
    fn a_letter_is_one_voxel_per_lit_pixel_with_touching_faces_merged() {
        // "I": 3 + 5 + 3 lit pixels at size 7 (one unit per pixel).
        let (mesh, _) = text_mesh(&text("I"));
        let p = positions(&mesh);
        let min = p.iter().fold(Vec3::MAX, |a, b| a.min(*b));
        let max = p.iter().fold(Vec3::MIN, |a, b| a.max(*b));
        assert!((max.x - min.x - 3.0).abs() < 1e-4, "I is three pixels wide");
        assert!((max.y - min.y - 7.0).abs() < 1e-4, "and seven tall");
        assert!((max.z - min.z - 1.0).abs() < 1e-4, "extruded by depth");
        let faces = p.len() / 4;
        // 11 pixels x front/back, plus the outline: a merged solid shows only
        // its silhouette sides, never the faces between touching pixels.
        assert!(faces < 11 * 6, "internal faces are dropped");
        assert_eq!(faces, 11 * 2 + 24);
    }

    #[test]
    fn a_pixel_gap_separates_every_voxel_and_alignment_moves_lines() {
        let mut gapped = text("I");
        gapped.pixel_gap = 0.2;
        let (mesh, _) = text_mesh(&gapped);
        assert_eq!(positions(&mesh).len() / 4, 11 * 6);

        let mut left = text("I\nIII");
        left.align = 0;
        let mut right = left.clone();
        right.align = 2;
        let min_x = |m: &Mesh| positions(m).iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let (l, _) = text_mesh(&left);
        let (r, _) = text_mesh(&right);
        // Same block either way, but the short line moves to the other edge.
        assert!((min_x(&l) - min_x(&r)).abs() < 1e-4);
        let first_line_min = |m: &Mesh| {
            positions(m)
                .iter()
                .filter(|p| p.y > 1.0)
                .map(|p| p.x)
                .fold(f32::MAX, f32::min)
        };
        assert!(first_line_min(&r) > first_line_min(&l) + 1.0);
    }

    #[test]
    fn empty_text_still_builds_a_valid_mesh() {
        let (mesh, _) = text_mesh(&text(""));
        assert_eq!(positions(&mesh).len(), 3);
    }

    #[test]
    fn noise_moves_shared_corners_together_and_is_reproducible() {
        let shape = ShapeDesc {
            kind: SceneKind::Cube,
            geometry: GeometryDesc::default(),
            text: None,
            deforms: vec![DeformDesc::Noise {
                amplitude: 0.3,
                scale: 2.0,
                phase: 0.7,
                seed: 9,
            }],
        };
        let (a, radius) = shape_mesh(&shape);
        let (b, _) = shape_mesh(&shape);
        let pa = positions(&a);
        assert_eq!(pa, positions(&b));
        assert!(radius > 0.86);
        // The plain cube's corners are split across three faces each; after
        // noise every original corner still maps to a single point.
        let (plain, _) = shape_mesh(&ShapeDesc::cube());
        let mut corners: HashMap<[i32; 3], Vec<Vec3>> = HashMap::new();
        for (original, moved) in positions(&plain).iter().zip(&pa) {
            corners
                .entry(position_key(*original))
                .or_default()
                .push(*moved);
        }
        for moved in corners.values() {
            assert!(moved.iter().all(|m| (*m - moved[0]).length() < 1e-5));
        }
        assert!(
            positions(&plain)
                .iter()
                .zip(&pa)
                .any(|(o, m)| (*o - *m).length() > 0.01),
            "the surface actually moved"
        );
    }
}
