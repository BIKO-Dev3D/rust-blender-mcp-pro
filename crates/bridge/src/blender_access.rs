//! Opt-in, trusted Python. These temporary checks prevent accidental exits and
//! preference resets during a synchronous call. They are not a security sandbox.
//! Operator list follows Blender Lab MCP 1.0.3 (Blender Authors).
use crate::px::Obj;
use pyo3::{exceptions::PyPermissionError, prelude::*, types::PyCFunction};

const FACTORY: &str = "_op_create_function";

pub struct Scope<'py> {
    sys: Obj<'py>,
    exit: Obj<'py>,
    ops: Obj<'py>,
    factory: Obj<'py>,
}

impl<'py> Scope<'py> {
    pub fn enter(py: Python<'py>) -> PyResult<Self> {
        let sys = py.import("sys")?.into_any();
        let ops = py.import("bpy.ops")?.into_any();
        let exit = sys.getattr("exit")?;
        let factory = ops.getattr(FACTORY)?;
        let original = factory.clone().unbind();
        let filter = PyCFunction::new_closure(
            py,
            Some(c"blender_access_operator"),
            None,
            move |args, kwargs| -> PyResult<Py<PyAny>> {
                let (group, op): (String, String) = args.extract()?;
                if group == "wm"
                    && matches!(
                        op.as_str(),
                        "quit_blender"
                            | "read_factory_settings"
                            | "read_factory_userpref"
                            | "read_userpref"
                    )
                {
                    return Err(PyPermissionError::new_err(format!(
                        "Blender access blocks bpy.ops.wm.{op}"
                    )));
                }
                Ok(original.bind(args.py()).call(args, kwargs)?.unbind())
            },
        )?;
        let no_exit = PyCFunction::new_closure(
            py,
            Some(c"blender_access_exit"),
            None,
            |_, _| -> PyResult<()> {
                Err(PyPermissionError::new_err("Blender access blocks sys.exit"))
            },
        )?;
        // Construct before changing either attribute so partial setup also unwinds.
        let scope = Self {
            sys,
            exit,
            ops,
            factory,
        };
        scope.sys.setattr("exit", no_exit)?;
        scope.ops.setattr(FACTORY, filter)?;
        Ok(scope)
    }
}

impl Drop for Scope<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.ops.setattr(FACTORY, &self.factory) {
            e.write_unraisable(self.ops.py(), Some(&self.ops));
        }
        if let Err(e) = self.sys.setattr("exit", &self.exit) {
            e.write_unraisable(self.sys.py(), Some(&self.sys));
        }
    }
}
