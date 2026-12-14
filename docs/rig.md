# Rigging with Rust Pro

Use the native `rig` tool in Object Mode. It provides skeleton checks, construction from joint coordinates, constrained export hierarchies, IK influence control and individual mirrored-roll repair. It does not infer anatomical landmarks, build a Rigify metarig from a mesh, skin meshes or bake animation.

## Before changing a rig

1. Confirm the Blender instance, scene, rest pose and intended export destination. Find the exact armature name with `scene`. Read the current revision before preparing a batch.
2. Run `rig` with `{"armature":"rig"}`. Read warnings even if `pass` is true. Use `full:true` only when you need the hierarchy, joint coordinates or affected bone names. A game skeleton normally has one hierarchy root. Control rigs can intentionally contain extra roots.
3. Examine the character from front and side. Check hips, shoulder pivots, knees, elbows, wrists and ankle height against the mesh. Allow a slight bend in each desired IK plane. Preserve intentional asymmetry. Bone coordinates use armature space, with local Y along the bone.
4. Save a separate working copy before rest edits. A change to rest roll can affect actions, skinning and constraints. Require permission before changing a character's rest pose. Inspect existing bindings and animation before deciding to proceed.

## Create and test controls

The following example makes an unbound two-bone chain. Replace the coordinates with measured joints. These example limits are in radians and are not anatomical recommendations.

```json
{
  "action": "create",
  "armature": "Demo",
  "bones": [
    {"name":"Arm.L","head":[0,0,1],"tail":[1,0.15,1],"up":[0,0,1]},
    {"name":"Hand.L","parent":"Arm.L","connected":true,
     "head":[1,0.15,1],"tail":[2,0,1],"ik":2,
     "limits":[[-1,1],[-1,1],[-1,1]]}
  ]
}
```

Connected children snap to the parent tail. The planner resolves order, rejects duplicate names, cycles, unknown parents, degenerate axes and overlapping IK chains. Supply an up vector away from the bone axis to control roll. A requested IK chain creates a nondeforming target named `IK_<tip>`. Use `inspect` on the tip and target pose bones to confirm the constraint and limits. Move the target on a disposable copy, inspect the resulting pose matrix, then switch to FK and compare.

```json
{"action":"switch","armature":"Demo","bone":"Hand.L","influence":0}
```

Influence ranges from 0 for FK to 1 for IK. This operation does not insert keys, create pole controls or match poses. Switching can cause a visible jump. Test action transitions separately.

## Correct one mirrored pair

Use `{"armature":"Demo","full":true}` to identify a specific pair. The check compares armature-space endpoints and Z axes reflected across the local X plane. The joint tolerance is 0.0001 Blender units and the roll warning threshold is 0.05 per axis component.

When the artist confirms symmetry and the left side is authoritative, use `{"action":"mirror_roll","armature":"Demo","bone":"Arm.L"}` only if the corresponding right bone exists. The operation changes the opposite side. Mismatched endpoints or shared armature data block the repair. Recheck the rig and inspect a bent pose before saving. The example chain above has only a left side.

## Produce a separate game hierarchy

Call `{"action":"game_skeleton","armature":"rig"}` on an existing control rig with deform bones. The tool creates `GAME_rig`, a nondeforming root, deform ancestors and Copy Transforms constraints. It retains existing mesh bindings. It refuses to overwrite an existing output or silently resolve a stripped-name collision. If an output already exists, inspect it before deciding whether another is needed.

Verify the new hierarchy using `{"armature":"GAME_rig"}`. Expect one root and the original deform count. Check deform constraints before baking and export. A matching rest hierarchy does not establish animated deformation quality.

## Recovery

Read the error before retrying. Failed mutating operations request Blender undo through the existing transaction wrapper. Always check rollback warnings and current state. For a batch, supply `instance` on the outer request only, use `expected_revision` and an operation ID. A dry run checks typed arguments and permissions. It cannot prove the Blender operation will succeed. Never repeat a successful creation to recover missing information.

See [measured comparison](rig-benchmark.md).
