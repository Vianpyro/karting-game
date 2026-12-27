//! The karts and their drivers, put together from the models of `models/`. Each one faces -z, with
//! its origin on the ground.

use std::ops::Range;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sim::Vehicle;

use super::{carried, join, vertex_color};
use crate::dress::{Coat, HEADLIGHT};
use crate::matter::Matter;
use crate::paint::{ACCENTS, PLAYERS};
use crate::settings::Look;

#[expect(clippy::approx_constant)]
mod made {
    use super::*;

    include!(concat!(env!("OUT_DIR"), "/toys.rs"));
}
use made::{HATS, NUMBERS, PEG};

static VERTICES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vertices.bin"));
static INDICES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/indices.bin"));
const VERTEX: usize = 40;

const BEECH: Color = Color::srgb_u8(238, 192, 142);
const OAK: Color = Color::srgb_u8(213, 154, 94);
const CHERRY: Color = Color::srgb_u8(184, 105, 63);
const WALNUT: Color = Color::srgb_u8(125, 81, 54);
const ASH: Color = Color::srgb_u8(243, 214, 174);
/// The wood of the driver under each hat.
const SKINS: [Color; 10] = [
    BEECH, OAK, ASH, CHERRY, BEECH, WALNUT, ASH, OAK, BEECH, CHERRY,
];

/// The names come from the models.
pub(super) fn kart_of(vehicle: Vehicle) -> &'static Kart {
    match vehicle {
        Vehicle::Clockwork => &made::CLOCKWORK,
        Vehicle::Soapbox => &made::SOAPBOX,
        Vehicle::Racer => &made::RACER,
        Vehicle::Tractor => &made::TRACTOR,
    }
}

/// What a surface takes its colour from.
#[derive(Clone, Copy, Debug)]
enum Role {
    Fixed,
    Paint,
    Accent,
    Skin,
    Lamp,
}

#[derive(Debug)]
struct Layer {
    role: Role,
    matter: Matter,
    vertices: Range<usize>,
    indices: Range<usize>,
}

#[derive(Debug)]
pub(super) struct Shape(&'static [Layer]);

#[derive(Debug)]
pub(super) struct Part {
    shape: Shape,
    /// What it turns around, in the kart.
    pub(super) at: Vec3,
}

#[derive(Debug)]
pub(super) struct Kart {
    /// Without its driver, and open under the bonnet.
    body: Shape,
    pub(super) bonnet: Part,
    /// Those in front come first.
    pub(super) wheels: [Part; 4],
    /// Of the spring.
    pub(super) key: Option<Part>,
    seat: Vec3,
    /// Where the race number goes on the bonnet, and behind the driver.
    front: Transform,
    rear: Transform,
    /// Where the flames of a boost leave from, along y.
    pub(super) flames: &'static [Transform],
}

/// A kart and its driver, in the colours of a place on the grid.
#[derive(Clone, Copy, Debug)]
pub(super) struct Toy {
    pub(super) kart: &'static Kart,
    place: usize,
    look: Look,
}

impl Toy {
    pub(super) fn of(place: usize, vehicle: Vehicle, look: Look) -> Self {
        Self {
            kart: kart_of(vehicle),
            place,
            look,
        }
    }

    fn coat(self, layer: &Layer) -> Coat {
        let color = match (layer.role, self.look) {
            (Role::Lamp, Look::Night) => return (HEADLIGHT, Matter::Bulb),
            (Role::Fixed | Role::Lamp, _) => Color::WHITE,
            (Role::Paint, _) => PLAYERS[self.place],
            (Role::Accent, _) => ACCENTS[self.place],
            (Role::Skin, _) => SKINS[self.place],
        };
        (color, layer.matter)
    }

    fn mesh(self, shape: &Shape) -> Mesh {
        join(shape.0.iter().map(|layer| layer.mesh(self.coat(layer))))
    }

    /// What never moves.
    fn body(self) -> Mesh {
        let driver = join([self.mesh(&PEG), self.mesh(&HATS[self.place])]);
        let number = self.mesh(&NUMBERS[self.place]);
        let whole = join([
            self.mesh(&self.kart.body),
            driver.translated_by(self.kart.seat),
            number.transformed_by(self.kart.rear),
        ]);
        carried(whole, self.place, 0.0)
    }

    /// Around its hinge.
    pub(super) fn bonnet(self) -> Mesh {
        let bonnet = &self.kart.bonnet;
        let number = self.mesh(&NUMBERS[self.place]);
        let number = number.transformed_by(self.kart.front);
        let whole = join([self.mesh(&bonnet.shape), number.translated_by(-bonnet.at)]);
        carried(whole, self.place, bonnet.at.y)
    }

    /// Around what it turns around, lit the same all around.
    pub(super) fn turning(self, part: &Part) -> Mesh {
        let mesh = self.mesh(&part.shape);
        let flat = carried(
            mesh.clone().scaled_by(vec3(1.0, 0.0, 1.0)),
            self.place,
            part.at.y,
        );
        match flat.attribute(Mesh::ATTRIBUTE_UV_1) {
            Some(lights) => mesh.with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, lights.clone()),
            None => mesh,
        }
    }

    /// On its wheels, without its bonnet.
    pub(super) fn standing(self) -> Mesh {
        let turning = self.kart.wheels.iter().chain(&self.kart.key);
        let turning = turning.map(|part| self.turning(part).translated_by(part.at));
        join([self.body()].into_iter().chain(turning))
    }

    /// With its bonnet, without what turns.
    pub(super) fn closed(self) -> Mesh {
        join([self.body(), self.shut()])
    }

    pub(super) fn whole(self) -> Mesh {
        join([self.standing(), self.shut()])
    }

    fn shut(self) -> Mesh {
        self.bonnet().translated_by(self.kart.bonnet.at)
    }
}

