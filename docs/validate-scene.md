# Validate a shot

Server and Blender bridge 0.6.5. Use `pro_info(tool="validate_scene")` for the full input schema. The tool reads evaluated objects through Blender's API and performs spatial checks in Rust. It needs no script execution permission.

```json
{
  "start": 10, "end": 45,
  "checks": [
    {"kind":"contact","object":"Hand","target":"Prop","frames":[20,35],"tolerance":0.003},
    {"kind":"intersection","object":"Coat","target":"Chair"},
    {"kind":"foot","object":"Rig","bone":"sole.L","ground_z":0,"limit":0.01,"frames":[10,20]},
    {"kind":"visibility","object":"Prop","margin":0.03,"occluders":["Door"]},
    {"kind":"movement","object":"Rig","bone":"root","limit":0.15,"severity":"critical"},
    {"kind":"timing","object":"Hand","target":"Prop","expected":20,"slack":1}
  ]
}
```

Use exact object names. Ranges include both ends. One frame change per timeline frame, then restore the original time, subframe and scene camera. No automatic repairs. As with playback, Blender frame handlers and simulation caches may run. Check stable topology when tracking a vertex.

| Rule | Measurement and scope |
|---|---|
| contact | Minimum triangle surface gap to a mesh. An optional evaluated vertex index or pose bone head measures a point against the target instead. A crossing has zero gap. Pair with intersection to flag overlap. |
| intersection | Surface hits including touching. Closed convex depth uses SAT when available. Other meshes may use sampled intrusion, which can miss containment. A null depth means no depth established. |
| foot | Signed height above horizontal ground, default Z zero. For a mesh use lowest surface and object origin XY. For deforming feet use a sole vertex or bone head. Sliding compares XY to the first frame of the planted interval. |
| visibility | Evaluated bounds against active or specified camera. Margin is a fraction of image width and height. Only named occluders are tested with corner and center rays. The list identifies candidates. This is sampled visibility, not pixel coverage. |
| movement | World distance per frame of an origin, vertex or bone head. Set limit explicitly. |
| timing | First observed contact within the scan window. Start before the intended approach. A missing event is reported at the end of the search. Arbitrary narrative events are outside this check. |

Distances use Blender units. Contact and foot tolerance defaults to 0.005. Foot drift defaults to 0.01. Rule severity defaults to high. Choose low, medium, high or critical.

Reports use zero-based check indices. More than four failures return a preview and a temporary report ID. Use `pro_info(report=ID)` in the same session for details or request `response="full"` initially. Errors mean the scan was incomplete. Split scans over 2,000 frames, 32 checks, one million shared mesh triangles per frame or 6 MiB of failure rows. Preserve the initial anchor for planted intervals and overlap movement windows by one frame.
