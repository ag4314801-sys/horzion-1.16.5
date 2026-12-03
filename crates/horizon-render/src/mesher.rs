use bytemuck::{Pod, Zeroable};
use horizon_registry::{BlockStateId, Registry};
use horizon_world::{ChunkPos, World};
use rayon::prelude::*;

use crate::atlas::TextureAtlas;

/// Compact vertex for OpenGL 3.1 / DX11 chunk rendering (36 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ChunkVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color_light: [f32; 4],
}

/// CPU-generated mesh for a single 16x16x16 chunk section.
#[derive(Debug, Clone, Default)]
pub struct SectionMesh {
    pub chunk_pos: ChunkPos,
    pub section_y: usize,
    pub vertices: Vec<ChunkVertex>,
    pub indices: Vec<u32>,
}

impl SectionMesh {
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MaskCell {
    state: BlockStateId,
    light: u8,
}

/// Builds meshes for all requested `(ChunkPos, section_y)` targets in parallel using `rayon`.
pub fn mesh_sections_parallel(
    targets: &[(ChunkPos, usize)],
    world: &World,
    registry: &Registry,
    atlas: &TextureAtlas,
) -> Vec<SectionMesh> {
    targets
        .par_iter()
        .map(|&(chunk_pos, section_y)| mesh_section_greedy(chunk_pos, section_y, world, registry, atlas))
        .collect()
}

/// Greedy-meshes a single 16x16x16 chunk section across all 6 face directions.
pub fn mesh_section_greedy(
    chunk_pos: ChunkPos,
    section_y: usize,
    world: &World,
    registry: &Registry,
    atlas: &TextureAtlas,
) -> SectionMesh {
    let mut mesh = SectionMesh {
        chunk_pos,
        section_y,
        vertices: Vec::new(),
        indices: Vec::new(),
    };

    let Some(chunk) = world.chunk(chunk_pos) else {
        return mesh;
    };
    let Some(section) = chunk.section(section_y) else {
        return mesh;
    };
    if section.is_empty() {
        return mesh;
    }

    let base_x = chunk_pos.x * 16;
    let base_y = (section_y * 16) as i32;
    let base_z = chunk_pos.z * 16;

    // 6 cardinal directions: (axis, sign, face_shade)
    // axis: 0 = X, 1 = Y, 2 = Z
    const FACES: [(usize, i32, f32); 6] = [
        (1, 1, 1.0),  // +Y (top)
        (1, -1, 0.5), // -Y (bottom)
        (2, 1, 0.8),  // +Z (south)
        (2, -1, 0.8), // -Z (north)
        (0, 1, 0.6),  // +X (east)
        (0, -1, 0.6), // -X (west)
    ];

    for (axis, sign, face_shade) in FACES {
        let (u_axis, v_axis) = match axis {
            0 => (2, 1), // X-normal slice: u=Z, v=Y
            1 => (0, 2), // Y-normal slice: u=X, v=Z
            _ => (0, 1), // Z-normal slice: u=X, v=Y
        };

        for d in 0..16i32 {
            let mut mask: [Option<MaskCell>; 256] = [None; 256];

            for v in 0..16i32 {
                for u in 0..16i32 {
                    let mut local = [0i32; 3];
                    local[axis] = d;
                    local[u_axis] = u;
                    local[v_axis] = v;

                    let wx = base_x + local[0];
                    let wy = base_y + local[1];
                    let wz = base_z + local[2];

                    let state = section.get_block(local[0] as usize, local[1] as usize, local[2] as usize);
                    if state.0 == 0 {
                        continue;
                    }

                    let mut npos = [wx, wy, wz];
                    npos[axis] += sign;
                    let neighbor = world.get_block(npos[0], npos[1], npos[2]);
                    let neighbor_phys = registry.block_state_physics(neighbor);
                    if neighbor_phys.is_solid && neighbor_phys.light_opacity == 15 {
                        continue;
                    }

                    let sky = world.get_sky_light(npos[0], npos[1], npos[2]);
                    let blk = world.get_block_light(npos[0], npos[1], npos[2]);
                    let light = sky.max(blk).max(2); // subtle ambient floor for smooth lighting

                    mask[(v as usize) * 16 + (u as usize)] = Some(MaskCell { state, light });
                }
            }

            // 2D greedy rectangle merge over the 16x16 slice mask
            let mut v = 0usize;
            while v < 16 {
                let mut u = 0usize;
                while u < 16 {
                    let Some(cell) = mask[v * 16 + u] else {
                        u += 1;
                        continue;
                    };

                    // Expand width along u
                    let mut w = 1usize;
                    while u + w < 16 && mask[v * 16 + (u + w)] == Some(cell) {
                        w += 1;
                    }

                    // Expand height along v
                    let mut h = 1usize;
                    'height: while v + h < 16 {
                        for k in 0..w {
                            if mask[(v + h) * 16 + (u + k)] != Some(cell) {
                                break 'height;
                            }
                        }
                        h += 1;
                    }

                    // Clear consumed cells
                    for dv in 0..h {
                        for du in 0..w {
                            mask[(v + dv) * 16 + (u + du)] = None;
                        }
                    }

                    emit_quad(
                        &mut mesh,
                        [base_x as f32, base_y as f32, base_z as f32],
                        axis,
                        u_axis,
                        v_axis,
                        sign,
                        d as f32,
                        u as f32,
                        v as f32,
                        w as f32,
                        h as f32,
                        face_shade,
                        cell,
                        registry,
                        atlas,
                    );

                    u += w;
                }
                v += 1;
            }
        }
    }