impl Layer {
    /// The colour of the coat goes over the one of each vertex.
    fn mesh(&self, coat: Coat) -> Mesh {
        let [red, green, blue, matter] = vertex_color(coat);
        let mut positions = Vec::with_capacity(self.vertices.len());
        let mut normals = Vec::with_capacity(self.vertices.len());
        let mut uvs = Vec::with_capacity(self.vertices.len());
        let mut colors = Vec::with_capacity(self.vertices.len());
        let vertices = &VERTICES.as_chunks::<VERTEX>().0[self.vertices.clone()];
        for vertex in vertices {
            let (floats, shade) = vertex.as_chunks::<4>().0.split_at(8);
            let float = |n: usize| f32::from_le_bytes(floats[n]);
            let shade = shade.as_flattened().as_chunks::<2>().0;
            let shade = |n: usize| f32::from(u16::from_le_bytes(shade[n])) / f32::from(u16::MAX);
            positions.push([0, 1, 2].map(float));
            normals.push([3, 4, 5].map(float));
            uvs.push([6, 7].map(|n| float(n) / self.matter.metres()));
            colors.push([red * shade(0), green * shade(1), blue * shade(2), matter]);
        }
        let indices = &INDICES.as_chunks::<2>().0[self.indices.clone()];
        let indices = indices
            .iter()
            .map(|index| u32::from(u16::from_le_bytes(*index)));
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_indices(Indices::U32(indices.collect()))
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use bevy::mesh::VertexAttributeValues;

    use super::*;
    use crate::sunlight::positions;

    fn toys() -> impl Iterator<Item = Toy> {
        let all = Vehicle::ALL.iter().enumerate();
        all.map(|(place, vehicle)| Toy::of(place, *vehicle, Look::Workshop))
    }

    fn layers() -> impl Iterator<Item = (Coat, &'static Layer)> {
        toys().flat_map(|toy| {
            let kart = toy.kart;
            let shapes = [&kart.body, &kart.bonnet.shape, &PEG, &HATS[toy.place]];
            let layers = shapes.into_iter().flat_map(|shape| shape.0);
            layers.map(move |layer| (toy.coat(layer), layer))
        })
    }

    fn bounds(mesh: &Mesh) -> (Vec3, Vec3) {
        let points = positions(mesh).iter().map(|at| Vec3::from_array(*at));
        let corners = points.map(|at| (at, at));
        corners
            .reduce(|(low, high), (a, b)| (low.min(a), high.max(b)))
            .unwrap()
    }

    #[test]
    fn creases_only_darken_a_coat() {
        for (coat, layer) in layers() {
            let mesh = layer.mesh(coat);
            let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("no colour");
            };
            let coat = vertex_color(coat);
            for color in colors {
                let is_darker = (0..3).all(|n| (0.0..=coat[n] + 1e-6).contains(&color[n]));
                assert!(is_darker && color[3] == coat[3], "{color:?} on {coat:?}");
            }
        }
    }

    #[test]
    fn a_material_has_its_real_size() {
        for (coat, layer) in layers() {
            let mesh = layer.mesh(coat);
            let at = positions(&mesh);
            let Some(VertexAttributeValues::Float32x2(on)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("no place on the material");
            };
            let corners: Vec<_> = mesh.indices().unwrap().iter().collect();
            let mut sizes: Vec<_> = corners
                .chunks(3)
                .filter_map(|corner| {
                    let [a, b] = [corner[0], corner[1]];
                    let real = Vec3::from(at[a]).distance(at[b].into());
                    let drawn = Vec2::from(on[a]).distance(on[b].into());
                    (real > 1e-3).then_some(drawn * layer.matter.metres() / real)
                })
                .collect();
            sizes.sort_by(f32::total_cmp);
            let usual = sizes[sizes.len() / 2];
            assert!((0.7..1.3).contains(&usual), "{:?}: {usual}", layer.matter);
        }
    }

    #[test]
    fn the_number_lies_on_the_bonnet() {
        for toy in toys() {
            let bonnet = &toy.kart.bonnet;
            let (low, high) = bounds(&toy.mesh(&bonnet.shape).translated_by(bonnet.at));
            let (lowest, highest) = bounds(&toy.shut());
            let out = (low - lowest).max(highest - high);
            assert!(out.max_element() < 0.05, "{out} out of the bonnet");
        }
    }
}
