//! Cuts what never moves into tiles, so that the graphics card skips those behind the camera.

use std::collections::{BTreeMap, HashMap};

use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;

use crate::sunlight::positions;

/// The side of each tile, seen from above, in metres.
const TILE: f32 = 64.0;

/// Triangles stay whole, and vertices that are the same become one.
pub(crate) fn tiles(mesh: &Mesh) -> Vec<Mesh> {
    let places = positions(mesh);
    let indices: Vec<usize> = match mesh.indices() {
        Some(indices) => indices.iter().collect(),
        None => (0..places.len()).collect(),
    };
    let (marks, size) = marks(mesh);
    let mut tiles: BTreeMap<_, Tile> = BTreeMap::new();
    for &[a, b, c] in indices.as_chunks().0 {
        let at = [a, b, c].map(|i| Vec3::from_array(places[i]));
        // The point of a cap that is turned.
        if at[0] == at[1] || at[1] == at[2] || at[2] == at[0] {
            continue;
        }
        let middle = (at[0] + at[1] + at[2]).xz() / 3.0;
        let [x, z] = (middle / TILE).floor().as_ivec2().to_array();
        let tile = tiles.entry((x, z)).or_default();
        for i in [a, b, c] {
            let next = tile.vertices.len() as u32;
            let new = *tile
                .known
                .entry(&marks[i * size..(i + 1) * size])
                .or_insert(next);
            if new == next {
                tile.vertices.push(i);
            }
            tile.indices.push(new);
        }
    }
    let cut = |tile: Tile<'_>| {
        let blank = Mesh::new(mesh.primitive_topology(), mesh.asset_usage);
        let whole = blank.with_inserted_indices(Indices::U32(tile.indices));
        mesh.attributes().fold(whole, |mesh, (attribute, values)| {
            match pick(values, &tile.vertices) {
                Some(values) => mesh.with_inserted_attribute(*attribute, values),
                None => mesh,
            }
        })
    };
    tiles.into_values().map(cut).collect()
}

#[derive(Default)]
struct Tile<'a> {
    known: HashMap<&'a [u8], u32>,
    /// By their numbers in the whole.
    vertices: Vec<usize>,
    indices: Vec<u32>,
}

/// The bytes of every vertex, one vertex after the other, and how many each one has. Those that
/// are the same have the same bytes.
fn marks(mesh: &Mesh) -> (Vec<u8>, usize) {
    let count = mesh.count_vertices();
    let all: Vec<_> = mesh
        .attributes()
        .map(|(_, values)| (values.get_bytes(), values.get_bytes().len() / count.max(1)))
        .collect();
    let size = all.iter().map(|(_, size)| size).sum();
    let mut marks = Vec::with_capacity(count * size);
    for vertex in 0..count {
        for (bytes, size) in &all {
            marks.extend_from_slice(&bytes[vertex * size..(vertex + 1) * size]);
        }
    }
    (marks, size)
}

fn pick(values: &VertexAttributeValues, vertices: &[usize]) -> Option<VertexAttributeValues> {
    use VertexAttributeValues::{Float32x2, Float32x3, Float32x4};
    Some(match values {
        Float32x2(all) => Float32x2(vertices.iter().map(|i| all[*i]).collect()),
        Float32x3(all) => Float32x3(vertices.iter().map(|i| all[*i]).collect()),
        Float32x4(all) => Float32x4(vertices.iter().map(|i| all[*i]).collect()),
        _ => {
            error!("the scenery has an attribute that cannot be cut");
            return None;
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_keep_the_whole_surface_with_each_vertex_once() {
        let ground = Plane3d::default().mesh().size(200.0, 100.0);
        let ground = ground.subdivisions(9).build().translated_by(Vec3::X * 7.0);
        let mut double = ground.clone();
        double.duplicate_vertices();
        let area = |mesh: &Mesh| {
            let triangles = mesh.triangles().unwrap();
            triangles.map(|triangle| triangle.area()).sum::<f32>()
        };
        let tiles = tiles(&double);
        assert!(tiles.len() > 6);
        let whole: f32 = tiles.iter().map(area).sum();
        assert!((whole - 20_000.0).abs() < 1.0, "{whole}");
        for tile in &tiles {
            assert_eq!(tile.attributes().count(), ground.attributes().count());
            let places = positions(tile);
            for (i, place) in places.iter().enumerate() {
                assert!(!places[..i].contains(place), "{place:?}");
            }
            let width = |axis: usize| {
                let along = || places.iter().map(|at| at[axis]);
                along().fold(f32::MIN, f32::max) - along().fold(f32::MAX, f32::min)
            };
            assert!(width(0) < TILE + 40.0 && width(2) < TILE + 20.0);
        }
    }
}