    mesh
}

#[allow(clippy::too_many_arguments)]
fn emit_quad(
    mesh: &mut SectionMesh,
    origin: [f32; 3],
    axis: usize,
    u_axis: usize,
    v_axis: usize,
    sign: i32,
    d: f32,
    u: f32,
    v: f32,
    w: f32,
    h: f32,
    face_shade: f32,
    cell: MaskCell,
    registry: &Registry,
    atlas: &TextureAtlas,
) {
    let plane_pos = if sign > 0 { d + 1.0 } else { d };

    let mut p0 = origin;
    p0[axis] += plane_pos;
    p0[u_axis] += u;
    p0[v_axis] += v;

    let mut p1 = p0;
    p1[u_axis] += w;

    let mut p2 = p1;
    p2[v_axis] += h;

    let mut p3 = p0;
    p3[v_axis] += h;

    let uv = atlas.uv_for_block_state(cell.state, registry);
    let brightness = (cell.light as f32 / 15.0) * face_shade;
    let color = [brightness, brightness, brightness, 1.0];

    let base_idx = mesh.vertices.len() as u32;
    mesh.vertices.extend_from_slice(&[
        ChunkVertex { position: p0, uv: [uv.u0, uv.v1], color_light: color },
        ChunkVertex { position: p1, uv: [uv.u1, uv.v1], color_light: color },
        ChunkVertex { position: p2, uv: [uv.u1, uv.v0], color_light: color },
        ChunkVertex { position: p3, uv: [uv.u0, uv.v0], color_light: color },
    ]);

    if sign > 0 {
        mesh.indices.extend_from_slice(&[
            base_idx,
            base_idx + 1,
            base_idx + 2,
            base_idx,
            base_idx + 2,
            base_idx + 3,
        ]);
    } else {
        mesh.indices.extend_from_slice(&[
            base_idx,
            base_idx + 2,
            base_idx + 1,
            base_idx,
            base_idx + 3,
            base_idx + 2,
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_protocol::{ChunkDataPacket, EMPTY_NBT_COMPOUND};
    use horizon_world::{ChunkSection, BIOME_ARRAY_LEN};

    #[test]
    fn greedy_mesher_merges_4x4_stone_slab_into_single_top_and_bottom_quad() {
        let reg = Registry::global();
        let atlas = TextureAtlas::builtin_fallback();
        let mut world = World::new();

        let mut sec = ChunkSection::empty();
        for x in 0..4 {
            for z in 0..4 {
                sec.set_block(x, 0, z, BlockStateId(1)); // stone
            }
        }
        let mut bytes = Vec::new();
        sec.encode(&mut bytes).unwrap();
        world
            .apply_chunk_data(&ChunkDataPacket {
                chunk_x: 0,
                chunk_z: 0,
                full_chunk: true,
                primary_bit_mask: 1,
                heightmaps_nbt: EMPTY_NBT_COMPOUND.to_vec(),
                biomes: Some(vec![1i32; BIOME_ARRAY_LEN]),
                data: bytes,
                block_entities_nbt: vec![],
            })
            .unwrap();

        let mesh = mesh_section_greedy(ChunkPos::new(0, 0), 0, &world, reg, &atlas);
        // 4x4x1 solid block region has 6 merged quads total (top, bottom, +X, -X, +Z, -Z) = 36 indices!
        assert_eq!(mesh.indices.len(), 6 * 6);
        assert_eq!(mesh.vertices.len(), 6 * 4);
    }
}
