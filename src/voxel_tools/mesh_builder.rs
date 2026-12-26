use crate::rendering::gpu_resources::GpuResources;

use super::{chunk, chunks::Chunks};
use super::{
    direction::Direction,
    quad::Quad,
    rendering::voxel_vertex::VoxelVertex,
    voxel::Voxel,
};
use wgpu::util::DeviceExt;

pub(crate) fn build_chunk_geometry(
    chunks: &Chunks,
    chunk_pos: &cgmath::Vector3<i32>,
    chunk_world_pos: &cgmath::Vector3<f32>,
) -> (Vec<VoxelVertex>, Vec<u32>) {
    let center = match chunks.get_chunk_data(chunk_pos) {
        Some(c) => &c.voxels,
        None => return (Vec::new(), Vec::new()),
    };
    let back_chunk = chunks
        .get_chunk_data(&cgmath::Vector3::new(chunk_pos.x, chunk_pos.y, chunk_pos.z - 1))
        .map(|c| &c.voxels);
    let left_chunk = chunks
        .get_chunk_data(&cgmath::Vector3::new(chunk_pos.x - 1, chunk_pos.y, chunk_pos.z))
        .map(|c| &c.voxels);
    let down_chunk = chunks
        .get_chunk_data(&cgmath::Vector3::new(chunk_pos.x, chunk_pos.y - 1, chunk_pos.z))
        .map(|c| &c.voxels);

    let shift = chunk::SIZE_SHIFT;
    let shift2 = shift * 2;
    let last = chunk::SIZE - 1;
    let x_stride = chunk::SIZE * chunk::SIZE;
    let y_stride = chunk::SIZE;

    let mut quads = Vec::<Quad>::new();
    for x in 0..chunk::SIZE {
        let wx = chunk_world_pos.x + x as f32;
        let x_base = x << shift2;
        for y in 0..chunk::SIZE {
            let wy = chunk_world_pos.y + y as f32;
            let row_base = x_base | (y << shift);
            if x > 0 && y > 0 {
                // z == 0 needs back_chunk
                if let Some(bc) = back_chunk {
                    let idx = row_base;
                    let voxel = &center[idx];
                    let back = &bc[row_base | last];
                    let left = &center[idx - x_stride];
                    let down = &center[idx - y_stride];
                    let voxel_pos_world = cgmath::Vector3::new(wx, wy, chunk_world_pos.z);
                    process_voxel(voxel, voxel_pos_world, left, down, back, &mut quads);
                }
                // Interior voxels: all 3 neighbors lie in the current chunk
                for z in 1..chunk::SIZE {
                    let idx = row_base | z;
                    let voxel = &center[idx];
                    let back = &center[idx - 1];
                    let left = &center[idx - x_stride];
                    let down = &center[idx - y_stride];
                    let voxel_pos_world =
                        cgmath::Vector3::new(wx, wy, chunk_world_pos.z + z as f32);
                    process_voxel(voxel, voxel_pos_world, left, down, back, &mut quads);
                }
            } else {
                for z in 0..chunk::SIZE {
                    let idx = row_base | z;
                    let back = if z > 0 {
                        &center[idx - 1]
                    } else if let Some(bc) = back_chunk {
                        &bc[row_base | last]
                    } else {
                        continue;
                    };
                    let left = if x > 0 {
                        &center[idx - x_stride]
                    } else if let Some(lc) = left_chunk {
                        &lc[(last << shift2) | (y << shift) | z]
                    } else {
                        continue;
                    };
                    let down = if y > 0 {
                        &center[idx - y_stride]
                    } else if let Some(dc) = down_chunk {
                        &dc[x_base | (last << shift) | z]
                    } else {
                        continue;
                    };
                    let voxel = &center[idx];
                    let voxel_pos_world =
                        cgmath::Vector3::new(wx, wy, chunk_world_pos.z + z as f32);
                    process_voxel(voxel, voxel_pos_world, left, down, back, &mut quads);
                }
            }
        }
    }

    let mut voxel_vertices = Vec::<VoxelVertex>::with_capacity(quads.len() * 4);
    let mut indices = Vec::<u32>::with_capacity(quads.len() * 6);
    let mut vert_index = 0u32;
    for quad in quads {
        let normal: [f32; 3] = quad.direction.get_normal().into();
        let color: [f32; 3] = quad.color.into();
        for corner in &quad.corners {
            voxel_vertices.push(VoxelVertex {
                position: (*corner).into(),
                normal,
                color_diffuse: color,
            });
        }
        indices.extend_from_slice(&[
            vert_index,
            vert_index + 1,
            vert_index + 2,
            vert_index,
            vert_index + 2,
            vert_index + 3,
        ]);
        vert_index += 4;
    }
    (voxel_vertices, indices)
}

