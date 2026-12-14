# Guarded MPFB access in bridge 0.5.9

Enable MPFB in Blender first. The bridge checks the enabled extension and uses services already loaded by MPFB. Guarded execution accepts only these named imports from MPFB.

| Module | Imported name | Available methods |
| --- | --- | --- |
| `bl_ext.blender_org.mpfb.services.humanservice` | `HumanService` | `create_human` |
| `bl_ext.blender_org.mpfb.services.faceservice` | `FaceService` | `is_faceunits01_installed`, `load_targets`, `set_expression`, `read_current_expression`, `clear_expression` |

Use named from-imports in MCP exec. Each name provides a restricted set of methods from the installed add-on. Direct module imports, other MPFB services and wildcard imports remain blocked. MPFB performs the actual generation and expression operations. The Rust bridge provides access control. Guarded execution is not a security sandbox. Use trusted add-on installations.

Check `FaceService.is_faceunits01_installed()` before applying expressions. Set expressions with bare face-unit names and weights from zero through one. Values are additive across calls. Clear the previous expression before replacing it. Read the channels back and check the visible mesh because missing targets can be skipped.

The test on Blender 5.3 RC used a fresh interactive window. It created a 19,158-vertex basemesh with 18,486 polygons. Both smile channels read 0.95 and both cheek squint channels read 0.42. A second expression used jawOpen 0.48, browInnerUp 0.85 and both eyeWide channels 0.7. Clearing returned zero active weights. These checks cover six channels across two expressions and a neutral reset.
