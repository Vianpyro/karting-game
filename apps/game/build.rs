//! Checks the toys that `models/build.sh` made, and lays them out for `src/scenery/toys.rs`.

use std::collections::HashMap;
use std::error::Error;
use std::fmt::Write;
use std::path::PathBuf;
use std::{env, fs};

use gltf::Node;

type Outcome<T> = Result<T, Box<dyn Error>>;

/// One for each place of the grid.
const NUMBERS: usize = 10;
/// The faces of a flip clock, where the blank one comes last.
const FACES: [&str; 11] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "blank"];
const WHEELS: [&str; 4] = [
    "wheel_front_left",
    "wheel_front_right",
    "wheel_rear_left",
    "wheel_rear_right",
];
/// In triangles, for each part.
const BODY: usize = 3000;
const BONNET: usize = 1000;
const WHEEL: usize = 1400;
const HAT: usize = 2500;
const SMALL: usize = 2000;

struct Toys<'a> {
    nodes: HashMap<&'a str, Node<'a>>,
    blob: &'a [u8],
    vertices: Vec<u8>,
    indices: Vec<u8>,
}

impl<'a> Toys<'a> {
    /// Those that `part` finds in the names of the nodes.
    fn names(&self, part: fn(&str) -> Option<&str>) -> Vec<String> {
        let found = self.nodes.keys().filter_map(|name| part(name));
        let mut names: Vec<_> = found.map(str::to_owned).collect();
        names.sort_unstable();
        names
    }

    fn take(&mut self, name: &str) -> Outcome<Node<'a>> {
        let node = self.nodes.remove(name);
        node.ok_or_else(|| format!("{name} is missing from the models").into())
    }

    /// The code of a `Shape`.
    fn shape(&mut self, name: &str, budget: usize) -> Outcome<String> {
        let node = self.take(name)?;
        self.shape_of(&node, name, budget)
    }

    fn shape_of(&mut self, node: &Node, name: &str, budget: usize) -> Outcome<String> {
        let mesh = node.mesh().ok_or_else(|| format!("{name} has no shape"))?;
        let mut layers = String::new();
        let mut triangles = 0;
        for primitive in mesh.primitives() {
            let blob = self.blob;
            let reader = primitive.reader(|_| Some(blob));
            let (Some(at), Some(normals), Some(on), Some(colours), Some(indices)) = (
                reader.read_positions(),
                reader.read_normals(),
                reader.read_tex_coords(0),
                reader.read_colors(0),
                reader.read_indices(),
            ) else {
                return Err(format!("{name} lacks a part of its surface").into());
            };
            let (first_vertex, first_index) = (self.vertices.len() / 40, self.indices.len() / 2);
            let surface = at
                .zip(normals)
                .zip(on.into_f32().zip(colours.into_rgba_u16()));
            for ((at, normal), (on, colour)) in surface {
                for value in at.iter().chain(&normal).chain(&on) {
                    self.vertices.extend(value.to_le_bytes());
                }
                for value in colour {
                    self.vertices.extend(value.to_le_bytes());
                }
            }
            for index in indices.into_u32() {
                let index = u16::try_from(index).map_err(|_| format!("{name} is too fine"))?;
                self.indices.extend(index.to_le_bytes());
            }
            let (last_vertex, last_index) = (self.vertices.len() / 40, self.indices.len() / 2);
            triangles += (last_index - first_index) / 3;

            let coat = primitive.material().name().unwrap_or_default().to_owned();
            let (role, matter) = coat
                .split_once(':')
                .ok_or_else(|| format!("{name} has an unknown coat: {coat}"))?;
            write!(
                layers,
                "Layer {{ role: Role::{}, matter: Matter::{}, vertices: {first_vertex}..{last_vertex}, \
                 indices: {first_index}..{last_index} }}, ",
                variant(role),
                variant(matter),
            )?;
        }
        if triangles > budget {
            return Err(format!("{name} has {triangles} triangles, over its {budget}").into());
        }
        Ok(format!("Shape(&[{layers}])"))
    }

    /// The code of a `Part`.
    fn part(&mut self, name: &str, budget: usize) -> Outcome<String> {
        let node = self.take(name)?;
        let shape = self.shape_of(&node, name, budget)?;
        Ok(format!("Part {{ shape: {shape}, at: {} }}", at(&node)))
    }

    /// The code of a `Transform`.
    fn place(&mut self, name: &str) -> Outcome<String> {
        let node = self.take(name)?;
        let (_, [x, y, z, w], [size, ..]) = node.transform().decomposed();
        Ok(format!(
            "Transform {{ translation: {}, rotation: Quat::from_xyzw({x:?}, {y:?}, {z:?}, {w:?}), \
             scale: Vec3::splat({size:?}) }}",
            at(&node)
        ))
    }

    fn kart(&mut self, kart: &str) -> Outcome<String> {
        let body = self.shape(&format!("{kart}/body"), BODY)?;
        let bonnet = self.part(&format!("{kart}/bonnet"), BONNET)?;
        let mut wheels = String::new();
        for wheel in WHEELS {
            write!(
                wheels,
                "{}, ",
                self.part(&format!("{kart}/{wheel}"), WHEEL)?
            )?;
        }
        let key = format!("{kart}/key");
        let key = if self.nodes.contains_key(&*key) {
            format!("Some({})", self.part(&key, SMALL)?)
        } else {
            "None".into()
        };
        let seat = at(&self.take(&format!("{kart}/seat"))?);
        let front = self.place(&format!("{kart}/front"))?;
        let speed = self.place(&format!("{kart}/speed"))?;
        let mut flames = self.place(&format!("{kart}/flame_1"))?;
        if self.nodes.contains_key(&*format!("{kart}/flame_2")) {
            write!(flames, ", {}", self.place(&format!("{kart}/flame_2"))?)?;
        }
        Ok(format!(
            "Kart {{ body: {body}, bonnet: {bonnet}, wheels: [{wheels}], key: {key}, seat: {seat}, \
             front: {front}, speed: {speed}, flames: &[{flames}] }}"
        ))
    }
}

