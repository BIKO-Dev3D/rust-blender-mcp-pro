# Simulation in Rust Pro

The `simulation` tool has four actions. Set up in a fresh scene at the intended starting pose. Match the timeline to the cache interval and apply scale first. Use exact mesh names in the active view layer. These examples use the compact Pro interface.

```json
{"action":"rigid","objects":["Ball"],"colliders":["Floor"],"extra":{"shape":"sphere","density":120,"bounce":0.65,"frames":[1,72]}}
```

```json
{"action":"cloth","objects":["Sheet"],"colliders":["Form","Floor"],"extra":{"preset":"silk","frames":[1,72]}}
```

```json
{"action":"preview","objects":["Ball"]}
```

```json
{"action":"bake","objects":["Sheet"]}
```

- Rigid setup creates a new rigid world. Include all active props and passive colliders in one request. A second setup refuses to replace an existing world. Active objects need a consistently oriented closed solid. Rust computes mass in kilograms from signed mesh volume, scene unit scale and density. Active collision shapes are box, sphere or convex hull. Passive surfaces use mesh collision.
- Cloth setup creates a classic cloth modifier. Choose cotton, denim, silk, leather or rubber. An optional pin names an existing vertex group. Rust checks the initial surfaces for intersections. That check cannot detect every containment case or predict future clipping.
- Preview evaluates the selected cache interval in order and restores the current time. Motion uses evaluated bounding box centers. Bounds are conservative for rotating objects. Preview can populate transient caches.
- Bake invokes Blender's point cache operator on the cloth object or the entire shared rigid world. The returned baked flag comes from Blender. Save a separate project and verify both the flag and motion after reopening before distributing work.

Use 2 to 1,000 positive frames. Test short intervals first. Python scripts are unnecessary. The native bridge uses Blender's API for scene access, physics evaluation, and cache storage. Geometry Nodes dynamics, fluids, and conversion to animation keys are outside this version.

Reference workflows include EL4CTEO blender-skills sim_setup and Blender's built-in fabric presets.

## Local verification

From the checkout root, build the release workspace and set BLENDER_PATH to the Blender executable. Run `node docs/simulation-review.mjs test` with Node 22. This creates a disposable factory scene and overwrites the generated review file under `target/sim-study`. It checks input rejection, setup, preview, baking, and saved motion after reopening. Run `node docs/simulation-review.mjs live` to open that file in a new interactive window. The review requires no installed add-on.
