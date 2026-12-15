//! Assignment of C linker symbols to resolved Rupple call targets.
//!
//! Application-local symbols use resolved IDs. Separately compiled libraries use
//! crate identity plus logical paths for public exports and crate-namespaced IDs
//! for private functions.

use std::collections::{HashMap, HashSet};

use rupple_frontend::{
    CrateIdentity, DependencyFunctionId, FunctionImplementation, FunctionTarget, TypedCrate,
    Visibility,
};

use crate::{
    CLinkageMetadata, CodegenError, Result,
    utils::{ToCFunctionName, is_publicly_reachable, module_path_segments},
};

/// Assign ID-based local symbols and dependency symbols for one application crate.
pub(crate) fn generate_symbols(
    krate: &TypedCrate,
    dependency_linkage: &[CLinkageMetadata],
) -> Result<HashMap<FunctionTarget, String>> {
    let mut symbols = HashMap::new();
    let mut unique_symbols = HashSet::new();

    for module in krate.modules.iter() {
        for function in module.functions.iter() {
            let symbol = match &function.implementation {
                FunctionImplementation::ExternalC { symbol } => symbol.clone(),
                FunctionImplementation::Rupple(_) => function.id.to_c_name(),
            };
            insert_symbol(
                &mut symbols,
                &mut unique_symbols,
                FunctionTarget::Local(function.id),
                symbol,
            )?;
        }
    }

    add_dependency_symbols(krate, dependency_linkage, &mut symbols, &mut unique_symbols)?;
    Ok(symbols)
}

/// Assign stable public and crate-private symbols for one independent library.
pub(crate) fn generate_library_symbols(
    krate: &TypedCrate,
    identity: &CrateIdentity,
    dependency_linkage: &[CLinkageMetadata],
) -> Result<HashMap<FunctionTarget, String>> {
    let mut symbols = HashMap::new();
    let mut unique_symbols = HashSet::new();
    let crate_prefix = format!(
        "rpl_v1_crate_{}_d{}",
        encode_segment_with_name(identity.name()),
        encode_segment(identity.disambiguator()),
    );

    for module in krate.modules.iter() {
        for function in module.functions.iter() {
            let symbol = match &function.implementation {
                FunctionImplementation::ExternalC { symbol } => symbol.clone(),
                FunctionImplementation::Rupple(_)
                    if function.visibility == Visibility::Public
                        && is_publicly_reachable(krate, module.id).unwrap_or(false) =>
                {
                    let mut segments = module_path_segments(krate, module.id)
                        .ok_or(CodegenError::InvalidModuleHierarchy)?;
                    
                    segments.push(function.name.node.as_str());
                    let mut symbol = crate_prefix.clone();
                    for segment in segments {
                        symbol.push_str("_s");
                        symbol.push_str(&encode_segment(segment));
                    }
                    symbol
                }
                FunctionImplementation::Rupple(_) => format!(
                    "{crate_prefix}_private_m{}_f{}",
                    function.id.module().index(),
                    function.id.index(),
                ),
            };
            insert_symbol(
                &mut symbols,
                &mut unique_symbols,
                FunctionTarget::Local(function.id),
                symbol,
            )?;
        }
    }

    add_dependency_symbols(krate, dependency_linkage, &mut symbols, &mut unique_symbols)?;
    Ok(symbols)
}

/// Insert a symbol while enforcing one linker definition per compiled crate.
fn insert_symbol(
    symbols: &mut HashMap<FunctionTarget, String>,
    unique_symbols: &mut HashSet<String>,
    target: FunctionTarget,
    symbol: String,
) -> Result<()> {
    if !is_c_identifier(&symbol) {
        return Err(CodegenError::InvalidCSymbol(symbol));
    }
    if !unique_symbols.insert(symbol.clone()) {
        return Err(CodegenError::DuplicateSymbol(symbol));
    }
    symbols.insert(target, symbol);
    Ok(())
}

/// Add dependency linker names to a local crate's complete call-target map.
fn add_dependency_symbols(
    krate: &TypedCrate,
    linkage: &[CLinkageMetadata],
    symbols: &mut HashMap<FunctionTarget, String>,
    unique_symbols: &mut HashSet<String>,
) -> Result<()> {
    for (dependency_index, dependency) in krate.dependencies.iter().enumerate() {
        let backend = linkage
            .iter()
            .find(|metadata| metadata.identity == *dependency.identity())
            .ok_or(CodegenError::MissingDependencyLinkage(
                DependencyFunctionId::new(dependency_index, 0),
            ))?;
        
        if backend.functions.len() != dependency.functions().len()
            || backend
                .functions
                .iter()
                .zip(dependency.functions())
                .any(|(c, f)| c.path.as_ref() != f.path())
        {
            return Err(CodegenError::InvalidDependencyLinkage);
        }
        for (function_index, function) in backend.functions.iter().enumerate() {
            insert_symbol(
                symbols,
                unique_symbols,
                FunctionTarget::Dependency(DependencyFunctionId::new(
                    dependency_index,
                    function_index,
                )),
                function.symbol.clone(),
            )?;
        }
    }
    Ok(())
}

/// Accept only the portable C identifier spelling used by generated prototypes.
fn is_c_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// A helper if you want to encode any segment but also want to keep 
/// its name at front so you could tell whose encoded segment it is
/// from a glance.
/// Note that this just adds your crate name (or whatever segment you passed)
/// at the front and adds encoded segment afterwards
fn encode_segment_with_name(segment: &str) -> String {
    String::from(
        format!(
            "{segment}_{}",
            encode_segment(segment)
        )
    )
}

/// Encode one arbitrary UTF-8 segment as its byte length and lowercase hex bytes.
fn encode_segment(segment: &str) -> String {
    let mut encoded = segment.len().to_string();
    for byte in segment.as_bytes() {
        encoded.push_str(&format!("{byte:02x}"));
    }
    encoded
}