fn at(node: &Node) -> String {
    let ([x, y, z], ..) = node.transform().decomposed();
    format!("Vec3::new({x:?}, {y:?}, {z:?})")
}

/// `wood` is `Wood` in the code.
fn variant(name: &str) -> String {
    let mut letters = name.chars();
    let first = letters.next().map(|letter| letter.to_ascii_uppercase());
    first.into_iter().chain(letters).collect()
}

fn main() -> Outcome<()> {
    println!("cargo::rerun-if-env-changed=KARTING_MODELS");
    println!("cargo::rerun-if-changed=build.rs");
    let path = env::var_os("KARTING_MODELS").map_or_else(
        || {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../target/models/toys.glb"
            ))
        },
        PathBuf::from,
    );
    println!("cargo::rerun-if-changed={}", path.display());
    let file = fs::read(&path)
        .map_err(|e| format!("{}: {e}. models/build.sh makes this file.", path.display()))?;
    let gltf = gltf::Gltf::from_slice(&file)?;
    let mut toys = Toys {
        nodes: gltf
            .nodes()
            .filter_map(|node| Some((node.name()?, node.clone())))
            .collect(),
        blob: gltf.blob.as_deref().ok_or("the models have no data")?,
        vertices: Vec::new(),
        indices: Vec::new(),
    };

    let karts = toys.names(|name| name.strip_suffix("/body"));
    let hats = toys.names(|name| name.strip_prefix("hat/"));
    let mut code = String::new();
    for kart in karts {
        let name = kart.to_uppercase();
        writeln!(
            code,
            "pub(super) static {name}: Kart = {};",
            toys.kart(&kart)?
        )?;
    }
    writeln!(
        code,
        "pub(super) static PEG: Shape = {};",
        toys.shape("peg", SMALL)?
    )?;
    writeln!(code, "pub(super) mod hats {{ use super::*;")?;
    for hat in hats {
        let name = hat.to_uppercase();
        let shape = toys.shape(&format!("hat/{hat}"), HAT)?;
        writeln!(code, "pub(in super::super) static {name}: Shape = {shape};")?;
    }
    writeln!(
        code,
        "}}\npub(super) static NUMBERS: [Shape; {NUMBERS}] = ["
    )?;
    for number in 1..=NUMBERS {
        writeln!(code, "{},", toys.shape(&format!("number/{number}"), SMALL)?)?;
    }
    writeln!(
        code,
        "];\npub(super) static LEAVES: [[Shape; 2]; {}] = [",
        FACES.len()
    )?;
    for face in FACES {
        let top = toys.shape(&format!("leaf/{face}_top"), SMALL)?;
        let bottom = toys.shape(&format!("leaf/{face}_bottom"), SMALL)?;
        writeln!(code, "[{top}, {bottom}],")?;
    }
    writeln!(code, "];")?;
    if let Some(name) = toys.nodes.keys().next() {
        return Err(format!("nothing in the game uses {name}").into());
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?);
    fs::write(out.join("toys.rs"), code)?;
    fs::write(out.join("vertices.bin"), toys.vertices)?;
    fs::write(out.join("indices.bin"), toys.indices)?;
    Ok(())
}
