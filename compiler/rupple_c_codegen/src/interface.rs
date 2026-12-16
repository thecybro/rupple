//! Build the language-level public interface that accompanies generated C.
//!
//! This module translates a checked crate into frontend-owned interface data.
//! The frontend schema contains public paths and signatures; the C backend adds
//! the linker names that its own symbol-assignment policy produced.

use rupple_frontend::{CrateIdentity, CrateInterface, InterfaceFunction, TypedCrate, Visibility};

use crate::{CodegenError, Result, utils};

/// Construct the public interface from checked declarations and their C symbols.
pub(crate) fn generate_library_interface(
    krate: &TypedCrate,
    identity: &CrateIdentity,
) -> Result<CrateInterface> {
    let mut functions = Vec::new();
    for module in krate
        .modules
        .iter()
        .filter(|module| utils::is_publicly_reachable(krate, module.id).unwrap_or(false))
    {
        let module_path = utils::module_path_segments(krate, module.id)
            .ok_or(CodegenError::InvalidModuleHierarchy)?;
        for function in module
            .functions
            .iter()
            .filter(|function| function.visibility == Visibility::Public)
        {
            let mut path = module_path.clone();
            path.push(function.name.node.as_str());
            functions.push(InterfaceFunction::new(
                path.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                function
                    .parameters
                    .iter()
                    .map(|parameter| parameter.ty)
                    .collect::<Vec<_>>(),
                function.return_type,
            ));
        }
    }

    CrateInterface::new(identity.clone(), functions).map_err(CodegenError::InvalidCrateInterface)
}
