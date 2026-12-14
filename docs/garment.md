# Garment fitting in Rust Pro

Use `garment` to fit a close shell over a mesh in object mode. Select complete faces using a vertex group (all weights above 0.5) or an inclusive world Z band. Supply either selector on build. Use a fresh name.

```json
{"action":"build","body":"Cesium_Man","name":"Tide","frames":[1,48],"extra":{"band":[0.715,1.15],"half_width":0.31,"offset":0.006,"thickness":0.002}}
```

```json
{"action":"check","body":"Cesium_Man","name":"Tide","frames":[1,48]}
```

Rust selects faces on the base mesh, offsets along inverse-transpose normals, preserves active UV corners and copies deform weights by vertex identity. The optional X half-width is measured from the object's world origin. Weights are capped at four by default and normalized. A rigged source with missing deform weights fails before writing. A static source produces a parented shell. Blender stores the mesh and evaluates the armature and optional outward Solidify modifier. The tool leaves source polygons visible.

Check uses evaluated triangles and nearest distances in scene units. A contact frame has a surface intersection or an interior garment vertex on a closed body. Open bodies return unsigned distances and can miss buried areas. Vertex gaps do not measure exact triangle clearance. Inspect the reported worst frame and piece count. Disconnected panels can be intentional. Frame ranges are inclusive up to 300 and the previous time is restored. Omit frames for the current pose.

Use an unmodified rest surface with one ordinary vertex-group armature for animated fitting. Shape keys, layered deformation, sewn patterns, loose cloth dynamics and self-collision repair are outside this tool's scope.

The local walking review uses [Cesium Man](https://github.com/KhronosGroup/glTF-Sample-Assets/tree/main/Models/CesiumMan) © 2017 Cesium under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), adapted with a retargeted walk and fitted shirt. No character asset is bundled here.
