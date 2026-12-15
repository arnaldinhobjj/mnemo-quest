//! 3D explorer core (PLAN.md §8): assembly specs, meshes, explode math, picking,
//! orbit camera and glTF import. Pure CPU code with no GPU or UI dependency, so
//! all of it is unit-testable headless; `mnemo-app` renders it with wgpu.

pub mod assets;
pub mod camera;
pub mod explore;
pub mod gltf_load;
pub mod library;
pub mod mesh;
pub mod pick;
pub mod scene;
pub mod spec;
pub mod templates;

pub use camera::OrbitCamera;
pub use mesh::Mesh;
pub use pick::{Aabb, Ray};
pub use scene::{Pose, Scene, ScenePart};
pub use spec::{AssemblySpec, Finish, PartSpec, Shape, SpecError};
