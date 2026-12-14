# Blender access mode in Rust MCP Pro 0.6.0

Start a trusted local server with `--pro --exec blender` and use the 0.6.0 bridge. The default without an explicit policy remains guarded. The client selects a policy when it connects. Restart the MCP client after changing its launch arguments.

| Mode | Python access |
| --- | --- |
| off | No Python exec calls |
| guarded | Restricted built-ins and modules, including two MPFB interfaces |
| blender | Broad Python access with temporary exit and preferences checks |
| full | Unrestricted Python |

Blender mode is for trusted code. It permits installed Python packages, file access, network access and system commands under the Blender process account. It is not a security sandbox. The checks apply during synchronous MCP execution. They do not monitor subsequent callbacks or other processes. Existing server controls such as read-only settings, session routing and timeouts are separate.

The Blender Lab MCP 1.0.3 operator list informed this implementation. During an exec call, the bridge replaces sys.exit and intercepts Blender operator lookup for wm.quit_blender, wm.read_factory_settings, wm.read_factory_userpref and wm.read_userpref. Rust restores the original functions when the call returns or raises. The bridge needs Blender's bpy.ops operator factory. If the factory is unavailable, the call fails.

Run `node docs/blender-access-review.mjs <PID>` with the numeric PID of a visible 0.6.0 Blender session with MPFB enabled. An optional second argument specifies the server executable. The test only requests references to protected operators. It never quits Blender or resets preferences.

