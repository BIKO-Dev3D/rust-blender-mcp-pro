# Grid 100 observations

## Fresh trials

|Method|Request to check (s)|Full turn (s)|Input|Cached|Output|Reasoning|Total|MCP ms|Wire request / reply tokens|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|A|50.14|53.77|234173|216448|902|33|235075|331.01|3555 / 1784|
|B|31.70|37.24|143655|140800|477|25|144132|15.19|135 / 1040|
|C|32.29|35.93|144512|141440|615|29|145127|14.51|234 / 1040|

Request to check uses wall timestamps through the independent geometry check. Reset follows that check. Turn duration includes reset, logging and response. MCP intervals use monotonic clocks. Wire counts are o200k_base estimates for workload envelopes only. Actual usage includes discovery and repeated context. Cached input and reasoning are subsets.

## Replays

|Method|Warm-up ms|Round 1|Round 2|Round 3|Round 4|Round 5|Median ms|Range ms|Median through check ms|First pass|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|A|304.92|335.14|306.60|333.01|317.93|346.21|333.01|306.60 to 346.21|382.42|5/5|
|B|13.82|13.73|13.71|13.18|12.71|13.09|13.18|12.71 to 13.73|52.02|5/5|
|C|14.79|16.76|15.78|19.70|14.52|16.66|16.66|14.52 to 19.70|56.32|5/5|

Paired differences in MCP milliseconds by round

- A minus B was 321.41, 292.89, 319.83, 305.22, 333.12. Median 319.83.
- A minus C was 318.39, 290.82, 313.31, 303.41, 329.55. Median 313.31.
- B minus C was -3.03, -2.07, -6.52, -1.81, -3.57. Median -3.03.

## Sampled working sets

Baseline is the last sample before work. Peak includes baseline and readings through the check. Deltas include verification and can miss short spikes. Sampling requested every 25 ms. Per-attempt bytes and sample counts are in [metrics.json](metrics.json).

|Method|Process|Warm rounds sampled|Median baseline MiB|Median peak MiB|Median change MiB|
|---|---|---:|---:|---:|---:|
|A|blender|5|636.61|636.79|0.18|
|A|server|5|16.28|16.33|0.04|
|B|blender|5|636.77|637.05|0.08|
|B|server|5|16.33|16.33|0.00|
|C|blender|5|637.07|637.08|0.09|
|C|server|5|16.27|16.28|0.00|

21 of 21 submissions passed. 21 resets matched. Raw calls, attempts and memory files are under the directories named in metrics.json. These are pilot observations only.