pub fn build_chunk_mesh(
    chunks: &mut Chunks,
    //chunk: &mut Chunk,
    device: &wgpu::Device,
    gpu_resources: &mut GpuResources,
    chunk_pos: &cgmath::Vector3<i32>,
    chunk_world_pos: &cgmath::Vector3<f32>,
) -> bool {
    let (voxel_vertices, indices) = build_chunk_geometry(chunks, chunk_pos, chunk_world_pos);
    if let Some(chunk_mesh) = chunks.get_chunk_mesh_mut(chunk_pos) {
        let num_indices = indices.len() as u32;
        let num_vertices = voxel_vertices.len() as u32;
        let (v_buf, i_buf) = construct_buffers(device, voxel_vertices, indices);
        let v_buf = gpu_resources.buffer_arena.insert(v_buf);
        let i_buf = gpu_resources.buffer_arena.insert(i_buf);
        chunk_mesh.update_vertex_buffers(v_buf, i_buf, num_indices, num_vertices);
        return num_vertices != 0;
    }
    false
}

fn process_voxel(
    voxel: &Voxel,
    voxel_pos: cgmath::Vector3<f32>,
    left: &Voxel,
    down: &Voxel,
    back: &Voxel,
    quads: &mut Vec<Quad>,
) {
    match voxel.is_solid() {
        true => {
            // voxel is solid
            if !left.is_solid() {
                quads.push(Quad::from_direction(Direction::Left, voxel_pos));
            }
            if !down.is_solid() {
                quads.push(Quad::from_direction(Direction::Down, voxel_pos));
            }
            if !back.is_solid() {
                quads.push(Quad::from_direction(Direction::Back, voxel_pos));
            }
        }
        false => {
            // voxel is not solid
            if left.is_solid() {
                quads.push(Quad::from_direction(Direction::Right, voxel_pos));
            }
            if down.is_solid() {
                quads.push(Quad::from_direction(Direction::Up, voxel_pos));
            }
            if back.is_solid() {
                quads.push(Quad::from_direction(Direction::Forward, voxel_pos));
            }
        }
    }
}

fn construct_buffers(
    device: &wgpu::Device,
    vertices: Vec<VoxelVertex>,
    indices: Vec<u32>,
) -> (wgpu::Buffer, wgpu::Buffer) {
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("voxel_chunk_vertices"),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsage::VERTEX,
    });
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("voxel_chunk_indices"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsage::INDEX,
    });
    (vertex_buffer, index_buffer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel_tools::chunks::adjacent_voxels;

    fn build_reference_geometry(
        chunks: &mut Chunks,
        chunk_pos: &cgmath::Vector3<i32>,
        chunk_world_pos: &cgmath::Vector3<f32>,
    ) -> (Vec<VoxelVertex>, Vec<u32>) {
        let chunk_size = chunk::SIZE as i32;
        let mut quads = Vec::<Quad>::new();
        for x in 0..chunk_size {
            for y in 0..chunk_size {
                for z in 0..chunk_size {
                    let voxel_pos_local =
                        cgmath::Vector3::<f32>::new(x as f32, y as f32, z as f32);
                    let voxel_pos_world = chunk_world_pos + voxel_pos_local;
                    if let Ok((voxel, back, left, down)) =
                        adjacent_voxels(chunks, (x, y, z), chunk_pos)
                    {
                        process_voxel(&voxel, voxel_pos_world, &left, &down, &back, &mut quads);
                    }
                }
            }
        }
        let mut voxel_vertices = Vec::<VoxelVertex>::new();
        let mut indices = Vec::<u32>::new();
        let mut vert_index = 0;
        for quad in quads {
            let normal = quad.direction.get_normal();
            (0..4).for_each(|index| {
                voxel_vertices.push(VoxelVertex {
                    position: quad.corners[index].into(),
                    normal: normal.into(),
                    color_diffuse: quad.color.into(),
                });
            });
            indices.push(vert_index);
            indices.push(vert_index + 1);
            indices.push(vert_index + 2);
            indices.push(vert_index);
            indices.push(vert_index + 2);
            indices.push(vert_index + 3);
            vert_index += 4;
        }
        (voxel_vertices, indices)
    }

    #[test]
    fn build_chunk_geometry_matches_reference_all_and_partial_neighbors() {
        let mut chunks = Chunks::new();
        for cx in -1..=1 {
            for cy in -1..=1 {
                for cz in -1..=1 {
                    chunks.build_chunk_data(cgmath::Vector3::new(cx, cy, cz));
                }
            }
        }
        // Test center chunk (all neighbors present) and boundary chunks (missing -x/-y/-z neighbors)
        for &(cx, cy, cz) in &[(0, 0, 0), (-1, 0, 0), (0, -1, 0), (0, 0, -1), (-1, -1, -1), (2, 2, 2)]
        {
            let cpos = cgmath::Vector3::new(cx, cy, cz);
            let wpos = Chunks::chunk_to_world(cpos);
            let (ref_v, ref_i) = build_reference_geometry(&mut chunks, &cpos, &wpos);
            let (opt_v, opt_i) = build_chunk_geometry(&chunks, &cpos, &wpos);
            assert_eq!(opt_v.len(), ref_v.len(), "vertex count mismatch at {:?}", cpos);
            assert_eq!(opt_i, ref_i, "index buffer mismatch at {:?}", cpos);
            for (ov, rv) in opt_v.iter().zip(ref_v.iter()) {
                assert_eq!(ov.position, rv.position);
                assert_eq!(ov.normal, rv.normal);
            }
        }
    }
}
